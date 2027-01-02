//! The socket of the daemon: the start, the serving and the clean stop.
//!
//! # The start
//!
//! A start runs in this order:
//!
//! 1. It makes its home, and takes the lock of the home (`lock.rs`). A daemon of the home that runs
//!    already holds it: the start ends at once with an error that names the home, and the process
//!    and the port of the first as its `daemon.json` says them, before it opens a store or binds a
//!    port. A lock that is held while no daemon of the home answers or says that it starts may be a
//!    copy that a killed daemon left, or another's look at it (`lock.rs`, A lock that is held and no
//!    daemon's), and is free in a moment: the start looks again every tenth of a second for two
//!    seconds, and ends then with an error that says that nobody answered ([`HomeHeld::served`]).
//!    It asks for an answer at its first look and at its last, which adds up to five seconds each
//!    where a process hangs that holds the lock.
//!    Under the lock it says that it starts, and how far it is at each step, in a file of the home
//!    for the commands that wait for it (`starting.rs`), until it is ready to serve. It removes the
//!    `api.json` that a killed daemon left, which names no daemon that answers. It removes the files
//!    of the last readings of the status line that sessions whose end never came left behind
//!    (`readings.rs`), and says how many stayed where any did.
//! 2. It reads the node, the person and the project for unfiled work of the home, which the first
//!    start drew and kept (`ids.rs`), and opens the store of the home (`hive_store::sqlite`). It
//!    says once what the opening did: the migrations that ran, the check after a writer that did
//!    not stop cleanly, and the events read again for a build that reads other kinds. A store that
//!    another program writes ends the start with an error that names its file. It loads the
//!    registry of the definition files over the home (`defined.rs`), asks for the checkouts that
//!    the home kept (`defined/kept.rs`), and binds the port of step 3 before it waits for them, for
//!    two seconds at the most. No test holds that order. It says how many problems the files have
//!    where they have any. It makes the list of rules in force from the file of rules, publishes
//!    its table for the shim, and says why where it refuses that file (`crate::rules::start`). The
//!    hub is built over the store with what the files define, and its projections follow the log
//!    from its beginning. A fold of the log into them that fails, as where a read of the store
//!    fails, is asked for again, `FOLDS` folds at most a tenth of a second apart, and where none
//!    passes the start ends with the error of the last, so that no client finds a daemon that
//!    answers its views as over an empty log (the module doc of `hub.rs`, A fold that fails). An
//!    index of the events that this read finds damaged is made anew then ([`makes_indexes_anew`]), and
//!    what the start read by it before is read once more. Where all of that takes longer than three
//!    seconds, the port of step 3 answers from then on that the daemon starts, and `api.json` is
//!    there for the clients that ask it (`listen/front.rs`). The store
//!    goes to its writer thread (`keep.rs`). The hub takes the record of the hooks that the daemons
//!    of the home took (`taken.rs`), and that of the inputs of the ends of turns of the sessions
//!    that stand (`ends.rs`), and the start says where one does not read. It takes up the watch of
//!    the harnesses that the home kept, once the system said which of them still run
//!    (`watch/kept.rs`).
//! 3. It binds `127.0.0.1` on the port that the hooks of the form `http` name where the home holds
//!    their key (`hook_key.rs`), else on the port of the start before, or on a drawn port, or on
//!    one that the system picks (`kept.rs`), and says which and why.
//! 4. It draws its token and its proof key, as every start does.
//! 5. It writes `api.json`, and never before it listens: a client that finds the file finds a daemon
//!    that listens. It reads the file back as its clients read it (below).
//! 6. It writes `daemon.json`, which keeps the port for the next start and names the process.
//! 7. It serves, and starts the parts of the daemon (`parts.rs`) in the order of their list.
//! 8. It drains the spool of the home (`spool.rs`) on a thread of its own: each hook is handed to
//!    the hub with its stamp and the token of `api.json`, as the shim posts it, so new hooks are
//!    not held behind old ones. A hook that the hub takes leaves the spool, one that it refuses for
//!    what it holds is moved aside, and any other answer, as the `503` of a keeper that is busy,
//!    ends the pass with the rest in place. The thread drains the spool again every
//!    [`Bounds::spool`] for as long as the daemon serves, so a hook that its shim spooled while the
//!    daemon was busy, or after its time ran out, is taken within that time and not at the next
//!    start, and a read of the API takes it before it is answered (The serving). What a pass did is
//!    said once. A file that the system does not let the pass read now,
//!    as while a program that scans files holds it, stays for the next pass, and one that did not
//!    read in each of `MISSES` passes in a row is said once, and no hook that ends a turn waits for
//!    it from then on, until it reads (The serving). So it is with the folder of a harness that the
//!    system does not let the pass list. A file that the hub refused and that could not be set aside is
//!    counted apart, since it reads at each pass (`Drained::kept`). A pass that a busy keeper ends counts the
//!    files that it left before its end as any pass does, and keeps the counts of the files that
//!    it did not reach.
//!
//! The daemon reads its `api.json` back as its clients read it (the module doc of `home.rs`, The
//! readers). A file system that keeps no owner and no rights of its files, as a drive of Windows
//! that WSL mounts, a volume of FAT or exFAT, or some shares of a network, shows every file as one
//! that others may change, and the clients refuse such a file: a daemon behind it would take no
//! hook, and nothing would say so. So where the read fails so, the daemon removes the file and ends
//! with an error that names the home and why, before it serves. A read that the system did not let
//! happen, as a program that scans files may hold a new file for an instant, is tried again, five
//! reads at most a tenth of a second apart (`sources::pause`).
//!
//! Under `--detached` the daemon lets go of its console on Windows, and what it says goes to the
//! logs of its home (`logs.rs`), an error that ends its start among it.
//!
//! # The serving
//!
//! The daemon serves HTTP/1.1 with `axum` on the runtime of `tokio`. One handler takes every
//! request, since the door of the API finds the route ([`Hub::handle`]).
//!
//! The door comes before the body (the module doc of `door.rs`, The request as a whole). The
//! handler passes the head of a request through the door of the hub first ([`Hub::door`]), and
//! answers a request that the door refuses with its refusal at once, its body unread. Of a request
//! that passed, it reads the body up to the bound of its path (`body_most`): that of a hook
//! ([`HOOK_MOST`]) on the path of a hook or of a status line, that of telemetry
//! ([`TELEMETRY_MOST`]) on a path of telemetry, and one byte past that of the API (`BODY_MOST`) on
//! every other, a route, the stop or a page, so that a long body sent to a route is refused once
//! that byte came. It hands the request to the hub under its one lock, and writes the hub's answer.
//! A longer body, as its declared length says or as it comes, is not read whole: the hub is handed
//! a body one byte over the bound, so that it is refused after the door as too large, and a route
//! of this build reads no body. The door and the hub are asked on a thread of the runtime that may
//! block (`spawn_blocking`), so that a long call of the hub, or a wait for its lock, holds no
//! thread that serves connections. The hub hands the input of a hook, and each part of a body of
//! telemetry, which the handler splits on such a thread and gives way to the hooks before
//! (`telemetry.rs`, In parts), to the writer thread of the store as a job under that lock, and the
//! handler waits for the answer of the job outside it, on the runtime, and hands it back to the hub
//! for the answer (`keep.rs`, Jobs in flight): so the hooks in flight share one commit. That wait
//! and the answer of the hub after it run as a task of their own on the runtime, which the call on
//! the hub spawns as it hands the job over and the request awaits: a client that goes while its job
//! waits, as a shim whose time ran out, or as the job is handed over, ends the request and not the
//! task, so the views catch up with every kept job and the live streams wake to it whether or not
//! anyone reads the answer. The drain of the spool waits for the job of each hook outside the lock
//! alike. The answer by which a rule lets a hook go on waits for the sync of its decision as well,
//! for what the queue, the ask and the commit left of `Bounds::ruled`, and one that holds the hook
//! back does not (`hub.rs`, The rules). Every answer to a request with one well-formed nonce carries the proof of it under the
//! proof key of `api.json` (`hive_api::contract::proof`), whatever the hub answered: the handler
//! adds it in one place, through which every answer passes, a file of the web UI and the first
//! answer of a stream as much as a refusal.
//!
//! A call that needs the projections waits for a job of the writer that has them, such as one that
//! brings a long session back, before it takes the lock of the hub, and a hook of the token of
//! `api.json` needs none, so it does not wait behind such a job (`hub/turn.rs`).
//!
//! A call may hold the lock of the hub for seconds, as one that reads the store while the disk takes
//! a sync. A hook of the form `http` has no spool, and its harness gives it up after a second, so it
//! does not wait for that lock at the door. The socket judges a `POST` to the path of a hook with a
//! key of the hooks by a door of its own ([`DoorOfHooks`]), and a task of its own reads its body and
//! serves it, whether or not its client still waits: once its last byte came it is taken, though the
//! client closed right after it ([`Paced`] tells its end a turn later). As it came whole it takes its
//! place behind the hooks of the key that came before it ([`Places`]), with the time of that moment.
//! The hub stamps it with that time, however late it is free, so its events stand at it, and the time
//! of an answer of the rules counts from it (`ruled.rs`): a hook that waited longer than its harness
//! waits is taken and asked no rule. The hub takes such hooks in the order in which they came.
//! At most [`HOOKS_WAIT_MOST`] of them wait at once, with inputs of at most [`HOOKS_WAIT_BYTES`] in
//! all, and one beyond them is `503 busy`. The stop waits for those that wait, within its grace.
//!
//! Every other request waits for the hub at the door, and is dropped there where its client goes: a
//! hook with the token of `api.json` comes from a shim, which spools it then, and nobody would learn
//! that a command was done.
//!
//! A hook of Claude Code at a point that ends a turn or a session, `Stop`, `StopFailure`,
//! `Interrupt` or `SessionEnd`, comes after the hooks of the spool of its session from before it
//! (`spool.rs`, Before a hook that ends a turn or a session). So does a `SessionStart` that takes
//! up a session again, from the source `resume` or `compact`: the spool may hold the hooks of the
//! process or the part of the session before it, its first start among them, whose shims' time ran
//! out while the daemon was slow, and the start and the report that the first take of a start
//! writes, keyed by the session, stand. A resume taken ahead of them would write them as the
//! resume says them, a start whose origin no input named at the time of the resume, and the start
//! of the session, taken after it, nothing. A start from `startup`, `clear` or `fork` names a
//! session that the harness has just made, of which the spool holds no hook, and hands nothing
//! ahead. The handler reads the stamp of a hook first, and of its body only the point, the source
//! of a start and the session, building none of the rest (`ends`). Once the body is read, and before the hub takes the hook, the handler hands through
//! the drain the hooks of the spool of that session whose stamps are not later than its own to the
//! hub ahead of it, in the order of their stamps, on a thread that may block. The hooks of other
//! sessions need not come before it, and wait for the passes. The keeper keeps the jobs in the
//! order in which they were handed, so the closings of the turn read what stood open with the ends
//! that waited in the spool, and the jobs may share one commit. The handing and the serving of the
//! hook run as a task of their own on the runtime, which the request awaits, as the wait for a job
//! runs: a client that goes, as a shim whose time ran out, ends the request and not the task, so
//! what was handed ahead of the hook is answered, settled and taken out of flight once, whenever
//! the client went.
//!
//! The drain keeps the session of each file of the spool of Claude Code that it read, read once,
//! since a file of the spool never changes after it is written (`Drain::sessions`): a pass keeps
//! it as it takes the file, and after each pass reads it for each file that the pass left, as
//! for a keeper that is busy (`Drain::learn`). The handing reads no file that the drain knows to
//! be of another session, so an end reads the files of its own session and those that no pass read
//! yet, and no more.
//!
//! Where the queue of the keeper is full, each hook handed ahead, and then the job of the hook
//! itself, waits for room in it within the budget of the hook, counted as its shim counts it, from
//! the time of its stamp (`budget`): the hook is not refused for the jobs that its own handing
//! queued. A read of a file of the spool that the system refuses now, as while a program that
//! scans files holds it, may be of a hook of the session, and is tried again within the budget. No
//! file is read once the budget has passed, and no segment either: a segment whose lock writers
//! hold inside their write is asked for again within the budget, and one that they hold past it
//! ends the handing (the module doc of `spool.rs`, Before a hook that ends a turn or a session).
//!
//! A file that the system never lets the daemon read gives no session, and would hold every end for
//! its budget. So the passes mark a file that they did not read in each of `MISSES` passes in a row
//! (`Drain::missed`), as they say it (The start), and the first read of the file forgets the mark,
//! whoever reads it: a pass that takes its hook, the reading of the sessions after a pass, or a
//! handing (`Drain::learned`). An end passes over a marked file whose session no read gave as over
//! a file of another session: it does not read it, and waits for nothing of it. Until the mark, an
//! end of any session tries the read again within its budget, as above, and is answered `503` once
//! the budget ran out; from the mark on, the hook of that file is taken by the pass that first
//! reads it, after the ends that passed over it. Once a read gave the session of the file, an end
//! of that session hands it ahead of itself, or waits for the one that hands it, as for any file of
//! its session, marked or not: the reading of the sessions reads no file whose session it knows, so
//! later passes that the system does not let read it may mark it again. A segment that does not read, as one
//! that another user wrote, is marked in the same way, and no read of it gives a session. An end asks for a
//! marked one once, and passes over it where it still does not read. `open.log` is never passed over, since
//! every session writes to it.
//!
//! A folder of a harness that the system does not let the daemon enter or list is held to the same: the passes
//! mark it, and from the mark on an end passes over it, since the hook of that end could not be kept there either
//! and would be lost. Until then the end asks for it again within its budget. The first pass or handing that
//! enters and lists the folder forgets the mark, and a file that is refused in an open folder is no closed
//! folder. The folders of other harnesses hold up no end, as their hooks need not come before it. What comes
//! after every hook, a read, a start, a confirmation of the standing rules or the turn of steer on, never passes
//! over a folder: a read is cut at its budget, and the others are refused.
//!
//! Where the budget runs out first, or the hub refuses a hook ahead of it for anything but what it
//! holds, the rest waits for a pass, and the hook is answered `503 busy` and not taken, which its
//! shim takes as a daemon that does not answer now: it spools the hook, and a pass takes it after
//! the hooks ahead of it, in the order of their stamps.
//!
//! A file of the spool whose hook was handed is in flight from the hand that queued its job until
//! the file is settled, removed, moved aside or left for a pass (`Drain::flight`). The handing
//! ahead of another hook and the passes of the drain leave such a file to the one that handed it,
//! so a hook of the spool is handed once however many hooks that end a turn come at one moment, and
//! the job of a file that they leave is in the queue ahead of theirs. A file in flight carries what
//! became of its hook once its job ended, and a hook that ends a turn waits for that of each file
//! of its session that it left so, within its budget.
//!
//! A pass and a handing read a file before they hand it, and another may put the file in flight,
//! keep its hook, settle it and let it go in between. So a hand looks under the lock of the flight
//! at the files in flight and then at the spool (`Drain::hand`): the file of a hook whose job was
//! queued leaves the spool only in flight, so a file in neither was settled by another since it was
//! read, and counts as handed by another, and settled. No job of a file of the spool is queued
//! twice by two hands at one moment. A file whose removal failed after its job was kept, or that a
//! daemon that ended between the two left, is queued again by a later pass or start, and the record
//! of the hooks taken keeps its hook from being taken twice (`taken.rs`). Where a thread holds the
//! lock of the hub and that of the flight, it took that of the hub first (`Drain`): a file in
//! flight leaves it as its `Flying` is dropped, which may happen under the lock of the hub, so no
//! hand waits for the hub while it holds the flight, before it served or after, and a stop that
//! waits for the thread of the drain sees it end.
//!
//! The hook is answered once its own job and those handed ahead of it ended: what must come before
//! it is durable, and nothing else is waited for. Where a hook handed ahead of it was not taken and
//! stays for a pass, as one whose job failed, the hook is answered `503 busy` all the same, so that
//! its shim spools it and a pass takes it again after that one, in the order of their stamps; so
//! too where a hook of its session that another handed stays for a pass, or is not settled within
//! the budget of the hook. The answer of a rule that holds the end of a turn back goes to the
//! harness all the same, since the harness would end the turn that the rule refused to end: the
//! hook ahead comes with its pass, and the end is taken again after it (`ends.rs`). A hook refused
//! for what it holds is moved aside, and holds no hook back. The files of the hooks handed ahead
//! are removed after the answer, on a thread that may block (`Ahead`). The harness waits for the
//! answer at these points, and each of its hooks has a budget of its own, so the answer waits for
//! no write of the spool.
//!
//! A hook is answered once its job is written, before the store syncs it (`hub.rs`), so a hook of
//! the spool that a job took, of a pass or handed ahead, leaves its file or its segment only once
//! the store is synced to the disk through that job (`Hub::once_synced`), a pass waiting once for
//! each batch, and those that wait for its file learn what became of it before: a loss of power
//! never takes a hook out of the spool and out of the log at once. That holds where the job took
//! nothing, as for a hook that the shim spooled after the daemon took it: the take before it may
//! not be synced yet. The close of the store syncs it and lets the wait go on, and only where a
//! sync failed does the hook stay for a later pass or start.
//!
//! A read of the API, a `GET` of a route, comes after every hook that the spool holds: a hook that
//! its shim spooled was fired before the read, as the harness went on only once the shim ended, so
//! the views that answer the read hold it. Without that, a read in the time between the keep of a
//! hook and the next pass showed what the hook would have changed as it was before: `hive tree`
//! printed the root of a run without its session, its model and its generation, where the shim
//! spooled the start of the session. So before the hub serves a read, the handler hands every hook
//! of the spool, of every harness and session, to the hub ahead of it through the drain, as for a
//! hook that ends a turn (`End::read`), waits for their jobs and for the hooks of the spool that
//! another hands now, and only then serves the read. That runs as a task of its own, which the
//! request awaits, as the handing ahead of a hook does. The read waits for the spool within
//! `READ_BUDGET` at the most, one deadline over the handing, the jobs that it handed and the hooks
//! that another hands. Past it the read is answered with what the hub holds: what was not handed
//! waits for a pass, and a job that was handed goes on without the read, in a task of its own that
//! tells the hub of it and settles its file as it ends. Until then the file is in flight, so no
//! pass and no other read hands the hook again. The jobs had no deadline before: a hook whose job
//! brings a long folded session back takes some seconds, and a read behind three such sessions
//! waited for all of them, past the wait of a command for a whole request. A spool that holds
//! nothing costs a read the listing of its folders. A page of the web UI, a hook and the other
//! paths of the daemon's own are no such read.
//!
//! A command that starts a session or sets a budget, a confirmation of the standing rules, the turn of the setting
//! steer on, and a request to a route that asks who sent it, come after every hook that the spool holds in the same way
//! (`Hub::comes_after_the_spool`), before the question whose they are. That one looks at the live sessions, and
//! one whose start waits in the spool is none of them, so what it sends would be taken for the person's. None of
//! them is served with less: where its budget runs out, where a hook
//! stays for a pass, and where the spool does not read, it is answered `503 busy`, and nothing is done.
//! Two hooks do not hold it, as they hold no end of a turn, and a session whose start stands in one of them
//! is none that may have sent it: the hook of a file or of a segment that the passes marked, as above, and one
//! that its writer left half written.
//!
//! No read of the whole log holds the lock of the hub but in two cases: the catch up of the
//! projections after a fold that failed, which the next kept job asks for (the module doc of
//! `hub.rs`, A fold that fails), and the catch up that takes an event that comes again, which
//! builds the projections that cannot take it in its place again (`ahead.rs`). The page of a list of
//! the events is read on the reader apart of the hub with no lock held, on a thread that may block,
//! with the views lent under the lock for each judgement alone ([`Served::List`]), as a stream
//! reads. A live stream takes its place and its watch under the lock and waits for its reader
//! outside it (`Hub::open_reader`). Nor does a resource that reads files hold that lock: its work
//! runs once the lock is free, two calls at once at the most ([`Served::Aside`], `live.rs`, Beside
//! the lock). Those that wait for them are bounded in their number and in their time, so that they
//! leave the hooks their connections. A command may have work before its job, as a run of git, which is a
//! task of its own in a room of its own ([`Served::Working`], `served.rs`, Work before a command). That room
//! bounds those that wait in the same way, those that wait for the same command among them
//! ([`Served::Behind`]).
//!
//! On the tick of the ends, a minute ([`CLOSE_EVERY`]) on the timer of the daemon after the tick
//! before it, or sooner after a tick that folded (below), the hub closes the runs that the ingest
//! opened, or that a launch opened by itself, whose sessions all ended long enough ago
//! (`Hub::close_runs`). The close is written at the
//! time that its rule names, so the tick bounds only how late it is written. On the same tick the
//! hub ends `lost` each session whose harness is gone without an end (`Hub::lose_gone`,
//! `watch.rs`). It watches a session from a hook that names the process of its harness and that the
//! system answers of, until the session ends, or a hook that comes after it in the order of the
//! watch names another process that the system does not answer of, which it does only where the
//! system does not say that the watched process runs (`watch.rs`, The order of the hooks). Where
//! the system refused the question of that process, which the watch reads as gone, the session is
//! watched no more, so that a late hook of a process that ended, taken after it, holds it as gone
//! as a first hook does. Where the question failed, the session is held under that process as
//! unanswered, with the time of the hook, which no tick finds gone, so that a late hook of a
//! process that ended, fired before it, ends nothing, and it is watched again from the next hook
//! that the system answers of and that comes after it in that order, or names that process. A
//! session whose every hook after the last that the system answered of failed its question is so
//! watched no more. It ends a watched session at the second tick in a row that finds its harness
//! gone: the system says that the process is gone, or refuses an id that it answered of. So a
//! watched session is shown as running at most two ticks after its harness went, and longer only
//! where a question of the system fails at a tick, which then does not find the harness gone, so
//! that the next two ticks that find it gone end the session; where the keeper does not take or
//! keep the job of the tick, which the next tick hands over again; or where a hook moves the
//! session, after a tick found it gone, to another process that is gone as well, as the late first
//! hook of another process of the harness that ended too, so that the two ticks after that hook end
//! it: the third tick that finds it gone, where the hook comes after the first. A session that the
//! hub does not watch, in which no harness that was named may still wait (`Watched::may_wait`), that
//! Hive did not launch and whose transcripts the importer follows ends `lost` on the same tick once
//! the looks of the importer read them to their end and their last event, and the last growth of their transcripts that a look saw, lie an hour or more before the
//! clock of the daemon, as many of them at a tick as the budget of time of its job allows
//! (`Hub::lose_quiet`, `quiet.rs`). Within the same budget, after them, it ends `lost` each session
//! that nothing sees, that no hook or record holds by a live process, whose transcripts no look
//! read on in for a day, and whose last event and the last take of it lie a day or more before the
//! clock, or for the sessions of the log the first take of the spool an hour, once each importer
//! that runs had a whole look (`unseen.rs`). Behind them, in a job of its own, it ends one that Hive launched, only
//! where it let it go and the log lost its end: the home and the log are asked about that with no lock of the hub held
//! (`hub/let_go.rs`). Any
//! other stays as it is until an end of it comes. Each end `lost` is at the last sign of life of
//! its session. The hub also forgets the takes of hooks that cannot come again and the inputs of
//! the ends of turns of the sessions that ended (`Hub::forget_takes`, `taken.rs` and `ends.rs`, How
//! long), the inputs of the ends off its lock, so that a tick that finds thousands of them due
//! holds no hook back (`ForgetEnds`). It writes the count of the asks that no rule answered off
//! that lock as well (`WriteLate`), where any came since the last tick.
//!
//! On the same tick, after the ends, the groups that ended past the hold fold out of the
//! projections into the answer rows of the store a step at a time, each step one turn at the
//! projections of at most 32 groups or 50 ms of work, which holds the hub neither while it makes
//! the rows of a group nor while it lets the group go (`step_apart`). The job of the writer of a
//! step, which writes their rows within a budget of 20 ms and leaves the rest to the next step, is
//! waited for outside the lock of the hub before the next step, so that the answers of the hooks go
//! between two steps (the module doc of `hub/fold.rs`). Once the daemon serves, and on a tick after a
//! fold or a rebuild, once a minute at the most, it has the C library of Linux give the memory that
//! it let go back to the system (`memory.rs`). The start makes the hub
//! that folds (`Hub::folding`), whose projections take the log by the rebuild that folds as it goes,
//! from a reader that reads the log ahead on a thread of its own (`SqliteStore::log_ahead`).
//! A tick that folded a group comes again `AGAIN_MS`, two seconds, after it ends, and one that
//! folded none a minute after it ends (`Hub::ticked`), so that what stands unfolded past the hold
//! is what the hooks ended in a tick and that wait, however fast they come, as in a replay of the
//! spool or an import of old transcripts (`hub/fold.rs`, The tick). The watch of the harnesses
//! and the forget of the takes count the ticks, and run only on a tick that counts, a minute of the
//! waits of the timer after the last that counted at the soonest, whatever the clock of the hub
//! does (`Hub::tick`), so that the ticks that this page and `watch.rs` and `taken.rs` count for
//! them stay ticks of a minute. The close of a tick that does not count asks only to be written,
//! and not for a sync (`Hub::close_runs`).
//!
//! On the same tick, before the close, where the last fold of the log into the projections failed,
//! or where they price by another table than the registry gave last, they are rebuilt by that table
//! on the reader apart of the hub with no lock held, and swapped in under it (`Hub::refold`, the
//! module doc of `hub.rs`, A fold that fails), so that they follow the log again within a tick
//! where no hook comes.
//!
//! What was written while the sanitizer was closed is searched on a task of its own (`search_on_the_tick`), once
//! the sanitizer is open again: a step at a time, with no lock of the hub held and a pause between two
//! (`unsearched.rs`).
//!
//! The scheduler of the timers and of Hive's own jobs looks on the clock on a tick of its own
//! (`look_on_the_clock`, the module doc of `hub.rs`, The scheduler). The start opens it over the
//! home once the projections follow the log, with the seams of the jobs that have joined
//! (`proposals/weekly.rs`). The tick waits until the next timer is due, never more than
//! `LOOK_EVERY`, then looks: the batches of the look go to the writer, and each answer of the
//! writer goes back to the scheduler, and each ask of a job runs on a task of its own, on a thread
//! that may block, whose answer ends its firing. A seam that panicked fails its firing. A home
//! without `jobs.toml` sets no timer, so its tick writes nothing.
//!
//! When the registry names its next scan, by the clock of the daemon, a task on the runtime scans
//! the definition files on a thread that may block, and the hub takes what changed
//! (`Hub::defined`, `Hub::declare`). Where the price table changed, the projections are rebuilt
//! on the reader apart of the hub with no lock held, and swapped in under it (`Hub::rebuilt`).
//! The task ends with the serving, before the parts stop.
//!
//! The writer of shadow mode runs its passes on a task of its own (`decide_on_notice`, the module
//! doc of `router.rs`, The writer of shadow mode). The hub wakes it once a job that answers a
//! request or a batch of the scheduler is kept, and when the policies change
//! (`Hub::shadow_notice`), and the task hands a pass to the writer where one is asked for, after
//! the disk was asked where the folders lead that hooks named meanwhile (`Hub::leads_ahead`), waits
//! for it outside the lock of the hub, and hands what became of it back (`Hub::shadow_decided`).
//! The wakes that come while it does so make one pass more after it, so at most one pass waits
//! beside the one that runs, and a hook is answered before the pass that decides what it started.
//!
//! No request waits on the standard error of the daemon, which the program that started it may
//! hold in a pipe that nobody reads. What the daemon says while it serves, the hub's lines and a
//! panic of a thread alike, goes to the writer of diagnostics (`diagnostics.rs`), whose own thread
//! alone writes to the standard error.
//!
//! A client keeps its connection for another request where it passed the door with a credential,
//! or asked for a page, which takes none, since a browser loads the files of the web UI over one
//! connection (`paths.rs`). A refusal of the door for any other reason, and the answer to the route
//! that takes a code, `POST /v1/open`, which passes the door without a credential, say
//! `Connection: close`, and the daemon closes the connection after them, so that a program without
//! the token holds a connection of the daemon beyond its one answer only while it asks for pages.
//!
//! Each connection that the daemon takes sends without delay (`TCP_NODELAY`), which `axum` leaves
//! to a listener of its own. An answer goes out in one write, but without it a frame of the live
//! stream that follows one that its client has not yet acknowledged waits on that
//! acknowledgement, which a client may hold back for up to 200 ms on Windows. A connection on
//! which the system refuses it is served all the same.
//!
//! The listener keeps the two ends of each connection that it takes, the daemon's and the
//! client's, and the handler finds them by the request ([`connection`]), with a look at the
//! daemon's own end: whether its socket is open and still connected to the client's end
//! (`holder::stands`). The slot of the connection keeps the socket for that look while the
//! connection is open, and the drop of the connection takes it away, under the lock that the look
//! holds, before it closes the socket. They are what tells which processes hold the connection,
//! and whether a session's process or a child of one is among them (`holder.rs`), which nothing of
//! this build asks yet: the answers of the person ask it once they come (block B33).
//!
//! The daemon serves at most [`CONNECTIONS_MOST`] connections at once. A connection past them
//! makes room by closing the connection that went idle first of those that idle between two
//! requests, judged by the order in which they went idle, so that no clock is read; only where none
//! idles is the new connection closed at once, unread. Idle kept connections so never lock out the
//! command line or the web UI. A connection closed to make room ends as one that its client closed:
//! a request whose first bytes were on their way then is not served, as on any kept connection that
//! its server closes, and the client asks again on a new one.
//!
//! Each connection is read under the deadline of what it waits for, by numbers of the daemon's own
//! ([`Bounds`]): a head within [`Bounds::head`] of the start of the connection, or of the first
//! byte that came after the last answer, and a body within [`Bounds::body`] of the moment its head
//! passed the door, and a kept connection idles within [`Bounds::idle`] of a whole answer, up to
//! the first byte of its next request. No deadline of a read runs while a head that came whole waits
//! at the door, nor while an answer is under way: those waits are the daemon's.
//! Each write that waits for its client to take bytes is ended once it waited [`Bounds::write`],
//! which is the cut-off of the live stream (`CUT_OFF_MS`) and bounds the write of every answer
//! alike. A connection whose deadline passed is closed unanswered, which a client takes as a
//! request that was not served. A connection that the daemon closes after an answer is closed in
//! stages (RFC 9112, 9.6), so that an answer given before the end of its request arrives rather
//! than a reset: the daemon stops writing, then reads on and drops what comes until the client
//! closes, [`DRAIN_MOST`] bytes came, or [`Bounds::drain`] passed. One that idles as the daemon
//! stops is closed at once instead, as no request of it is under way whose answer a reset could
//! lose (the module doc, The stop). Each deadline is a timer of real time from `sources.rs`
//! ([`Deadline`]).
//!
//! # The stop
//!
//! The daemon stops when it is interrupted (Ctrl-C), when the system ends it in one of the usual
//! ways, and, started with `--until-stdin-ends`, when its standard input ends. The usual ways are
//! the signals `TERM` and `HUP` on the systems that have signals, `HUP` being what a closed
//! terminal sends, and on Windows Ctrl-Break and the close of the daemon's console, which reach a
//! daemon that has one, and the end of the session of its user by a logoff or a shutdown, which
//! reaches every daemon through a window of its own (`session.rs`). The window lets the session
//! end once the stop is done, before Windows may end the process; at the close of a console,
//! Windows ends it a few seconds after whatever it does, and tokio holds the system's call until
//! then.
//!
//! A client with the token of `api.json` stops it too, with `POST /daemon/stop` (`paths.rs`), as
//! `hive daemon stop` does: the stop begins once that request is answered. Such a request passes
//! the door of the stop (`StopDoor`), which the socket took from the hub at the start of the
//! serving, and is answered there, without the lock of the hub: the port, the origins and the
//! token of `api.json`, which are all that it judges, never change while the daemon serves. So a
//! call that holds the hub holds no stop. Any other request on that path, as one with the
//! credential of a page, is asked of the hub, as every other request is.
//!
//! A daemon whose home was deleted or replaced under it stops by itself, once a pass over the spool
//! or a tick of the importer finds it so, takes nothing of the spool at the path, writes nothing of
//! its own there, and ends with 1 (`listen/standing.rs`).
//!
//! The first act of every stop is the removal of `api.json`, so that a client that looks for the
//! daemon from then on finds none, however the rest of the stop goes. Each live stream then ends
//! after the frame under way (`live.rs`), and a body of telemetry under way gives way to the hooks
//! no more ([`stop_begins`]). The daemon takes no new connection, and closes each one that idles
//! between two requests at once, without the stages of a close, so that a client that keeps one and
//! does not look at it holds no stop for [`Bounds::drain`]. A request on its way then, of which the
//! daemon read no byte, is not served, as where a connection is closed to make room. The daemon
//! answers the requests under way, and ends with the code 0 once they are answered or once its
//! grace has passed ([`Bounds::grace`]), whichever comes first: a connection that is still under
//! way then is closed unanswered. Within the same grace it waits for each command whose work runs though its
//! client went, so that what the work did is recorded (`served.rs`, Work before a command). The waits of the handings ahead of the hooks that end a turn, which poll the timers
//! of the runtime of the serving from threads outside it, end before that runtime shuts down
//! (`Stopping`), and the handings and the drain leave the rest of the spool to the next start.
//! The drain is told to end then, and waited for within what is left of the grace alone. It
//! stops its parts in the reverse order of their starts, and has the hooks that wait for the events of a
//! session that comes back go to the writer without them (`hub/fold/line.rs`), since one of the form
//! `http` has no spool. It ends the writer thread of the store once
//! the jobs that wait in its queue are kept, and closes the store, so that the next opening needs
//! no check. It then writes the count of the asks that no rule answered since the last tick
//! (`ruled/late.rs`), and closes the file of the record of the hooks taken (`taken.rs`), which a
//! call of the hub that it did not wait for may still hold. It lets go of the lock of its home last, so
//! that a command line that waits for the lock to be free knows that the stop is done, and a start
//! that follows opens the store and reads the record at once. `daemon.json` stays for the next
//! start. A read of the standard input blocks and cannot be cancelled, so a thread of its own
//! watches it, and the stop does not wait for that thread. A daemon that the system ends at once,
//! as a crash, `kill -9` or a loss of power does, leaves the file, and a client that finds its port
//! closed finds no daemon.
//!
//! The stop takes no lock of the hub before its grace begins. It ends the live streams through a
//! handle that it took from the hub at the start of the serving (`live::Ending`), and not under the
//! lock of the hub, which a call under way holds as long as it runs, as a read of the API over a
//! large log may. Such a call runs on to its end on a blocking thread that the stop does not wait
//! for. Nor does the stop wait past its grace for the drain, whose pass hands each hook under that
//! lock: the thread of the drain says its end as it ends, the stop waits for that until the grace
//! has passed, and goes on without it where it did not come. A hand that then has the lock of the
//! hub hands nothing, as the daemon stops, so its hook stays in the spool, and the next start
//! takes it (`spool.rs`). Where the serving ended before a stop began, the drain is given a grace
//! of its own.

use core::fmt;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::io::{self, IoSlice, Read as _, Write as _};
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, RwLock, Weak, mpsc};
use std::task::{Context, Poll, Waker};
use std::thread;
use std::time::Duration;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::extract::connect_info::Connected;
use axum::http::header::{CONNECTION, CONTENT_LENGTH};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::Response;
use axum::serve::{IncomingStream, Listener};
use hive_api::contract::MAJOR;
use hive_api::contract::door::{API_FILE, ApiFile, Asked, BODY_MOST, Door, Reached, Token, admit};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::proof::{ProofKey, proof_header};
use hive_api::server::events::Listing;
use hive_api::server::{self, Answer, InstallationFacts};
use hive_claude::adapter::{ClaudeCode, HARNESS};
use hive_core::actor::Actor;
use hive_core::clock::{Clock, Entropy, draw};
use hive_core::event::log::LossAccepted;
use hive_core::id::SessionId;
use hive_core::time::Timestamp;
use hive_orch::timers::drive::{Answer as JobAnswer, Outside};
use hive_orch::timers::plan::LOOK_EVERY;
use hive_registry::file::{Files, Whose as WhoseLinks};
use hive_store::contract::{Reader, Store, StoreError};
use hive_store::ingest::Ingest;
use hive_store::ingest::places::Resolve;
use hive_store::log::writer::{GROUP_MOST, Log, Running};
use hive_store::sqlite::anew::{self, Kept as OldFile, Renewed};
use hive_store::sqlite::local::Roots;
use hive_store::sqlite::{Left, OpenError, Opened, SqliteStore};
use serde_json::value::RawValue;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore, oneshot, watch};

use super::command;
use super::defined::{Defined, OfFiles, Watching};
use super::diagnostics::Diagnostics;
use super::disk::{FilesOnDisk, FoldersOnDisk};
use super::ends::Ends;
use super::holder::{self, Connection, OwnEnd};
use super::home::{
    NotOwn, make_own_folder, read_api_file, remove_api_file, rights_line, write_api_file,
};
use super::hook_key::{self, Keys};
use super::hub::runs_on::{Found, LOOK_AGAIN, LOOK_SOON};
use super::hub::{
    DoorOfHooks, Given, HOOK_MOST, Hub, InOrder, Keeps, Kept as JobKept, Leaving, Looking,
    NotWritten, Parts, Ready, Rebuild, Request, Served, StopDoor, Telemetering, Waiting, Wanted,
    Works, lend, not_written, step_apart, with_the_log_followed, with_the_turn,
};
use super::ids;
use super::inbox::Looked;
use super::inbox::confirmed::Declares;
use super::inbox::sender::{Sender, UNASKED};
use super::inbox::serve::CONFIRMS;
use super::keep::QUEUE_OF_JOBS;
use super::kept::{self, KEPT_FILE, Kept, Took, read_kept, write_kept};
use super::launching::OfThisHome;
use super::live::{self, Feeding, Live, OwnReader, Ran};
use super::lock::{HomeLock, NotTaken};
use super::logs::{Rotating, Rotation, Stamped, say_anywhere, says};
use super::memory::GivesBack;
use super::parts::{self, Part, Stands, With};
use super::paths::{Own, STEER_OFF};
use super::picture::{self, EndsWith, Person, Picture, Reported};
use super::placing::accepted::{Losses, MakesAnew};
use super::placing::desk::Desk;
use super::placing::laid::{self, Call, Laid, SoFar};
use super::placing::lost::{self, Lost};
use super::placing::step::holds_from;
use super::proposals::weekly::Weekly;
use super::readings;
use super::ruled::{AskedBefore, Pause, Since, stated_in, waited_by_the_shim};
use super::served::{Aside, Beside, Command, Flight, Reading, Through, Write};
use super::sources::{Deadline, created, pause, proof_bytes, token_bytes};
use super::spool::aside::{Asides, Back};
use super::spool::{self, Cut, Drained, Got, Held, OPEN, SPOOL, Spooled, UNREAD};
use super::stamp::{SEED_BYTES, STAMP, Stamp};
use super::starting::{self, Starting, Step};
use super::steered;
use super::taken::Taken;
use super::telemetry::{GIVES_WAY_MOST, TELEMETRY_MOST};
use super::through::{AsRead, Doors};
use super::ui;
use super::waits::{self, BOUNDS, Waits};
use crate::enforce::Spawns;
use crate::rules::daemon::Rules;
use crate::rules::file::Unread;
use crate::rules::making::{Definitions, HomeProfiles};
use crate::sanitizer::HomeSanitizer;
use crate::sanitizer::guards::HomeGuards;
use crate::scheduler::{self, Seams};

mod front;
mod standing;

use front::{Facing, Front, OPENS_AFTER};
use standing::Standing;

/// How long the daemon waits on a client, and how often it looks at its spool, by numbers of its
/// own (the module doc, The serving and The stop). The contract binds no server to them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds {
    /// How long a head may take, from the start of its connection or from the first byte that came
    /// after the last answer.
    pub head: Duration,
    /// How long a body may take, from the moment its head passed the door.
    pub body: Duration,
    /// How long a close in stages reads on at most.
    pub drain: Duration,
    /// How long a stop waits for the connections under way, after it removed `api.json`.
    pub grace: Duration,
    /// How long a kept connection may idle between an answer and the first byte of the next
    /// request (the note of B07 on #14, Kept connections).
    pub idle: Duration,
    /// How long one write may wait for its client to take bytes, for every answer and every frame
    /// of a stream: past it the connection ends, as the cut-off of the live stream asks.
    pub write: Duration,
    /// How long the drain of the spool waits after a pass before it looks at the spool again, so
    /// that a hook spooled while the daemon serves is taken within it (the module doc, The
    /// start).
    pub spool: Duration,
    /// The most that an answer of the rules takes from the moment that the request of its hook
    /// comes: the queue, the ask, the commit and the wait for the sync together (`ruled.rs`, The
    /// time of an answer).
    pub ruled: Duration,
    /// The most that a turn of steer off and the question how it stands wait for the log and the projections
    /// (`steered.rs`, What a turn off waits for). A commit takes a small part of it, also on a disk that other
    /// programs keep busy.
    pub steer: Duration,
    /// How long the search of what was written while the sanitizer was closed waits before it looks again
    /// whether there is something to search (`unsearched.rs`).
    pub search: Duration,
    /// Whether no time ends the budget within which the drain hands the hooks of the spool ahead of
    /// an end or a read, for a test whose machine may be busy.
    #[cfg(test)]
    pub unhurried: bool,
}

impl Bounds {
    /// The bounds of the daemon: a head comes at once from a client of the loopback, and a body of
    /// [`HOOK_MOST`] bytes within a fraction of a second. A hook that its shim spooled while the
    /// daemon was busy waits ten seconds at most before the drain looks for it. An answer of the
    /// rules ends well before the shim gives up (`cli/hook/mod.rs`, `ANSWER_WAIT`), also where the
    /// timer of Windows runs a tick late.
    pub const DAEMON: Self = Self {
        head: Duration::from_secs(10),
        body: Duration::from_secs(30),
        drain: Duration::from_secs(2),
        grace: Duration::from_secs(3),
        idle: Duration::from_secs(120),
        write: Duration::from_millis(hive_api::contract::live::CUT_OFF_MS),
        spool: Duration::from_secs(10),
        ruled: Duration::from_millis(10),
        steer: Duration::from_secs(3),
        search: CLOSE_EVERY,
        #[cfg(test)]
        unhurried: false,
    };
}

/// The most connections that the daemon serves at once. A connection past them makes room by
/// closing the one that has idled longest between two requests; only where none idles is it closed
/// at once, so idle kept connections never lock out the command line or the web UI (the note of
/// B05 on #14, The limits of a request and of the connections).
pub const CONNECTIONS_MOST: usize = 256;

/// The most bytes that a close in stages reads on and drops. What a client sends beyond them is
/// left unread, and the client may see a reset.
pub const DRAIN_MOST: usize = 64 * 1024;

/// How often the daemon closes the runs whose sessions all ended long enough ago (the module doc,
/// The serving).
pub const CLOSE_EVERY: Duration = Duration::from_secs(60);

/// How long the search of what was written while the sanitizer was closed waits between two steps, so that a
/// long log takes a small part of a processor and of the disk (`unsearched.rs`).
pub const SEARCH_AGAIN: Duration = Duration::from_millis(100);

/// How the daemon is started.
#[derive(Clone, Debug)]
pub struct Config {
    /// The home.
    pub home: PathBuf,
    /// Whether the daemon stops when its standard input ends.
    pub until_stdin_ends: bool,
    /// Whether the daemon lets go of the console and the standard streams of the process that
    /// started it (`background.rs`), as a start in the background and a start at logon ask.
    pub detached: bool,
    /// The origin of the dev server of the web UI, which the door admits beside the daemon's own,
    /// and to which a page is sent (`--dev`).
    pub dev: Option<String>,
}

/// A daemon that listens: its socket, its hub, and what `api.json` says of it.
pub struct Started {
    /// The listener, bound to the loopback address.
    pub listener: TcpListener,
    /// The hub, behind the one lock of the daemon.
    pub hub: Arc<Mutex<Hub<SqliteStore>>>,
    /// The writer thread of the store, which the stop ends after the parts, before it closes the
    /// store (the module doc, The stop).
    pub running: Running,
    /// The home.
    pub home: PathBuf,
    /// The port that it listens on.
    pub port: u16,
    /// The proof key of `api.json`, with which the daemon proves its answers.
    pub proof: ProofKey,
    /// The lock of the home, which the stop lets go of as its last act.
    pub lock: HomeLock,
    /// Which port the start took, and why.
    pub took: Took,
    /// The writer of diagnostics, to which the parts of the daemon hand what they say.
    pub diagnostics: Diagnostics,
    /// The token of `api.json`, with which the drain hands the hooks of the spool to the hub.
    pub token: Token,
    /// The registry of the definition files, which the serving scans on the clock of the daemon,
    /// or `None` for a start given its world (`start_given`), which no scan changes.
    pub watching: Option<Watching>,
    /// The places of the hooks of the key that wait for the hub while it serves.
    places: Places,
}

/// How many times a start reads its `api.json` back where the system did not let it read the
/// file, as a program that scans files may hold it for an instant, and how long it pauses between
/// two reads (the module doc, The start).
const READS: u32 = 5;
const READ_PAUSE: Duration = Duration::from_millis(100);

/// How many folds of the log into the projections a start asks for where they fail, so that a read
/// of the store that fails for an instant does not end the start, and how long it pauses between
/// two: a start whose folds all fail ends with the error of the last (the module doc, The start).
const FOLDS: u32 = 5;
const FOLD_PAUSE: Duration = Duration::from_millis(100);

/// The whole of `hive daemon`: starts in the home of the config, serves until the stop that the
/// config names (the module doc, The stop), and stops. What it says while it serves goes to the
/// standard error through the writer of diagnostics (the module doc, The serving), or under
/// `--detached` to the logs of the home (`logs.rs`), and so does an error that ends its start.
pub fn run(config: &Config, clock: Arc<dyn Clock>, entropy: Arc<dyn Entropy>) -> io::Result<()> {
    let until_stdin_ends = config.until_stdin_ends;
    let (diagnostics, queue) = Diagnostics::new();
    if config.detached {
        console::let_go();
        queue.write_to(Stamped::new(
            Rotating::open(&config.home, Rotation::DAEMON)?,
            Arc::clone(&clock),
        ))?;
    } else {
        queue.write_to(io::stderr())?;
    }
    diagnostics.say_panics();
    if config.detached
        && let Some(line) = super::command::started_in_a_session()
    {
        diagnostics.say(line);
    }
    // On Windows the end of the session reaches the daemon through a window of its own, which
    // lets the session end once the guard `whole` is dropped after the stop (`session.rs`).
    #[cfg(windows)]
    let (session_ended, whole) = match super::session::watch() {
        Ok(watch) => (Some(watch.ended), Some(watch.stopped)),
        Err(error) => {
            diagnostics.say(format!(
                "hive daemon: the end of the session of the user is not heard, so a logoff may end the daemon before its stop: {error}"
            ));
            (None, None)
        }
    };
    #[cfg(not(windows))]
    let session_ended: Option<oneshot::Receiver<()>> = None;
    let started = match start(config, Arc::clone(&clock), entropy, diagnostics) {
        Ok(started) => started,
        Err(mut error) => {
            // A service tries again for as long as the home is held, and the log says the same words
            // once.
            let text = error.to_string();
            if config.detached
                && let Some(held) =
                    (error.get_mut()).and_then(|inner| inner.downcast_mut::<HomeHeld>())
            {
                held.said = says(&config.home, &text);
            }
            // The thread of the writer may not write before the process ends, and nobody reads the
            // standard error of a daemon that runs detached: its error goes to the logs at once.
            if config.detached
                && !HomeHeld::of(&error).is_some_and(HomeHeld::said)
                && let Ok(logs) = Rotating::open(&config.home, Rotation::DAEMON)
            {
                let _ = writeln!(Stamped::new(logs, clock), "hive daemon: {error}");
            }
            return Err(error);
        }
    };
    let served = serve(started, stopped(until_stdin_ends, session_ended));
    // The stop is done: `api.json` is gone, the store closed and the lock released.
    #[cfg(windows)]
    drop(whole);
    served
}

/// The console of the process on Windows, which a daemon that runs detached lets go of, and so does
/// what starts it again (`again.rs`).
pub(super) mod console {
    /// Lets go of the console of the process: that of the shell that started it, or the one that a
    /// Windows before Windows 11 24H2 makes for a start at logon, whose window then closes at once.
    /// Since that version the manifest of the program (`build.rs`) keeps the system from making
    /// one. A process without a console is left as it is.
    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "the call of Windows that lets a process go of its console, which the standard library does not give"
    )]
    pub(in crate::daemon) fn let_go() {
        // SAFETY: the call takes nothing and only detaches the process from its console; it fails
        // without harm where the process has none.
        let _ = unsafe { windows_sys::Win32::System::Console::FreeConsole() };
    }

    /// The systems other than Windows give a daemon started detached no console.
    #[cfg(not(windows))]
    pub(super) fn let_go() {}
}

/// Starts a daemon in a home: binds, makes the hub, which says what it says to `diagnostics`, and
/// writes `api.json`, which it reads back as its clients read it (the module doc, The start).
pub fn start(
    config: &Config,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    diagnostics: Diagnostics,
) -> io::Result<Started> {
    start_read_by(config, clock, entropy, diagnostics, read_api_file)
}

/// Starts a daemon as [`start`] does, its hub given `beside` in the place of what the files of the
/// home define (`defined.rs`): a world and a price table, or views that stand in for the
/// projections, as the test of the examples gives them. The start loads no registry, and the
/// serving scans none. The start sets the token and the origin of the dev server itself.
pub fn start_given(
    config: &Config,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    diagnostics: Diagnostics,
    beside: Given,
) -> io::Result<Started> {
    start_from(
        config,
        clock,
        entropy,
        diagnostics,
        read_api_file,
        Some(beside),
        OPENS_AFTER,
    )
}

/// Starts a daemon as [`start`] does, with `read` as the reader that reads `api.json` back: a test
/// gives one that finds the file as a file system without rights shows it.
fn start_read_by(
    config: &Config,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    diagnostics: Diagnostics,
    read: impl FnMut(&Path) -> io::Result<ApiFile>,
) -> io::Result<Started> {
    start_from(config, clock, entropy, diagnostics, read, None, OPENS_AFTER)
}

/// Starts a daemon as [`start_read_by`] does: its hub takes what the files of the home define,
/// loaded at the start, or is given `beside` as [`start_given`] says.
fn start_from(
    config: &Config,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    diagnostics: Diagnostics,
    mut read: impl FnMut(&Path) -> io::Result<ApiFile>,
    beside: Option<Given>,
    opens_after: Duration,
) -> io::Result<Started> {
    make_own_folder(&config.home)?;
    let lock = lock_of(
        &config.home,
        &mut || starting::word(&config.home).map(|word| word.process.id),
        &mut || command::answers(&config.home),
        &mut || pause(LOCK_PAUSE),
    )?;
    let begins = clock.now();
    // From here on the start says how far it is, until it writes its api.json or fails
    // (`starting.rs`).
    let begun = Starting::begin(&config.home);
    // The file of a daemon that was killed names a daemon that does not answer.
    if let Err(error) = remove_api_file(&config.home) {
        diagnostics.say(format!(
            "hive daemon: the {API_FILE} of the daemon before was not removed: {error}"
        ));
    }
    // The files of the readings of sessions whose end never came (the module doc, The start).
    if let Some(line) = readings::said(&config.home, readings::sweep(&config.home, clock.now())) {
        diagnostics.say(line);
    }
    let made = || draw(clock.as_ref(), entropy.as_ref()).map_err(io::Error::other);
    let home_ids = ids::kept(&config.home, made)?;
    if starting::moves(&config.home) {
        begun.starting().says(Step::Migrates);
    }
    let opened = SqliteStore::open_telling(
        &config.home,
        made()?,
        &Roots::of_this_process(),
        crate::cli::db::pause(),
        &|| begun.starting().says(Step::Renews),
    )
    .map_err(|error| not_opened(&config.home, error))?;
    for line in unsaid_lines(&config.home, &opened)
        .into_iter()
        .chain(opened_lines(&opened))
    {
        diagnostics.say(line);
    }
    let damaged = opened.store.damaged_rows();
    // The sanitizer of the home, which the rules ask and every text of the hub passes.
    let guard = (beside.as_ref())
        .and_then(|beside| beside.guard.clone())
        .unwrap_or_else(|| HomeSanitizer::of(&config.home, Arc::clone(&clock)));
    // The files of the home, whose kept checkouts are asked for while the port is bound (the module doc, The
    // start).
    let (beside, mut watching) = match beside {
        Some(beside) => (beside, None),
        None => {
            let watching = Watching::load(
                &config.home,
                home_ids,
                Arc::clone(&clock),
                Arc::new(FilesOnDisk),
                Arc::new(FoldersOnDisk),
                std::env::home_dir(),
            )
            .keeping(&diagnostics, || Box::new(opened.store.reader()));
            // Known before the first hook is served, and before the part takes them up again.
            let launches = OfThisHome::kept_in(&config.home).placed_by(&opened.store.reader());
            let given = Given {
                launches: Some(Arc::new(launches)),
                ..Given::default()
            };
            (given, Some(watching))
        }
    };
    // From here on a start that fails closes its store as a stop does.
    let mut closing = Closing {
        store: Some(opened.store),
        running: None,
    };
    // A kept file that does not read keeps no port: the start draws one, and says why.
    let kept = read_kept(&config.home).unwrap_or_else(|error| {
        diagnostics.say(format!(
            "hive daemon: the port of the start before is not known, as {KEPT_FILE} does not read: {error}"
        ));
        None
    });
    // The key of the hooks of the type `http`, which the start before kept (`hook_key.rs`).
    let (hook_keys, unread) = Keys::load(&config.home);
    if let Some(line) = unread {
        diagnostics.say(line);
    }
    let hook_keys = Arc::new(hook_keys);
    // The hooks of the type `http` name the port that the daemon last gave with their key, and go
    // to it whatever holds it, so a start binds that port first, and then the port of the start
    // before, which the web UI and telemetry found (`hook_key.rs`, The port of the hooks).
    let hooks_port = hook_keys.port();
    let before = kept.map(|kept| kept.port);
    let (listener, took) = kept::bind(&[hooks_port, before], entropy.as_ref())?;
    let port = took.port();
    diagnostics.say(said_of(took, hooks_port, before));
    if let Some(line) = hook_key::port_line(hooks_port, took) {
        diagnostics.say(line);
    }
    let token = Token::from_bytes(token_bytes().map_err(io::Error::other)?);
    let proof = ProofKey::from_bytes(proof_bytes().map_err(io::Error::other)?);
    let (node, person) = (home_ids.node, home_ids.person);
    let installation = InstallationFacts {
        node,
        person,
        zone: "UTC".to_owned(),
    };
    let origins = config.dev.iter().cloned().collect();
    let mut door = Door::new(port, token.clone(), Actor::Person { person }, origins);
    // The setting steer, by the log alone and before the door opens. The daemon holds it to its end or
    // until the person turns it off (`steered.rs`).
    if let Some(store) = &closing.store {
        let here = steered::Here::of(&config.home);
        let (on, line) = steered::at_start(&steered::stands(&store.reader(), node, &here));
        door.steer = on;
        if let Some(line) = line {
            diagnostics.say(line);
        }
    }
    let file = ApiFile {
        api: MAJOR,
        port,
        token: token.clone(),
        proof: proof.clone(),
    };
    // A start that takes long answers from here on that it starts. A start that fails drops the
    // front, which then removes the `api.json` that it wrote.
    let front = Front::open(
        listener,
        Facing {
            home: config.home.clone(),
            file: file.clone(),
            door: door.clone(),
            keys: Arc::clone(&hook_keys),
            clock: Arc::clone(&clock),
            dev: config.dev.clone(),
            starting: begun.starting(),
            diagnostics: diagnostics.clone(),
            bounds: front::BOUNDS,
            sends: front::SENDS,
        },
        opens_after,
    )?;
    // What the files of the home define, once the kept checkouts answered or their time ran out, before the hub is
    // made.
    let (beside, file_of_rules) = match &mut watching {
        None => (beside, None),
        Some(watching) => {
            watching.known();
            if let Some(line) = watching.said() {
                diagnostics.say(line);
            }
            let defined = watching.defined();
            guard.adds(defined.sanitizer);
            for line in guard.log_lines() {
                diagnostics.say(format!("hive daemon: {line}"));
            }
            let given = Given {
                world: defined.world,
                prices: defined.prices,
                declarations: Some(defined.declarations),
                policies: Some(defined.policies),
                standing: defined.standing,
                using: defined.using,
                ..beside
            };
            (given, Some(defined.rules))
        }
    };
    // The rule of the router asks the desk, on which the hub lays the facts of a spawn.
    let desk = Arc::new(Desk::default());
    // The daemon takes the person's answers where its door says that the setting steer is on, and
    // the list of rules then keeps them the person's (`crate::rules::order`).
    let guards = Arc::new(HomeGuards::new(guard.clone()));
    let (rules, guards) = match file_of_rules {
        Some(read) => {
            let spawns = Arc::clone(&desk) as Arc<dyn Spawns>;
            let asked = (spawns, Arc::clone(&guards));
            let kept = rules_kept(&config.home, read, door.steer, asked, &diagnostics)?;
            (Some(kept), Some(guards))
        }
        None => (beside.rules.clone(), beside.guards.clone()),
    };
    // The vault is read before the first job of the hub, whose texts would pass unchecked without.
    guard.ready();
    let given = Given {
        rules,
        guards,
        token: Some(token.clone()),
        dev: config.dev.clone(),
        hook_keys: Some(hook_keys),
        home: Some(config.home.clone()),
        starting: Some(begun.starting()),
        guard: Some(guard),
        ..beside
    };
    let started_at = clock.now();
    let node = installation.node;
    let (said, says_the_time) = (diagnostics.clone(), Arc::clone(&clock));
    let store = closing
        .store
        .take()
        .ok_or_else(|| io::Error::other("the store of the start is gone"))?;
    let picture = picture_of(person_of(&config.home, watching.as_ref()), &clock);
    let mut hub = Hub::folding(
        Parts {
            store,
            ingest: Ingest::new(home_ids),
            adapters: vec![Arc::new(ClaudeCode::observing())],
            door,
            installation,
            clock,
            entropy,
            diagnostics,
        },
        given,
    );
    // A sanitizer that is closed from the start on is told since then.
    hub.doors().asks();
    // The projections follow the log before a client can find the daemon (the module doc, The
    // start). A start that fails here closes its store as a stop does.
    if let Err(error) = followed(&mut hub, &config.home, || pause(FOLD_PAUSE)) {
        closing.store = hub.into_store();
        return Err(error);
    }
    let step = |step| begun.starting().says(step);
    let is_other = (hub.own_store())
        .is_some_and(|store| makes_indexes_anew(store, step, |line| said.say(line)));
    if is_other {
        // The setting steer is read once more below. The sessions that the home launched are known here only where
        // this start read them.
        let launches = (watching.is_some()).then(|| OfThisHome::kept_in(&config.home));
        if let Some(line) = hub.reads_again(launches) {
            said.say(line);
        }
    }
    // The whole log was read, so each of its rows that does not is counted (`placing/lost.rs`), and what the person
    // accepted of these holds no index back.
    let losses = hub.losses(damaged);
    if let Some(store) = hub.own_store() {
        makes_accepted_anew(store, &losses, None, step, |line| said.say(line));
    }
    let lost = Lost::of(losses.clone());
    let off = hub.counts_lost(lost, &steered::Here::of(&config.home));
    for line in lost::said(&losses).into_iter().chain(off) {
        said.say(line);
    }
    begun.starting().says(Step::Readies);
    // The hooks that the daemons of the home took, before the hub takes one, each held where the
    // store knows the position of its take (`taken.rs`).
    let (taken, lines) = Taken::open(&config.home, started_at, |at| hub.knows(at));
    for line in lines {
        said.say(line);
    }
    hub.record_takes(taken);
    // The inputs of the ends of turns that the daemons of the home kept (`ends.rs`).
    let (ends, lines) = Ends::open(&config.home);
    for line in lines {
        said.say(line);
    }
    hub.record_ends(ends);
    // The harnesses that the daemons of the home watched and that still run (`watch/kept.rs`).
    hub.keep_watch(&config.home);
    // The scheduler, over the book that the projections read (the module doc, The serving).
    hub.schedule(&config.home, started_at, Arc::new(Weekly(node)));
    // The jobs of the writer go by what readers of their own read of the disk, and a session whose folder gives no answer
    // waits for it (`picture.rs`, `waits.rs`).
    let (waits, lines) = Waits::open(&config.home, BOUNDS);
    for line in lines {
        said.say(format!("hive daemon: {line}"));
    }
    hub.go_by(&picture, waits);
    // A session that starts below a checkout has the registry add the checkout before its run is
    // filed (`defined.rs`, A checkout that a session starts in).
    if let Some(watching) = &watching {
        hub.watch_checkouts(watching.checkouts_by(std::env::home_dir(), &picture));
        hub.place_workers(desk, watching.grounds(std::env::home_dir()));
    }
    // The writer thread of the store takes the store from the hub, which writes through it from
    // here on (`keep.rs`).
    let mut writer = None;
    closing.running = Some(hub.hand_over(|store| {
        let (log, running) = Log::start(store, QUEUE_OF_JOBS)?;
        writer = Some(log.clone());
        Ok((log, running))
    })?);
    if let Some(writer) = writer {
        hub.makes_anew(making_anew(writer, losses, said.clone()));
    }
    // The writer of shadow mode decides once over the whole log, before the first hook (the module
    // doc of `router.rs`).
    if let Some(waiting) = hub.decide_shadow() {
        hub.shadow_decided(waiting.kept_now());
    }
    // The hub answers from here on: what comes before the daemon serves waits in the queue of the
    // listener. The word of the start goes then, and the api.json is written, again where the front
    // wrote it.
    hub.started_in(says_the_time.now().since(begins));
    let listener = front.over()?;
    drop(begun);
    if let Err(error) = write_api_file(&config.home, &file) {
        let _ = remove_api_file(&config.home);
        return Err(error);
    }
    // A file that the clients refuse names no daemon to them (the module doc, The start). A read
    // that the system did not let happen is tried again. The listener closes as the start ends.
    let mut reads = 1;
    while let Err(why) = read(&config.home) {
        if NotOwn::of(&why).is_some() || reads >= READS {
            let removed = remove_api_file(&config.home);
            return Err(not_taken(&config.home, &why, removed));
        }
        reads += 1;
        pause(READ_PAUSE);
    }
    let kept = Kept {
        port,
        process: std::process::id(),
        started_at,
    };
    if let Err(error) = write_kept(&config.home, &kept) {
        // A daemon whose start failed names no port: its api.json goes with it.
        let _ = remove_api_file(&config.home);
        return Err(error);
    }
    // Said once, at the start (the module doc of `home.rs`, A home that others may write).
    if let Some(line) = rights_line(&config.home) {
        said.say(line);
    }
    let running = closing
        .running
        .take()
        .ok_or_else(|| io::Error::other("the writer of the store did not start"))?;
    Ok(Started {
        listener,
        hub: Arc::new(Mutex::new(hub)),
        running,
        home: config.home.clone(),
        port,
        proof,
        lock,
        took,
        diagnostics: said,
        token,
        watching,
        places: Places::default(),
    })
}

/// The rules that the daemon keeps, their list in force made of `read`, what the registry read of
/// the file of rules at the start of the daemon of `home`, and its table published for the shim
/// (`crate::rules::daemon`). `takes_answers` says whether the daemon takes the person's answers to
/// the items of the inbox, and `spawns` what becomes of a worker that a session is about to spawn. The rules of
/// the sanitizer stand at the head of the list and ask `guards` (`crate::sanitizer::guards`). What came of it
/// is said.
fn rules_kept(
    home: &Path,
    read: Result<Definitions, Unread>,
    takes_answers: bool,
    (spawns, guards): (Arc<dyn Spawns>, Arc<HomeGuards>),
    diagnostics: &Diagnostics,
) -> io::Result<Arc<Rules>> {
    let profiles = Arc::new(HomeProfiles(home.to_owned()));
    let (rules, said) =
        Rules::start_guarded(home, read, profiles, takes_answers, spawns, Some(guards))?;
    for line in said {
        diagnostics.say(line);
    }
    Ok(Arc::new(rules))
}

/// Makes the indexes of the events anew that the read of the whole log found to be others than it gives, and says so
/// before and after (`hive_store::sqlite::indexes`). It is a write of as many bytes as they hold and then a read of the
/// whole file, each a step of the start of its own that `step` takes, so the start does it before anybody finds the
/// daemon: beside the serving, each hook would wait for that write. Where it is not made, as while anything else of the log
/// counts as damaged, where nobody can say whether an event is lost with it, on a full disk or where the file would not be
/// whole with the new index, the store stays as it is, each read goes by the log itself, and the start goes on. What nothing
/// waits for any more keeps no index from it, which [`makes_accepted_anew`] sees to.
///
/// It says whether there was such an index, as what was read by it before is to be read once more then, made anew or
/// not: from the read of the whole log on, a read by a kind goes by the table.
fn makes_indexes_anew(
    store: &mut SqliteStore,
    step: impl Fn(Step),
    mut say: impl FnMut(String),
) -> bool {
    let indexes = store.damaged_rows().indexes();
    if indexes.is_empty() {
        return false;
    }
    let names: Vec<String> = indexes.iter().map(ToString::to_string).collect();
    let names = names.join(" and ");
    step(Step::MakesAnew);
    say(format!(
        "hive daemon: a part of the store is damaged: {names}. Where nothing else of the log counts as damaged the daemon makes it anew, which can take a minute where the store is large"
    ));
    let made = store.makes_indexes_anew(|| {
        step(Step::HoldsWhole);
        say(format!(
            "hive daemon: {names}: the daemon holds the whole file of the store before it keeps what it made, which can take minutes where the store is large"
        ));
    });
    say(match made {
        Ok(()) => format!("hive daemon: made anew: {names}. No event of the log is lost with it"),
        Err(error) => format!(
            "hive daemon: not made anew: {names}. The store stays as it was, and each event that the log holds is served. Each start looks at it again: {error}"
        ),
    });
    true
}

/// Makes each index anew that still is not the one of the log, all of them at once, where nothing holds them back but what the
/// person accepted, by the log and by a `word` that it holds since a moment (`placing/accepted.rs`). It is the same at a
/// start and once the person said that word, and each says before and after what it does. Where something still waits for the
/// person, it begins nothing, and says of an index that they accepted what that one waits for. Where it fails, the indexes
/// hold nothing up all the same, as the reads go through the table, and each start tries it again. What this start tried
/// already it does not try twice.
fn makes_accepted_anew(
    store: &mut SqliteStore,
    losses: &Losses,
    word: Option<&LossAccepted>,
    step: impl Fn(Step),
    mut say: impl FnMut(String),
) {
    if word.is_none() && store.damaged_rows().left_the_indexes() {
        return;
    }
    let Some(accepted) = losses.lets_go(word) else {
        if let Some(waits) = losses.waits_for_more(word) {
            say(waits);
        }
        return;
    };
    let indexes = store.damaged_rows().indexes();
    if indexes.is_empty() {
        return;
    }
    let names: Vec<String> = indexes.iter().map(ToString::to_string).collect();
    let names = names.join(" and ");
    step(Step::MakesAnew);
    say(format!(
        "hive daemon: nothing waits for the word of the person that {names} may still name. The daemon makes that anew from the log. It takes up nothing meanwhile, which can take minutes where the store is large"
    ));
    let made = store.makes_accepted_anew(&accepted, || step(Step::HoldsWhole));
    say(match made {
        Ok(()) => format!("hive daemon: made anew: {names}"),
        // The making read the log once more, and it may have found what was not there before.
        Err(error) => losses.waits_for_more(word).unwrap_or_else(|| {
            format!(
                "hive daemon: not made anew: {names}. Nothing waits for that, and every event that the log holds is served without it. Each start tries it again, which helps where the reason is gone by then, as on a disk that was full: {error}"
            )
        }),
    });
}

/// The job that a word of the person begins ([`makes_accepted_anew`]). It runs alone on the writer, behind the group that
/// writes the word, and does nothing where that group was not kept.
fn making_anew(writer: Log, losses: Losses, diagnostics: Diagnostics) -> MakesAnew {
    MakesAnew::new(move |event, word| {
        let (losses, said) = (losses.clone(), diagnostics.clone());
        let queued = writer.try_alone(move |store| {
            let is_kept = store.get(uuid::Uuid::from_bytes(*event.as_bytes()));
            if matches!(is_kept, Ok(Some(_))) {
                makes_accepted_anew(store, &losses, Some(&word), |_| {}, |line| said.say(line));
            }
        });
        if let Err(why) = queued {
            diagnostics.say(format!(
                "hive daemon: no index is made anew after the word of the person, since {why}. The next start does it"
            ));
        }
    })
}

/// Asks the hub of a start for folds of the log into its projections while they fail, [`FOLDS`]
/// folds at most, the one at its making among them, with `pause` between two (the module doc, The
/// start): the error of the start where none passed, which names the home and the error of the
/// last fold.
fn followed<S>(hub: &mut Hub<S>, home: &Path, mut pause: impl FnMut()) -> io::Result<()>
where
    S: Store,
    S::Reader: Reader + Send + Sync,
{
    let mut folds = 1;
    while let Some(error) = hub.unfolded() {
        if folds >= FOLDS {
            return Err(io::Error::other(format!(
                "the projections of the home {} did not follow its log in {FOLDS} folds: {error}",
                home.display()
            )));
        }
        folds += 1;
        pause();
        hub.fold();
    }
    Ok(())
}

/// The store of a start that has not ended yet. A start that fails after its store opened drops it,
/// and the store is closed as a stop closes it: the writer thread first, where it started, and the
/// store then, so that the next opening needs no check (the module doc, The start).
struct Closing {
    store: Option<SqliteStore>,
    running: Option<Running>,
}

impl Drop for Closing {
    fn drop(&mut self) {
        let store = match self.running.take() {
            Some(running) => running.stop().ok(),
            None => self.store.take(),
        };
        if let Some(store) = store {
            let _ = store.close();
        }
    }
}

/// The error of a start whose store did not open: it names the home, and for a store that another
/// program writes, the file. The lock of the home is held, so no daemon of the home writes it.
fn not_opened(home: &Path, error: OpenError) -> io::Error {
    match error {
        OpenError::Busy(file) => io::Error::new(
            io::ErrorKind::ResourceBusy,
            format!(
                "another program writes the store {}, though no other daemon of the home runs. Stop that program, and start the daemon again",
                file.display()
            ),
        ),
        error => io::Error::other(format!(
            "the store of the home {} does not open: {error}",
            home.display()
        )),
    }
}

/// What a start says of the opening of its store, each once: the new file that it made of a damaged
/// one, the migrations that ran, the check
/// that ran because the last writer did not stop cleanly, and what it read again for a build before
/// that read other kinds. An opening that did none of them says nothing.
fn opened_lines(opened: &Opened) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(renewed) = &opened.renewed {
        lines.push(renewed_line(renewed));
    }
    if let Some(left) = &opened.left {
        lines.push(left_line(left));
    }
    if let Some(migrated) = &opened.migrated {
        lines.push(format!(
            "hive daemon: the store moved from schema {} to schema {}, and keeps the file before in {}",
            migrated.from,
            migrated.to,
            migrated.copy.display()
        ));
    }
    // A new file is checked whatever the stop was.
    let was_closed = opened.renewed.as_ref().is_some_and(|of| of.was_closed);
    if let Some(checked) = opened.checked.as_ref().filter(|_| !was_closed) {
        let found = if checked.problems.is_empty() {
            "nothing is wrong".to_owned()
        } else {
            format!("wrong: {}", checked.problems.join("; "))
        };
        lines.push(format!(
            "hive daemon: the store was checked, as its last writer did not stop cleanly: schema {}, {} events held: {found}",
            checked.schema, checked.counts.held
        ));
    }
    let reread = opened.reread;
    if reread != Default::default() {
        lines.push(format!(
            "hive daemon: the store read its events again for this build: {} read that a build before did not read, {} starts of runs that now hold their name, {} contested, {} that this build does not read",
            reread.read, reread.claimed, reread.contested, reread.unread
        ));
    }
    lines
}

/// What a start says of the new files of starts before it that no log of the home names. A daemon that ends between the last move
/// of a new file and its line in the log never said that there is one, and the old file is all that tells of it then.
fn unsaid_lines(home: &Path, opened: &Opened) -> Vec<String> {
    let made = opened.renewed.as_ref().map(|renewed| &renewed.kept);
    let Ok(kept) = anew::kept(home) else {
        return Vec::new();
    };
    let is_said = |kept: &OldFile| {
        let name = kept.file.file_name().unwrap_or_default();
        say_anywhere(home, &name.to_string_lossy())
    };
    (kept.iter())
        .filter(|kept| Some(*kept) != made && !is_said(kept))
        .map(unsaid_line)
        .collect()
}

/// What is known of a new file that an earlier start made of a damaged store: what the name of the old one says.
fn unsaid_line(kept: &OldFile) -> String {
    let lost = match kept.lost {
        0 => "No event is known to be lost with it".to_owned(),
        lost => format!(
            "At least {} could not be read any more, and `hive db check` names what is left",
            events(lost)
        ),
    };
    format!(
        "hive daemon: the file of the store was damaged, and Hive made a new one of everything that still read, at {}. No log of this home says so, as where the daemon ended before it did or ran in a terminal. {lost}. {}",
        kept.at,
        where_it_is(kept, false)
    )
}

/// A number of events.
fn events(count: u64) -> String {
    match count {
        1 => "1 event".to_owned(),
        count => format!("{count} events"),
    }
}

/// Where the old file of a damaged store is, with its journal, and what the person may do with it. It may go where the new file is known
/// to have all that the old one gave.
fn where_it_is(kept: &OldFile, has_all: bool) -> String {
    let journal = kept.journal();
    let (them, both) = match journal {
        None => ("it", "it"),
        Some(_) => ("them", "both"),
    };
    let journal = journal.map_or_else(String::new, |journal| {
        format!(", and its journal as {}", journal.display())
    });
    let goes = match has_all {
        true => format!(": you may delete {both}"),
        false => format!(
            ". A part of what the new one lacks may still be found there, so keep {both} until you know that you need none of it"
        ),
    };
    format!(
        "The damaged file is kept as {}{journal}. Hive does not use {them} any more and never removes {them}{goes}",
        kept.file.display()
    )
}

/// What SQLite finds wrong with a file, in brackets, by its first line.
fn found(problems: &[String]) -> String {
    match problems {
        [] => String::new(),
        [one] => format!(" ({one})"),
        [first, rest @ ..] => format!(" ({first}; and {} more)", rest.len()),
    }
}

/// What a start says of a damaged store of which it makes no new file, and with which it goes on. The next one tries again where the reason is
/// one of the moment.
fn left_line(left: &Left) -> String {
    let again = if left.for_now {
        " The next start tries again."
    } else {
        ""
    };
    format!(
        "hive daemon: the file of the store is damaged{}, and Hive made no new one of it: {}.{again} It goes on with the file as it is, and ends where it needs a page that does not read. What it writes there can be lost too. `hive db check` names what is lost by now",
        found(&left.problems),
        left.why
    )
}

/// What a start says of the new file that it made of a damaged store. Where its last writer did not close that one, the last events may be
/// missing, and nothing in the file says so. Where a part of a table is lost as well, more events may be lost than are known.
fn renewed_line(renewed: &Renewed) -> String {
    let lost = renewed.kept.lost;
    let what = match (lost, renewed.held.saturating_sub(lost)) {
        (0, held) if renewed.may_lack_more() => format!(
            "It holds {}. A page of the log did not read, and no event is known to be missing with it",
            events(held)
        ),
        (0, held) if renewed.cut + renewed.unended > 0 || renewed.ends_open => {
            format!("It holds {}", events(held))
        }
        (0, held) => format!("It holds every event that the damaged file names, {held} in all"),
        (lost, held) => format!(
            "It holds {}, and {}{} could not be read any more. `hive db check` names what is left",
            events(held),
            if renewed.tables.is_empty() {
                ""
            } else {
                "at least "
            },
            events(lost)
        ),
    };
    let unseen = if renewed.was_closed {
        ""
    } else {
        " The last ones before the stop may be missing, and nothing would name them."
    };
    let beside = match &renewed.tables[..] {
        [] => String::new(),
        tables => format!(
            " A part of these tables of the store is lost: {}.",
            tables.join(", ")
        ),
    };
    let cut = match renewed.cut {
        0 => String::new(),
        cut => format!(
            " A part of its journal does not hold, and a commit may have been cut there. Whether it ended nobody can tell, so {} of it at the most count as no loss. No other event gets such a number.",
            events(cut)
        ),
    };
    let unended = match renewed.unended {
        0 => String::new(),
        unended => format!(
            " Its journal ends in a commit without its end, of {} at the most, as a loss of power leaves one. The new file has none of them. Whoever wrote them may have been told that they were taken, as a hook is before its event is on the disk. They count as no loss, and the next events get their numbers.",
            events(unended)
        ),
    };
    // Where changes are named there, the words before say so.
    let open = if renewed.ends_open && renewed.cut + renewed.unended == 0 {
        " A part of its journal is of no commit that ended, or does not hold, and nobody can tell which events were in it."
    } else {
        ""
    };
    let found = found(&renewed.problems);
    let changed = match renewed.changed {
        0 => String::new(),
        1 => " 1 event has another text than the one that came, and `hive db check` names it."
            .to_owned(),
        many => format!(
            " {many} events have another text than the one that came, and `hive db check` names them."
        ),
    };
    format!(
        "hive daemon: the file of the store was damaged{found}, and Hive made a new one of everything that still read. {what}.{unseen}{cut}{unended}{open}{changed}{beside} {}",
        where_it_is(&renewed.kept, renewed.has_all())
    )
}

/// The pause of a start between two looks at a lock that it finds held.
const LOCK_PAUSE: Duration = Duration::from_millis(100);

/// How many times a start looks again at a lock that it finds held: two seconds of [`LOCK_PAUSE`].
const LOCK_LOOKS: u32 = 20;

/// Who holds the lock of a home, as a start that found it held knows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Holder {
    /// A daemon of the home, which answers.
    Answers,
    /// The process of this id, a daemon of the home that says that it starts.
    Starts(u32),
    /// A process that did neither.
    Unknown,
}

/// The lock of `home` for a start (the module doc, The start). One that is held is looked at again,
/// each time after `pauses`, unless a daemon of the home `starts`, by the process of its word, or
/// `answers`. Where nothing answers, that question may take seconds, so it is asked at the first look
/// and at the last, and the word is read at each.
fn lock_of(
    home: &Path,
    starts: &mut dyn FnMut() -> Option<u32>,
    answers: &mut dyn FnMut() -> bool,
    pauses: &mut dyn FnMut(),
) -> io::Result<HomeLock> {
    for look in 0..=LOCK_LOOKS {
        match HomeLock::take(home) {
            Ok(lock) => return Ok(lock),
            Err(NotTaken::Held(_)) => {}
            Err(not_taken) => return Err(not_taken.into()),
        }
        if let Some(process) = starts() {
            return Err(held(home, Holder::Starts(process)));
        }
        if (look == 0 || look == LOCK_LOOKS) && answers() {
            return Err(held(home, Holder::Answers));
        }
        if look < LOCK_LOOKS {
            pauses();
        }
    }
    Err(held(home, Holder::Unknown))
}

/// The error of a start that finds the lock of its home held by `holder`: it names the home, and the
/// process where it is known. That of a daemon that answers is the one of `daemon.json`, with its
/// port. Where nobody answers, that file may be of a daemon that is gone, and the system may have
/// given its id to another program: the process is named only where it was made before that daemon
/// wrote the file.
fn held(home: &Path, holder: Holder) -> io::Error {
    let kept = read_kept(home).ok().flatten();
    let home = home.display();
    let one = "One daemon serves a home: stop it with hive daemon stop";
    let text = match (holder, kept) {
        (Holder::Answers, Some(kept)) => format!(
            "a daemon of the home {home} runs already: the process {} listens on 127.0.0.1:{} since {}. {one}",
            kept.process, kept.port, kept.started_at
        ),
        (Holder::Answers, None) => {
            format!("a daemon of the home {home} runs already. {one}")
        }
        (Holder::Starts(process), _) => {
            format!("a daemon of the home {home} starts already, the process {process}. {one}")
        }
        (Holder::Unknown, Some(kept))
            if created(kept.process).is_some_and(|made| made <= kept.started_at) =>
        {
            format!(
                "the daemon of the home {home}, the process {}, holds its lock and does not answer: it is busy, it stops or it hangs. Look again with hive daemon status before you end it",
                kept.process
            )
        }
        (Holder::Unknown, _) => format!(
            "a process holds the lock of the home {home}, and no daemon of the home answers. Which process it is is not known"
        ),
    };
    io::Error::new(
        io::ErrorKind::AddrInUse,
        HomeHeld {
            text,
            served: holder != Holder::Unknown,
            said: false,
        },
    )
}

/// The error of a start that found the lock of its home held by another process.
#[derive(Debug)]
pub struct HomeHeld {
    text: String,
    served: bool,
    said: bool,
}

impl fmt::Display for HomeHeld {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for HomeHeld {}

impl HomeHeld {
    /// The one that `error` is, if it is one.
    pub fn of(error: &io::Error) -> Option<&Self> {
        error.get_ref()?.downcast_ref()
    }

    /// Whether a daemon of the home answered, or said that it starts: the home is served, or is about
    /// to be. Where none did, what holds the lock is unknown.
    pub fn served(&self) -> bool {
        self.served
    }

    /// Whether the last lines of the log of the home hold the same words already, of a start before
    /// this one.
    pub fn said(&self) -> bool {
        self.said
    }
}

/// What a start says of the port that it took, where it wanted `hooks`, the port that the hooks of
/// the form `http` name, and then `before`, the port of the start before: which of them it bound,
/// or which the system did not let it bind.
fn said_of(took: Took, hooks: Option<u16>, before: Option<u16>) -> String {
    let hooks = hooks.filter(|port| *port != 0);
    let before = before.filter(|port| *port != 0 && Some(*port) != hooks);
    let of_hooks = |port: u16| format!("the port that the hooks of the form http name, {port}");
    let of_before = |port: u16| format!("the port of the start before, {port}");
    match took {
        Took::Kept(port) if hooks == Some(port) => format!(
            "hive daemon: listens on 127.0.0.1:{port}, the port that the hooks of the form http name"
        ),
        Took::Kept(port) => match hooks {
            Some(hooks) => format!(
                "hive daemon: listens on 127.0.0.1:{port}, the port of the start before, as the system did not let it bind {}",
                of_hooks(hooks)
            ),
            None => {
                format!("hive daemon: listens on 127.0.0.1:{port}, the port of the start before")
            }
        },
        Took::Drawn(port) | Took::Picked(port) => {
            let refused: Vec<String> = hooks
                .map(of_hooks)
                .into_iter()
                .chain(before.map(of_before))
                .collect();
            if refused.is_empty() {
                format!("hive daemon: listens on 127.0.0.1:{port}, as no start before kept a port")
            } else {
                format!(
                    "hive daemon: listens on 127.0.0.1:{port}, as the system did not let it bind {}",
                    refused.join(", nor ")
                )
            }
        }
    }
}

/// The error of a start whose `api.json` does not read back as its clients read it (the module
/// doc, The start): which home, why, and a removal of the file that failed.
fn not_taken(home: &Path, why: &io::Error, removed: io::Result<()>) -> io::Error {
    let why = NotOwn::of(why).map_or_else(
        || {
            format!("does not read back: {why}. No client would find the daemon, so it does not serve")
        },
        |not_own| {
            format!(
                "is not this user's own: {not_own}. No client takes such a file, so the daemon does not serve: name a home on a file system that keeps the owner and the rights of its files"
            )
        },
    );
    let removed = removed.map_or_else(
        |error| format!(" The file could not be removed either: {error}."),
        |()| String::new(),
    );
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!(
            "the api.json that it wrote into {} {why}.{removed}",
            home.display()
        ),
    )
}

/// Serves a started daemon within the bounds of the daemon ([`Bounds::DAEMON`]) until `stopped`
/// ends, and then stops it ([`serve_within`]).
pub fn serve(
    started: Started,
    stopped: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    serve_within(started, stopped, Bounds::DAEMON)
}

/// What the definition files say, for a part that starts sessions by them: while the setting steer is on, and
/// `None` without it.
fn to_launch_by(hub: &Mutex<Hub<SqliteStore>>, watching: Option<&Watching>) -> Option<OfFiles> {
    let steer = (hub.lock().unwrap_or_else(PoisonError::into_inner))
        .door()
        .steer;
    watching.filter(|_| steer).map(Watching::files)
}

/// Serves a started daemon within `bounds` until `stopped` ends or a client asks for the stop
/// (`POST /daemon/stop`), and then stops it (the module doc, The stop): `api.json` is removed
/// first and the live streams end, what is under way is answered within the grace, the parts stop
/// in the reverse order of their starts, the writer thread of the store ends once the jobs that
/// wait are kept, the store closes, and the lock of the home goes last. The file is removed again
/// at the end, whether the serving ended well or not, and an error of that removal or of the store
/// is the error of the stop.
pub fn serve_within(
    started: Started,
    stopped: impl Future<Output = ()> + Send + 'static,
    bounds: Bounds,
) -> io::Result<()> {
    let Started {
        listener,
        hub,
        running,
        home,
        port,
        proof,
        lock,
        took: _,
        diagnostics,
        token,
        watching,
        places,
    } = started;
    // The record of the hooks taken, which the stop closes before it lets go of the lock, what has the
    // hooks go to the writer that wait for the events of a folded session, the count
    // of the asks that no rule answered, which it writes before that, the end of the live streams and
    // the jobs in flight, which the stop sends without the lock of the hub, and the door of the stop,
    // which judges and answers a stop asked through it without that lock.
    let (takes, line_goes, late, ending, flight, door_of_the_stop, door_of_the_hooks, rules, clock) = {
        let hub = hub.lock().unwrap_or_else(PoisonError::into_inner);
        (
            hub.takes(),
            hub.lets_its_line_go(),
            hub.write_late(),
            hub.ending(),
            hub.flight(),
            hub.door_of_the_stop(),
            hub.door_of_the_hooks(),
            hub.rules(),
            hub.clock(),
        )
    };
    let asked = Arc::new(Notify::new());
    let standing = Arc::new(Standing::new(
        home.clone(),
        lock,
        diagnostics.clone(),
        Arc::clone(&asked),
    ));
    let stands: Stands = {
        let standing = Arc::clone(&standing);
        Arc::new(move || standing.stands())
    };
    door_of_the_hooks.while_stands(Arc::clone(&stands));
    let files = to_launch_by(&hub, watching.as_ref());
    let read = watching.as_ref().map(Watching::files);
    let started = started_parts(
        &home,
        &stands,
        (read.as_ref(), files.as_ref()),
        &diagnostics,
        port,
        &hub,
        bounds.grace,
    );
    let mut parts = match started {
        Ok(parts) => parts,
        Err(error) => return Err(unstarted(error, &standing, running, &takes)),
    };
    let first = Arc::clone(&standing);
    let heard = Arc::clone(&asked);
    let stopped = async move {
        tokio::select! {
            () = stopped => {}
            () = heard.notified() => {}
        }
        let _ = first.remove_api_file();
        // Each live stream ends after the frame under way, so that the grace waits on none. The
        // end takes no lock of the hub, which a call under way may hold for minutes, so that the
        // grace begins here (the module doc, The stop).
        stop_begins(&ending, &flight);
    };
    let stopping = Arc::new(Stopping::default());
    let of_the_ends = Arc::clone(&stands);
    let of_the_scans = Arc::clone(&stands);
    let doors = (hub.lock().unwrap_or_else(PoisonError::into_inner)).doors();
    let took_all = (hub.lock().unwrap_or_else(PoisonError::into_inner)).spool_taken();
    let underway = (hub.lock().unwrap_or_else(PoisonError::into_inner)).underway();
    let drain = Arc::new(Drain {
        home: home.clone(),
        hub: Arc::clone(&hub),
        port,
        token,
        diagnostics: diagnostics.clone(),
        doors,
        waiting: of_the_waiting(&hub),
        clock: Arc::clone(&clock),
        stopping: Arc::clone(&stopping),
        flight: Arc::default(),
        sessions: Mutex::default(),
        missed: Mutex::default(),
        cut: Arc::default(),
        nowhere: Mutex::default(),
        took_all,
        stands,
    });
    let before: Before = Some({
        let drain = Arc::clone(&drain);
        Arc::new(move |end: &End, within: &mut Deadline| {
            #[cfg(test)]
            if bounds.unhurried {
                *within = super::sources::Hand::default().deadline();
            }
            drain.ahead(end, within)
        })
    });
    // The ticks of the drain: one waits at most, and the stop sends one more to end the thread.
    let (tick, ticks) = mpsc::sync_channel::<()>(1);
    if let Some((picture, _)) = drain.doors.folders() {
        ticks_on_answer(picture, &tick);
    }
    // The end of the thread of the drain, which it says as it ends, or as it panics, and which the
    // stop waits for within its grace alone.
    let (drain_ends, drain_ended) = oneshot::channel::<()>();
    let of_the_search = Arc::clone(&of_the_ends);
    let of_the_looks = Arc::clone(&of_the_ends);
    let served = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .and_then(|runtime| {
            // The listener takes connections from here on, and they wait in its queue until the
            // runtime accepts them: the drain starts once the daemon serves.
            let draining = thread::Builder::new()
                .name("spool".to_owned())
                .spawn(move || {
                    drain.run(&ticks);
                    let _ = drain_ends.send(());
                });
            match &draining {
                Ok(_) => {
                    runtime.spawn(drain_on_the_tick(tick.clone(), bounds.spool));
                }
                Err(error) => diagnostics.say(format!(
                    "hive daemon: the spool was not drained, so the next start takes it: {error}"
                )),
            }
            runtime.spawn(close_on_the_tick(Arc::clone(&hub), of_the_ends));
            runtime.spawn(search_on_the_tick(
                Arc::clone(&hub),
                of_the_search,
                bounds.search,
            ));
            runtime.spawn(look_on_the_clock(Arc::clone(&hub)));
            runtime.spawn(decide_on_notice(Arc::clone(&hub)));
            runtime.spawn(look_who_runs_on(Arc::clone(&hub), of_the_looks));
            if let Some(watching) = watching {
                runtime.spawn(scan_on_the_clock(
                    watching.while_stands(Arc::clone(&of_the_scans)),
                    of_the_scans,
                    tick.clone(),
                    rules,
                    Arc::clone(&hub),
                    diagnostics.clone(),
                ));
            }
            let waiting = places.clone();
            let (served, grace) = runtime.block_on(transport(
                listener,
                hub,
                proof,
                stopped,
                Stop {
                    asked,
                    door: Some(door_of_the_stop),
                    hooks: Some(door_of_the_hooks),
                    places,
                },
                (bounds, clock),
                before,
            ));
            // A hook of the key that came whole has no spool: those that wait for the hub are waited
            // for, within what is left of the grace, though their clients went. A serving that no
            // connection held ended as the stop began, and gives no grace: it begins here then. So are the
            // commands whose work runs (`served.rs`, Work before a command).
            let grace = runtime.block_on(async move {
                let mut grace = grace.unwrap_or_else(|| Deadline::after(bounds.grace));
                waiting.empty(&mut grace).await;
                underway.empty(&mut grace).await;
                Some(grace)
            });
            // A connection still under way after the grace is dropped, not waited for. The drain
            // ends after the hook that it hands over, and leaves the rest in the spool, within
            // what is left of the grace; a drain that waits for the lock of the hub then is not
            // waited for, and is let run on (the module doc, The stop).
            let ended =
                drained_within(&runtime, &stopping, &tick, drain_ended, grace, bounds.grace);
            shut_down(runtime, &stopping);
            if let Ok(draining) = draining
                && ended
            {
                let _ = draining.join();
            }
            served
        });
    for part in parts.iter_mut().rev() {
        part.stop();
    }
    // Nobody hands a hook any more but a call that the stop did not wait for. The writer ends below once it
    // ran what waits in its queue, and a hook that waits for the events of its session is not in it.
    line_goes();
    let stored = if standing.stands() {
        closed(running)
    } else {
        let_the_store_go(running)
    };
    if let Err(error) = &stored {
        diagnostics.say(format!(
            "hive daemon: the store did not close cleanly: {error}"
        ));
    }
    // The count belongs to the home of this daemon, and not to another at its path.
    if let Some(late) = late
        && standing.stands()
    {
        late.run();
    }
    // A call of the hub that the runtime did not wait for may hold the hub still, and with it the
    // file of the record, which a start that follows could not read on Windows.
    close_takes(&takes);
    let removed = standing.remove_api_file();
    let left = standing.leave();
    served.and(stored).and(removed).and(left)
}

/// Tells the drain to end once the stop is set (the module doc, The stop), and says whether its
/// thread ended within the grace. The stop ends the waits of the handings ahead of the ends first,
/// as [`shut_down`] does. The drain, told by the stop and woken by `tick` where it waits for its
/// tick, ends after the hook that it hands, and says so on `ended`: it is waited for on `runtime`
/// until `grace` has passed, what is left of the grace of the stop, or a grace of `bound` where the
/// serving ended before a stop began. A pass that waits for the lock of the hub, which a call under
/// way may hold for minutes, so holds the stop no longer than the grace: its thread runs on, hands
/// nothing once it has the lock, and its hook stays in the spool for the next start.
fn drained_within(
    runtime: &tokio::runtime::Runtime,
    stopping: &Stopping,
    tick: &mpsc::SyncSender<()>,
    ended: oneshot::Receiver<()>,
    grace: Option<Deadline>,
    bound: Duration,
) -> bool {
    stopping.stop();
    let _ = tick.try_send(());
    runtime.block_on(async move {
        let mut grace = grace.unwrap_or_else(|| Deadline::after(bound));
        tokio::select! {
            biased;
            _ = ended => true,
            () = &mut grace => false,
        }
    })
}

/// Begins the stop of the serving without the lock of the hub (the module doc, The stop): each
/// live stream ends after the frame under way, and each body of telemetry under way gives way no
/// more, so that the rest of its parts are handed and it is answered within the grace.
fn stop_begins(ending: &live::Ending, flight: &Flight) {
    ending.end();
    // A body that gives way looks again, and finds the stop.
    flight.wake();
}

/// Shuts the runtime of the serving down without waiting for what is under way, once the stop is
/// set (the module doc, The stop): the waits of the handings ahead of the ends, which poll its
/// timers from threads outside it, end first, so that none polls a timer of a runtime that
/// stopped.
fn shut_down(runtime: tokio::runtime::Runtime, stopping: &Stopping) {
    stopping.stop();
    runtime.shutdown_background();
}

/// Whether the daemon stops (the module doc, The stop): set before the runtime of the serving shuts
/// down. The passes of the drain end on it, and so does each wait of a handing ahead of an end on a
/// timer of that runtime, from a thread outside it: the stop tells the waits under way, and the
/// runtime shuts down once the last of them ended.
#[derive(Default)]
struct Stopping {
    /// Set once the stop began.
    stops: AtomicBool,
    /// Told to the waits under way once the stop began.
    told: Notify,
    /// Held for reading by each wait under way, and taken for writing by the stop once it told
    /// them, so that the stop goes on once they ended.
    waits: RwLock<()>,
}

impl Stopping {
    /// Whether the stop began.
    fn stops(&self) -> bool {
        self.stops.load(Ordering::SeqCst)
    }

    /// Begins the stop: sets it, tells the waits under way, and returns once each of them ended.
    fn stop(&self) {
        self.stops.store(true, Ordering::SeqCst);
        self.told.notify_waiters();
        drop(self.waits.write().unwrap_or_else(PoisonError::into_inner));
    }

    /// Runs `wait`, which polls a timer of `runtime`, on this thread outside the runtime until it
    /// ends: what it gave, or `None` where the stop began first, before it or while it waited, and
    /// `wait` is then not polled again.
    fn waited<T>(
        &self,
        runtime: &tokio::runtime::Handle,
        wait: impl Future<Output = T>,
    ) -> Option<T> {
        let _waits = self.waits.read().unwrap_or_else(PoisonError::into_inner);
        runtime.block_on(async {
            let told = self.told.notified();
            tokio::pin!(told);
            // A stop that begins from here on is told to this wait.
            told.as_mut().enable();
            if self.stops() {
                return None;
            }
            tokio::select! {
                biased;
                () = told => None,
                gave = wait => Some(gave),
            }
        })
    }
}

/// Closes the file of the record of the hooks taken, once the writer of the store has ended and
/// its last answers wrote it (`Taken::close`).
fn close_takes(takes: &Mutex<Taken>) {
    takes.lock().unwrap_or_else(PoisonError::into_inner).close();
}

/// Ends the writer thread of the store once the jobs that wait are kept, and closes the store, so
/// that the next opening needs no check (the module doc, The stop).
fn closed(running: Running) -> io::Result<()> {
    running
        .stop()
        .and_then(SqliteStore::close)
        .map_err(|error: StoreError| io::Error::other(format!("the store did not close: {error}")))
}

/// Ends a daemon one of whose parts did not start, as `error` says, and gives the error of its end. Where
/// the home at the path is another's by then, or none, which is a reason for a part not to start, it ends as
/// the stop for that does: it leaves what is there, and says that its home is gone.
fn unstarted(
    error: io::Error,
    standing: &Standing,
    running: Running,
    takes: &Mutex<Taken>,
) -> io::Error {
    let _ = standing.remove_api_file();
    let _ = if standing.stands() {
        closed(running)
    } else {
        let_the_store_go(running)
    };
    close_takes(takes);
    match standing.leave() {
        Err(gone) if !standing.stands() => gone,
        _ => error,
    }
}

/// Ends the writer thread of the store as [`closed`] does, and lets the store go without its close,
/// where the home at the path is another's, or none (`listen/standing.rs`). The close removes the
/// files of the bodies that wait for it by the path of the home, where the same body may be one of
/// the other home. The files that the store holds open are those of the home that went, wherever it
/// is now: it is not marked as closed, so the next opening of it checks it and goes on from its
/// journal, which holds every commit.
fn let_the_store_go(running: Running) -> io::Result<()> {
    match running.stop() {
        Ok(store) => {
            drop(store);
            Ok(())
        }
        Err(error) => Err(io::Error::other(format!("the store did not end: {error}"))),
    }
}

/// The drain of the spool of a home into its hub (the module doc, The start and The serving).
///
/// Its locks are taken in one order: where a thread holds two of them, it took the lock of the hub
/// before that of [`Drain::flight`]. A [`Flying`] that is dropped takes the lock of the flight, and
/// one may be dropped under the lock of the hub, as where the call on the hub spawns the answer of
/// a handing on a runtime that has shut down, which drops it at once, or where the hub panics. So
/// [`Drain::hand`] takes the lock of the hub first, and no thread waits for the lock of the hub
/// while it holds that of the flight: a drain thread cannot wait on a thread that waits on it, and
/// it ends once its pass ends. The locks of [`Drain::sessions`] and [`Drain::missed`] are held
/// alone, and no other lock is taken under them.
struct Drain {
    home: PathBuf,
    /// The hub, whose lock comes before that of [`Drain::flight`] where a thread holds both.
    hub: Arc<Mutex<Hub<SqliteStore>>>,
    port: u16,
    token: Token,
    diagnostics: Diagnostics,
    /// What reads a hook before the hub is asked, taken from the hub once, so that a pass waits for no
    /// call on the hub before it hands one.
    doors: Doors,
    /// What a pass asks of the sessions that wait for their folder ([`Drain::waited`]), taken from the hub once for the same reason.
    waiting: Option<OfTheWaiting>,
    /// The clock of the daemon, by which what lies aside in the spool goes.
    clock: Arc<dyn Clock>,
    stopping: Arc<Stopping>,
    /// The files of the spool whose hooks are in flight: each from the hand that queued its job
    /// until its file is settled, with what became of its hook once its job ended (the module doc,
    /// The serving). Its lock is taken after that of the hub where a thread holds both.
    flight: Arc<Mutex<HashMap<PathBuf, Outcome>>>,
    /// The session of the hook of each file of the spool of Claude Code that the drain read, read
    /// once: a file of the spool never changes after it is written (the module doc, The serving).
    sessions: Mutex<HashMap<PathBuf, Option<String>>>,
    /// The passes in a row that did not read each file of the spool that a pass left, as the
    /// system did not let them ([`passes`]). A file missed in [`MISSES`] passes in a row is
    /// marked: the handing ahead of an end passes over it, as over a file of another session,
    /// until a read of it ([`Drain::learned`], the module doc, The serving).
    missed: Mutex<HashMap<PathBuf, u32>>,
    /// The last line of a handing that ended before its last hook, for each that asks for one
    /// ([`End::what`]), so that it is said once until it changes ([`handed_line`]).
    cut: Arc<Mutex<HashMap<&'static str, String>>>,
    /// The sessions that wait of whose folder each pass heard that nothing is there, with the time of the first of these passes
    /// ([`Drain::waited`]).
    nowhere: Mutex<BTreeMap<SessionId, Timestamp>>,
    /// Whether a pass took all that the spool held, which the tick of the hub reads ([`Hub::spool_taken`]).
    took_all: Arc<AtomicBool>,
    /// Whether the home at the path is still the one of the daemon (`listen/standing.rs`).
    stands: Stands,
}

/// What was left for a folder, what is known of the disk, and the sessions that wait for theirs.
type OfTheWaiting = (Leaving, (Picture, Arc<Mutex<Waits>>));

/// The same, of `hub`, which has none where it goes by no picture.
fn of_the_waiting(hub: &Mutex<Hub<SqliteStore>>) -> Option<OfTheWaiting> {
    let hub = hub.lock().unwrap_or_else(PoisonError::into_inner);
    hub.leaving().zip(hub.picture_and_waits())
}

/// What became of the hook of a file in flight once its job ended, as one that waits for it learns
/// it: whether the hook is settled, taken or refused for what it holds, or stays for a pass. It
/// closes without a word where the one that handed it ended without knowing.
type Outcome = watch::Receiver<Option<bool>>;

/// What became of the hand of one hook of the spool to the hub ([`Drain::hand`]).
enum Hand {
    /// The hub took it: its job, whose file is in flight from here on, or a whole answer that
    /// refuses it for what it holds.
    Given(Box<Served>),
    /// Its file is in flight: another handed it, settles it, and says what became of it.
    Flying(Outcome),
    /// The queue of the keeper is full, or the keeper stopped: the hub answered `503 busy`.
    Busy(Answer),
}

/// The files that one hand of the drain, or one handing, put in flight, which leave the files in
/// flight of the drain once this is dropped, after they are settled ([`Drain::hand`]).
#[derive(Default)]
struct Flying {
    flight: Arc<Mutex<HashMap<PathBuf, Outcome>>>,
    /// Each file, with what tells those that wait for it what became of its hook.
    files: Vec<(PathBuf, watch::Sender<Option<bool>>)>,
}

impl Flying {
    /// None yet, of the files in flight `flight`.
    fn of(flight: &Arc<Mutex<HashMap<PathBuf, Outcome>>>) -> Self {
        Self {
            flight: Arc::clone(flight),
            files: Vec::new(),
        }
    }

    /// Puts `file` in flight in `flight`, the files in flight of the drain under their lock.
    fn add(&mut self, flight: &mut HashMap<PathBuf, Outcome>, file: &Path) {
        let (tell, told) = watch::channel(None);
        flight.insert(file.to_path_buf(), told);
        self.files.push((file.to_path_buf(), tell));
    }

    /// Tells those that wait for the files in flight whether the hook of each is settled,
    /// `settled`, in the order in which the files were put in flight. A file of which it says
    /// nothing is told nothing, and its outcome closes once this is dropped.
    fn tell(&self, settled: impl IntoIterator<Item = bool>) {
        for ((_, tell), settled) in self.files.iter().zip(settled) {
            tell.send_replace(Some(settled));
        }
    }
}

impl Drop for Flying {
    fn drop(&mut self) {
        let mut flight = self.flight.lock().unwrap_or_else(PoisonError::into_inner);
        for (file, _) in &self.files {
            flight.remove(file);
        }
    }
}

/// The same for the hooks of the spool with `stamps`, some of which may have been taken to wait for the folder of their session, in a
/// file of their own (`waits.rs`). One of which the disk may not hold that stays in the spool, as a hook that another hands, and
/// holds up none of another session.
fn once_held<S>(
    hub: &Mutex<Hub<S>>,
    stamps: &[Stamp],
    taken: &mut [io::Result<()>],
    diagnostics: &Diagnostics,
) where
    S: Store,
    S::Reader: Reader + Send + Sync,
{
    if taken.iter().any(Result::is_ok) {
        let waits = hub.lock().unwrap_or_else(PoisonError::into_inner).waits();
        let unsynced = waits.map(|waits| locked(&waits).sync()).unwrap_or_default();
        for line in &unsynced.says {
            diagnostics.say(format!("hive daemon: {line}"));
        }
        for (stamp, taken) in stamps.iter().zip(taken.iter_mut()) {
            if taken.is_ok() && unsynced.holds(stamp) {
                *taken = Err(io::Error::new(
                    io::ErrorKind::ResourceBusy,
                    "the disk may not hold it where it waits",
                ));
            }
        }
    }
    once_synced(hub, taken);
}

/// Waits on this thread, which may block, until the store of `hub` is synced to the disk through
/// the jobs that took the hooks of the spool of which `taken` says what became: a hook is
/// answered before its job is synced (`hub.rs`), and the file of a hook that a job took goes only
/// once a loss of power can no longer take the hook out of the log (the module doc, The serving).
/// The close of the store syncs it and calls what waits, and only where a sync failed does each
/// hook taken stay for a later pass or start, which the record of the takes keeps from being taken
/// twice. A hook refused, or not taken, is as it was, and nothing is waited for where none was
/// taken.
fn once_synced<S>(hub: &Mutex<Hub<S>>, taken: &mut [io::Result<()>])
where
    S: Store,
    S::Reader: Reader + Send + Sync,
{
    if !taken.iter().any(Result::is_ok) {
        return;
    }
    let (synced, sync) = mpsc::sync_channel(1);
    hub.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .once_synced(Box::new(move || {
            let _ = synced.send(());
        }));
    if sync.recv().is_ok() {
        return;
    }
    for taken in taken.iter_mut().filter(|taken| taken.is_ok()) {
        *taken = Err(io::Error::other(
            "the store was not synced through the take of the hook, as a sync failed or the store closed",
        ));
    }
}

/// Whether what became of a hook settles it: taken, or refused for what it holds, which moves its
/// file aside and holds no hook back (the module doc, The serving).
fn settles(taken: &io::Result<()>) -> bool {
    taken.as_ref().map_or_else(
        |error| error.kind() == io::ErrorKind::InvalidData,
        |()| true,
    )
}

impl Drain {
    /// Drains the spool at once and at each of `ticks`, until the daemon stops ([`passes`]), and
    /// counts the passes in a row that missed each file ([`Drain::missed`]).
    fn run(&self, ticks: &mpsc::Receiver<()>) {
        passes(
            &self.home,
            ticks,
            &self.stopping.stops,
            &self.missed,
            || self.put_back(),
            || self.pass(),
            |line| self.diagnostics.say(line),
        );
    }

    /// Puts back into the spool what an earlier build set aside and this one reads ([`spool::aside::put_back`]).
    /// Nothing goes back in a home that is not the daemon's any more, as no pass touches it ([`Drain::pass`]).
    fn put_back(&self) -> io::Result<Back> {
        if !(self.stands)() {
            return Ok(Back::default());
        }
        spool::aside::put_back(&self.home, &spool::BOUND)
    }

    /// Whether the passes of the drain missed the file or the folder at `path` in each of [`MISSES`] passes in
    /// a row, as the system did not let them read it, so that the handing ahead of an end passes over
    /// it (the module doc, The serving).
    fn marked(&self, path: &Path) -> bool {
        self.missed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(path)
            .is_some_and(|passes| *passes >= MISSES)
    }

    /// One pass of the drain: takes what the spool holds ([`Drain::give`], [`Drain::kept`]), whose
    /// batches it settles once the store is synced through them ([`once_held`]), and then reads
    /// once the session of each hook of Claude Code that it left and the drain does not know yet
    /// ([`Drain::learn`]). A pass that ended before the last hook gives what it did with its error.
    /// A pass over the spool of a home that is not the daemon's any more touches nothing.
    ///
    /// The sanitizer searches what is set aside, and makes its matcher first where the vault changed:
    /// the pass runs on a thread of its own, and holds no lock then.
    fn pass(&self) -> Result<Drained, Cut> {
        if !(self.stands)() {
            return Ok(Drained::default());
        }
        self.doors.ready();

        let drained = spool::drain_batched(
            &self.home,
            BATCH_MOST,
            &Asides {
                masks: &|bytes| self.doors.searched(bytes),
                now: Some(self.clock.now()),
            },
            |hook, body| self.give(hook, body),
            |waiting, flying| self.kept(waiting, flying),
            |stamps, taken| once_held(&self.hub, stamps, taken, &self.diagnostics),
        );
        self.learn();
        self.waited();
        // What a pass left may be of a session that nothing else tells of.
        let is_whole = (drained.as_ref()).is_ok_and(|did| did.stay == 0 && did.left.is_empty());
        if is_whole {
            self.took_all.store(true, Ordering::SeqCst);
        }
        drained
    }

    /// Hands the inputs of each session that waited for its folder to the keeper, where the folder and its checkouts are known now,
    /// where the log holds the run of the session already, or where nothing is there and the wait is over (`waits.rs`). The question for it is asked
    /// again in each pass of the picture, so it is read again until it does. No scan goes by the picture, so its pass is begun
    /// here, also while nobody waits: what the last one was asked is read anew, and what nobody asks for any more is forgotten.
    fn waited(&self) {
        let Some((leaving, (picture, waits))) = &self.waiting else {
            return;
        };
        let waits = &**waits;
        leaving.asks_again();
        // Where nothing came of it the hub is not asked, so that a pass with nothing to hand waits for no call on it.
        if leaving.has_shadow_know_more() {
            with_the_turn(&self.hub, |_| false, Hub::shadow_knows_more);
        }
        for line in locked(waits).reads_again() {
            self.diagnostics.say(format!("hive daemon: {line}"));
        }
        let mut waiting = locked(waits).waiting();
        // One that began after now has a stamp from before the clock was set back, and what was read before this pass may be from
        // before it. So the folder is read anew for it.
        let began = picture.now();
        for one in &mut waiting {
            one.since = one.since.min(began);
        }
        let heard =
            std::mem::take(&mut *self.nowhere.lock().unwrap_or_else(PoisonError::into_inner));
        let mut filed = None;
        for one in &waiting {
            let folder = Reported::by_a_hook(one.folder.clone());
            let known = picture.reported_since(&folder, Some(one.since));
            let known = known.or_else(|not| {
                // Where the last pass is longer ago than an answer counts, the one that it had brought is too old, and so would be
                // the one of each pass behind it. One that gives no answer is waited for by nobody.
                if not.why.is_none() {
                    picture.look_all_over(&folder, picture::WITHIN);
                }
                picture.reported_since(&folder, Some(one.since))
            });
            let known = known.or_else(|_| picture.reported_or_not(&folder, Some(one.since)));
            // A folder that gives no answer now is known by its last one, from before the session too, and its checkouts are not.
            let known = known.and_then(|_| leaving.is_known(&folder, one.since));
            let mut is_filed = |session: SessionId| {
                let filed = filed.get_or_insert_with(|| {
                    let sessions = waiting.iter().map(|one| one.session);
                    with_the_turn(&self.hub, |_| true, |hub| hub.filed(sessions))
                });
                filed.contains(&session)
            };
            let ends = match known {
                Ok(()) => EndsBy::Answered,
                // A part of what waited went there before a stop.
                _ if is_filed(one.session) => EndsBy::Filed,
                Err(unread) if self.is_over(waits, one.session, &unread, &heard) => EndsBy::Over,
                _ => continue,
            };
            if let Err(error) = self.goes_on(waits, one, ends) {
                self.diagnostics.say(format!(
                    "hive daemon: session {} waits no more for its folder, and what waited does not go to the log now: {error}",
                    one.session
                ));
            }
        }
    }

    /// Whether a session waits no more for a folder of which nobody knows, or for its checkouts. It waited for a day, and not for a
    /// drive that gives no answer ([`Unread::ends`](picture::Unread::ends)). That was so in each pass for as long as two questions take
    /// that go out one after the other: a drive that comes back may say something else for a moment. `heard` is what the pass before
    /// noted.
    fn is_over(
        &self,
        waits: &Mutex<Waits>,
        session: SessionId,
        unread: &picture::Unread,
        heard: &BTreeMap<SessionId, Timestamp>,
    ) -> bool {
        if unread.ends() == EndsWith::WithAnAnswer {
            return false;
        }
        let now = self.clock.now();
        // One of a clock that was ahead then tells nothing.
        let first = heard.get(&session).copied().filter(|first| *first <= now);
        let first = first.unwrap_or(now);
        let mut nowhere = self.nowhere.lock().unwrap_or_else(PoisonError::into_inner);
        nowhere.insert(session, first);
        drop(nowhere);
        let long = now
            .since(first)
            .is_some_and(|gone| u128::from(gone.as_millis()) >= NOWHERE_FOR.as_millis());
        long && locked(waits).is_over(session, now)
    }

    /// Hands what waited of one session to the keeper, a step at a time, until nothing of it is left. What comes of the
    /// session meanwhile waits behind it. Where the log does not take an input, none behind it goes there either ([`InOrder`]), and
    /// it is handed once more. One that is refused for what it holds would be so each time. It is set aside, as a hook of the spool is.
    ///
    /// # Errors
    ///
    /// Where a step took nothing. All that did not go waits on.
    fn goes_on(&self, waits: &Mutex<Waits>, of: &waits::Waiting, ends: EndsBy) -> io::Result<()> {
        let mut aside = 0;
        let ended = self.steps(waits, of, ends == EndsBy::Over, &mut aside);
        if let Ok(Some(lost)) = ended {
            self.diagnostics.say(waited_line(of, (lost, aside), ends));
        } else if aside > 0 {
            let session = of.session;
            self.diagnostics.say(format!(
                "hive daemon: {aside} inputs of session {session} were refused for what they hold, and lie in {UNREAD}/ of the spool"
            ));
        }
        ended.map(|_| ())
    }

    /// Hands the inputs of the session, a step after another, and counts those that it sets aside. It gives how many had no room
    /// once none is left, and none where the daemon stops before that.
    ///
    /// # Errors
    ///
    /// Where the first input of a step is not taken now, or the disk fails.
    fn steps(
        &self,
        waits: &Mutex<Waits>,
        of: &waits::Waiting,
        is_over: bool,
        aside: &mut u64,
    ) -> io::Result<Option<u64>> {
        loop {
            if self.stopping.stops() {
                return Ok(None);
            }
            let inputs = locked(waits).next(of.session, BATCH_MOST, STEP_MOST)?;
            let step = InOrder::new(is_over);
            let given = until_no_room(&inputs, |input| {
                // The sanitizer reads it with no lock held, as every hook (`through.rs`).
                let reading = self.doors.read(&input.body).since(Some(of.since));
                let mut hub = self.hub.lock().unwrap_or_else(PoisonError::into_inner);
                let of = (of.harness.as_str(), of.session);
                let served = hub.serve_waiting(of, input, Some(&reading), &step);
                let_go(hub);
                served
            });
            let taken = given.into_iter().map(|served| match served {
                Served::Waits(waiting) => {
                    let kept = waiting.kept_now();
                    taken(&with_the_log_followed(&self.hub, kept, Hub::answer_kept))
                }
                Served::Whole(answer) => taken(&answer),
                _ => Err(io::Error::other("the hub answered with no job")),
            });
            let mut taken: Vec<_> = taken.collect();
            once_synced(&self.hub, &mut taken);
            let (mut went, mut stays) = (Vec::new(), None);
            for (input, taken) in inputs.iter().zip(taken) {
                let settled = match taken {
                    Err(refused) if refused.kind() == io::ErrorKind::InvalidData => {
                        self.sets_aside(&of.harness, input, refused).map(|()| 1)
                    }
                    taken => taken.map(|()| 0),
                };
                match settled {
                    Ok(more) => *aside += more,
                    Err(error) => {
                        stays = Some(error);
                        break;
                    }
                }
                went.push(input.stamp);
            }
            let ended = locked(waits).went(of.session, &went)?;
            if ended.is_some() {
                return Ok(ended);
            }
            if let Some(error) = stays.filter(|_| went.is_empty()) {
                return Err(error);
            }
        }
    }

    /// Sets an input aside that waited and that the hub `refused` for what it holds.
    ///
    /// # Errors
    ///
    /// Where nothing can search it now, or it is not written. It waits on then, and so does what stands behind it.
    fn sets_aside(
        &self,
        harness: &str,
        input: &waits::Input,
        refused: io::Error,
    ) -> io::Result<()> {
        let asides = Asides {
            masks: &|bytes| self.doors.searched(bytes),
            now: Some(self.clock.now()),
        };
        let hook = (&input.stamp, &input.note, &input.body[..]);
        let aside = spool::set_aside(&self.home, harness, hook, &asides)?;
        aside.map(|_| ()).ok_or(refused)
    }

    /// Reads once the session of each hook of Claude Code in the spool that the drain does not know
    /// yet, as those that a pass left for a keeper that is busy, and forgets the files that went
    /// (the module doc, The serving): an end then reads no file that the drain knows to be of
    /// another session. A file that does not read now is read at a later pass, or by an end, and what
    /// the drain knows of the files of a folder that does not open now it keeps. The
    /// reads end once the daemon stops.
    fn learn(&self) {
        let Ok((hooks, closed)) = spool::waiting_beside(&self.home) else {
            return;
        };
        let lies_closed = |file: &Path| closed.iter().any(|folder| file.starts_with(folder));
        let listed: HashSet<&Path> = hooks.iter().map(|hook| hook.file.as_path()).collect();
        let unknown: Vec<&Spooled> = {
            let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
            sessions.retain(|file, _| listed.contains(file.as_path()) || lies_closed(file));
            hooks
                .iter()
                .filter(|hook| hook.harness == HARNESS && !sessions.contains_key(&hook.file))
                .collect()
        };
        for hook in unknown {
            if self.stopping.stops() {
                return;
            }
            if let Ok(body) = spool::read(hook) {
                self.learned(hook, &body);
            }
        }
    }

    /// Keeps the session of the hook of the file of `hook`, which holds `body`, and gives it. The
    /// file read, so the passes that missed it are forgotten here, at the read, and a mark with
    /// them (the module doc, The serving): every read of a file of the spool comes through here, so
    /// an end of its session hands it ahead of itself from then on, or waits for the one that does,
    /// marked again or not.
    fn learned(&self, hook: &Spooled, body: &[u8]) -> Option<String> {
        let session = member(body, "session_id");
        if hook.harness == HARNESS {
            self.sessions
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(hook.file.clone(), session.clone());
        }
        self.missed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&hook.file);
        session
    }

    /// The session of the hook of the file of `hook`, where the drain read it before.
    fn session_of(&self, hook: &Spooled) -> Option<Option<String>> {
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&hook.file)
            .cloned()
    }

    /// Hands one hook of the spool to the hub, as the shim posts it, and gives what the hub gave
    /// without waiting for its job (the module doc, The serving). A file in flight is not handed
    /// again: what becomes of its hook comes instead. Nor is a file that left the spool: another
    /// put it in flight after this one read it, and kept it, settled it and let it go, so it
    /// counts as handed by another, and settled. The file of a hook whose job the hub queued is in
    /// flight from then on, and `flying` holds it there until it is dropped. The looks at the files
    /// in flight and at the spool, and the hand, are made under the lock of those files, taken
    /// after that of the hub ([`Drain`]), so that a hook is handed once however many hand it at
    /// one moment, and the job of a file in flight is in the queue of the keeper ahead of whatever
    /// is handed after the look. A daemon that stops, and an answer that refuses the hook for
    /// anything but what it holds or a busy keeper, are an error.
    fn hand(&self, hook: &Spooled, body: &[u8], flying: &mut Flying) -> io::Result<Hand> {
        if self.stopping.stops() || !(self.stands)() {
            return Err(io::Error::other("the daemon stops"));
        }
        let host = format!("127.0.0.1:{}", self.port);
        let bearer = format!("Bearer {}", self.token.as_str());
        let stamp = hook.stamp.text();
        let path = format!("/hooks/{}", hook.harness);
        let laid = self.reads_ahead(hook, body);
        let came = self.doors.looks(body);
        #[cfg(test)]
        seam::hands(&self.home);
        // The sanitizer reads the hook with no lock held (`through.rs`).
        let reading = self.doors.read(body).since(came);
        // The lock of the hub first, and then that of the flight (the order of `Drain`). The hub
        // admits the token of the daemon and hands the hook to its writer, which needs no
        // projections and so not the turn at them (`hub/turn.rs`).
        let mut hub = self.hub.lock().unwrap_or_else(PoisonError::into_inner);
        // A hand that waited for the lock of the hub while the daemon began to stop hands nothing:
        // the stop did not wait for it past its grace, and the store may have closed since, so
        // its hook stays in the spool for the next start (the module doc, The stop).
        if self.stopping.stops() {
            #[cfg(test)]
            seam::refuses(&self.home);
            return Err(io::Error::other("the daemon stops"));
        }
        let mut flight = self.flight.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(outcome) = flight.get(&hook.file) {
            return Ok(Hand::Flying(outcome.clone()));
        }
        // A hook whose job was queued leaves the spool only in flight, once it is settled, so one
        // that is neither in flight nor in the spool was settled by another since this one read it
        // (the module doc, The serving).
        if !spool::there(hook) {
            return Ok(Hand::Flying(watch::channel(Some(true)).1));
        }
        let served = hub.serve_spooled(
            &Request {
                method: "POST",
                path: &path,
                query: "",
                headers: &[("Host", &host), ("Authorization", &bearer), (STAMP, &stamp)],
                body,
            },
            &hook.note,
            Some(&reading),
            laid.as_ref(),
        );
        let_go(hub);
        match served {
            Served::Waits(waiting) => {
                flying.add(&mut flight, &hook.file);
                Ok(Hand::Given(Box::new(Served::Waits(waiting))))
            }
            Served::Whole(answer) | Served::Stop(answer) => match taken(&answer) {
                Err(_) if answer.status == 503 => Ok(Hand::Busy(answer)),
                Err(error) if error.kind() != io::ErrorKind::InvalidData => Err(error),
                _ => Ok(Hand::Given(Box::new(Served::Whole(answer)))),
            },
            // A hook is answered whole or through its job, and never with a file, a stream, a
            // list, work beside the lock or telemetry.
            Served::Asset(_)
            | Served::Stream(_)
            | Served::List(_)
            | Served::Aside(..)
            | Served::Working(_)
            | Served::Behind(..)
            | Served::Reading(..)
            | Served::Telemetry(_) => Err(io::Error::other(
                "the hub answered a hook with neither a job nor an answer",
            )),
        }
    }

    /// What the files say for a hook of the spool by which a worker started not long ago, whose price is held
    /// (`hub/spawned.rs`): read on this thread and with nothing held, as [`read_ahead`] does for a hook that
    /// was posted.
    fn reads_ahead(&self, hook: &Spooled, body: &[u8]) -> Option<Arc<Laid>> {
        if hook.note.closed.is_some() {
            return None;
        }
        let call = Call::of(body)?;
        let framed = stated_in(&hook.note);
        let of = call.clone();
        let reads = |hub: &Hub<SqliteStore>| hub.reads_for(&hook.harness, &of, Some(&framed));
        let ahead = with_the_turn(&self.hub, reads, |hub| {
            let since = Since {
                at: hub.now(),
                most: Duration::ZERO,
            };
            let holds = holds_from(hook.stamp.at, since.at);
            holds.then(|| hub.reads_ahead(&hook.harness, call, (since, None), Some(&framed)))?
        })?;
        let read = |reading: laid::Reading| reading.read(&SoFar::default());
        let laid = ahead.reading.map_or(Laid::Late, read);
        Some(Arc::new(laid))
    }

    /// Gives one hook of the spool to the hub in a pass: keeps its session ([`Drain::learned`]) and
    /// hands it to the hub ([`Drain::hand`]), without waiting for its job: the pass hands the
    /// hooks of a batch so, and then waits for each ([`Drain::kept`]), so that the keeper commits
    /// them together (the module doc, The start). The file stays in flight in what this gives
    /// beside it, until the pass settled it ([`spool::drain_batched`]). A hook whose file is in
    /// flight is left to the one that handed it ([`spool::flying`]), and a busy keeper ends the
    /// pass.
    fn give(&self, hook: &Spooled, body: &[u8]) -> (spool::Taking<Waiting>, Flying) {
        self.learned(hook, body);
        let mut flying = Flying::of(&self.flight);
        let handed = match self.hand(hook, body, &mut flying) {
            Ok(handed) => handed,
            Err(error) => return (spool::Taking::Now(Err(error)), flying),
        };
        let answer = match handed {
            Hand::Given(served) => match *served {
                Served::Waits(waiting) => return (spool::Taking::Later(waiting), flying),
                Served::Whole(answer) | Served::Stop(answer) => answer,
                Served::Asset(_)
                | Served::Stream(_)
                | Served::List(_)
                | Served::Aside(..)
                | Served::Working(_)
                | Served::Behind(..)
                | Served::Reading(..)
                | Served::Telemetry(_) => server::refuse(ErrorCode::Internal),
            },
            // A queue of the keeper with no room for the hook: the batch handed before makes room.
            Hand::Busy(answer) => {
                let taken = taken(&answer);
                flying.tell([settles(&taken)]);
                return (spool::Taking::Full(taken), flying);
            }
            Hand::Flying(_) => return (spool::Taking::Now(Err(spool::flying())), flying),
        };
        let taken = taken(&answer);
        flying.tell([settles(&taken)]);
        (spool::Taking::Now(taken), flying)
    }

    /// Waits on this thread for the job of a hook that [`Drain::give`] handed, `waiting`, outside
    /// the lock of the hub, as the job of a posted hook is waited for, so that the drain holds no
    /// request back while the store commits, and gives what became of it, which is told to those
    /// that wait for its file through `flying`.
    fn kept(&self, waiting: Waiting, flying: &mut Flying) -> io::Result<()> {
        let answer = with_the_log_followed(&self.hub, waiting.kept_now(), Hub::answer_kept);
        // What a session could not keep that waits for its folder is left where it is, as a hook that another hands: it holds up
        // no other session (`hub/waiting.rs`).
        let taken = if answer.status == 503 {
            Err(io::Error::new(
                io::ErrorKind::ResourceBusy,
                "it is not kept now",
            ))
        } else {
            taken(&answer)
        };
        flying.tell([settles(&taken)]);
        taken
    }

    /// Hands the hooks of the spool of the session of `end`, a hook that ends a turn or a session,
    /// whose stamps are not later than its own to the hub ahead of it (the module doc, The
    /// serving), with the settling of their files, which says what it took as a pass does, and the
    /// hooks of that session that another hands now, which the end waits for. A file that the
    /// drain knows to be of another session is not read, and no file is read once `within`, the
    /// deadline of the budget of `end`, has passed, which cuts the handing: the rest waits for a
    /// pass. A file that the passes marked is passed over, and so is such a segment, ahead of a command that
    /// starts a session or sets a budget, a confirmation of the standing rules and the turn of steer on too. A hook for which the queue of the keeper
    /// has no room waits for room, and a read that
    /// the system refuses now is tried again, until `within`. A spool that holds nothing of the
    /// session from before the hook is `None`, and so is one that does not read, but for what comes
    /// after every hook, which is told that it is cut. It runs on a thread of the runtime that may block.
    fn ahead(&self, end: &End, within: &mut Deadline) -> Option<Ahead> {
        if end.whose == Whose::Every && !self.knows_who_waits(end) {
            return Some(self.cut_ahead());
        }
        let mut hands = HandsAhead {
            drain: self,
            end,
            within,
            runtime: tokio::runtime::Handle::try_current().ok(),
            flying: Flying::of(&self.flight),
            waits: Vec::new(),
        };
        let handed = spool::hand_until(&self.home, &end.stamp, &mut hands);
        let HandsAhead { flying, waits, .. } = hands;
        if let Ok((handed, _)) = &handed {
            // What the handing got is missed no more in a row, whatever a pass counted.
            let mut missed = self.missed.lock().unwrap_or_else(PoisonError::into_inner);
            missed.retain(|path, _| !handed.got().holds(path));
        }
        match handed {
            Ok((handed, _)) if handed.is_empty() && waits.is_empty() => {
                handed_line(&self.cut, end.what(), None, false);
                None
            }
            Ok((handed, given)) => {
                let (home, diagnostics) = (self.home.clone(), self.diagnostics.clone());
                let (last, what) = (Arc::clone(&self.cut), end.what());
                let hub = Arc::clone(&self.hub);
                let (doors, clock) = (self.doors.clone(), Arc::clone(&self.clock));
                Some(Ahead {
                    cut: handed.cut(),
                    given,
                    waits,
                    flying,
                    settle: Box::new(move |mut taken| {
                        once_held(&hub, &handed.stamps(), &mut taken, &diagnostics);
                        let asides = Asides {
                            masks: &|bytes| doors.searched(bytes),
                            now: Some(clock.now()),
                        };
                        let settled = handed.settle(taken, &asides);
                        let line = drained_line(&home, settled.as_ref());
                        if let Some(line) = handed_line(&last, what, line, settled.is_err()) {
                            diagnostics.say(line);
                        }
                    }),
                })
            }
            Err(error) => {
                let line = drained_line(&self.home, Err(&error));
                if let Some(line) = handed_line(&self.cut, end.what(), line, true) {
                    self.diagnostics.say(line);
                }
                (end.whose == Whose::Every).then(|| self.cut_ahead())
            }
        }
    }

    /// A handing that handed nothing, and that is cut.
    fn cut_ahead(&self) -> Ahead {
        Ahead {
            given: Vec::new(),
            cut: true,
            waits: Vec::new(),
            flying: Flying::of(&self.flight),
            settle: Box::new(|_| {}),
        }
    }

    /// Whether the daemon knows of each session that waits for its folder (`waits.rs`), so that what comes after every hook is
    /// judged with all of them. A folder of theirs that does not list now may hold any session, and is said with its place. What did
    /// not read before is read again for it.
    fn knows_who_waits(&self, end: &End) -> bool {
        let hub = self.hub.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(waits) = hub.waits() else {
            return true;
        };
        drop(hub);
        let mut waits = locked(&waits);
        let read = waits.reads_again();
        let unlisted = (!waits.are_listed()).then(|| waits.does_not_read().join(", "));
        drop(waits);
        for line in read {
            self.diagnostics.say(format!("hive daemon: {line}"));
        }
        let Some(unlisted) = unlisted else {
            return true;
        };
        let line = Some(format!("hive daemon: {unlisted}"));
        if let Some(line) = handed_line(&self.cut, end.what(), line, true) {
            self.diagnostics.say(line);
        }
        false
    }
}

/// The handing of the hooks of the spool ahead of one end through its drain ([`Drain::ahead`]):
/// what it reads and hands of each hook, the files that it put in flight, and the hooks of the
/// session of the end that another hands now, whose outcomes the end waits for (the module doc,
/// The serving).
struct HandsAhead<'a> {
    drain: &'a Drain,
    end: &'a End,
    /// The deadline of the budget of the end.
    within: &'a mut Deadline,
    /// The runtime whose timers the waits poll, from this thread outside it.
    runtime: Option<tokio::runtime::Handle>,
    flying: Flying,
    waits: Vec<Outcome>,
}

impl HandsAhead<'_> {
    /// The harness and its folder in the spool, where `path` is that folder or lies in it.
    fn of_harness(&self, path: &Path) -> Option<(String, PathBuf)> {
        let spool = self.drain.home.join(SPOOL);
        let harness = path.strip_prefix(&spool).ok()?.components().next()?;
        let folder = spool.join(harness);
        Some((harness.as_os_str().to_str()?.to_owned(), folder))
    }

    /// Whether the budget of the end is left and the daemon serves, after a pause of `pause` where
    /// it is given ([`paused`]), or at once. A handing for which either fails ends, and the rest
    /// waits for a pass.
    fn left(&mut self, pause: Option<Duration>) -> bool {
        let Some(runtime) = self.runtime.as_ref() else {
            return false;
        };
        let within = &mut *self.within;
        self.drain
            .stopping
            .waited(runtime, async move {
                match pause {
                    Some(pause) => paused(within, pause).await,
                    None => std::future::poll_fn(|cx| Poll::Ready(!within.passed(cx))).await,
                }
            })
            .unwrap_or(false)
    }
}

/// The line `line` of a handing for `what`, where it is to be said: one that ended before its last hook, `cut`,
/// is said once until its line changes, or a handing for the same is not cut, as [`passes`] says it.
fn handed_line(
    last: &Mutex<HashMap<&'static str, String>>,
    what: &'static str,
    line: Option<String>,
    cut: bool,
) -> Option<String> {
    let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
    if !cut {
        last.remove(what);
        return line;
    }
    line.filter(|line| last.insert(what, line.clone()).as_ref() != Some(line))
}

impl spool::Handing<Served> for HandsAhead<'_> {
    fn look(&mut self, hook: &Spooled, refused: Option<&io::Error>) -> io::Result<bool> {
        let known = self.drain.session_of(hook);
        // The hooks of other harnesses, and those that the drain knows to be of other sessions,
        // need not come before an end and wait for the passes: they are not read. A read comes
        // after every hook.
        if let Whose::Session(session) = &self.end.whose
            && (hook.harness != HARNESS || known.as_ref().is_some_and(|known| known != session))
        {
            return Ok(false);
        }
        // Nor is a file whose session no read gave and that the passes did not read in each of
        // `MISSES` passes in a row: the end passes over it, and tries no read of it again. A file
        // whose session a read gave is handed as any file of its session, marked or not, as the
        // reading of the sessions reads it no more (the module doc, The serving).
        if known.is_none() && self.drain.marked(&hook.file) {
            return Ok(false);
        }
        // No file is read past the budget. A read that the system refused now may be of a hook
        // that comes before the end, and is tried again after a pause, within the budget.
        if !self.left(refused.map(|_| READ_AGAIN_AFTER)) {
            let what = self.end.what();
            return Err(io::Error::other(if refused.is_some() {
                format!(
                    "the system did not let the handing read a hook of the spool within the budget of {what}"
                )
            } else {
                format!(
                    "the budget of {what} ran out before the hooks of the spool ahead of it were read"
                )
            }));
        }
        // A hook that comes before the end and that another hands now is waited for, and not
        // read.
        if known.is_some()
            && let Some(outcome) = self
                .drain
                .flight
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&hook.file)
        {
            self.waits.push(outcome.clone());
            return Ok(false);
        }
        Ok(true)
    }

    fn segment(&mut self, segment: &Path, held: Held) -> io::Result<bool> {
        // The hooks of other harnesses need not come before an end ([`HandsAhead::look`]), so nothing in
        // their folders holds it up. Nor does its own folder once the system did not let the passes into it
        // in each of `MISSES` passes in a row: its hook could not be kept there either, and would be lost.
        // That goes for the folder as it is refused now, and not for a file in one that opened since.
        // What comes after every hook never passes over one.
        if matches!(self.end.whose, Whose::Session(_))
            && let Some((harness, folder)) = self.of_harness(segment)
            && (harness != HARNESS
                || (segment == folder
                    && matches!(held, Held::BySystem(_))
                    && self.drain.marked(&folder)))
        {
            return Ok(false);
        }
        // One that the passes marked is asked for once, as it may read by now, and is left to a pass where it
        // still does not. Every session writes to `open.log`, so that one is never left.
        let a_segment = segment
            .extension()
            .is_some_and(|ending| ending == spool::SEGMENT);
        if held != Held::Not && a_segment && self.drain.marked(segment) {
            return Ok(false);
        }
        // No segment is read past the budget. One whose lock writers hold is asked for again after
        // a pause, within the budget: a writer holds its lock for one write, and one that stopped
        // inside it holds the end no longer than its budget.
        if self.left((held != Held::Not).then_some(LOCK_AGAIN_AFTER)) {
            return Ok(true);
        }
        let what = self.end.what();
        Err(io::Error::other(match held {
            Held::ByWriters => {
                format!("writers held a segment of the spool past the budget of {what}")
            }
            Held::BySystem(kind) => format!(
                "the system did not let the handing read {} within the budget of {what} ({kind})",
                segment.display()
            ),
            Held::Not => format!(
                "the budget of {what} ran out before the segments of the spool ahead of it were read"
            ),
        }))
    }

    fn hand(&mut self, hook: &Spooled, body: &[u8]) -> io::Result<Option<Served>> {
        // The hooks of other sessions need not come before an end, and wait for the passes.
        let session = self.drain.learned(hook, body);
        if let Whose::Session(of) = &self.end.whose
            && session != *of
        {
            return Ok(None);
        }
        loop {
            match self.drain.hand(hook, body, &mut self.flying)? {
                Hand::Given(served) => return Ok(Some(*served)),
                Hand::Flying(outcome) => {
                    self.waits.push(outcome);
                    return Ok(None);
                }
                Hand::Busy(_) => {
                    if !self.left(Some(ROOM_AFTER)) {
                        return Err(io::Error::other(format!(
                            "the budget of {} ran out while the queue of the store was full",
                            self.end.what()
                        )));
                    }
                }
            }
        }
    }
}

/// How long the handing ahead of a hook that ends a turn or a session waits before it asks the
/// keeper again for room in its queue (the module doc, The serving).
const ROOM_AFTER: Duration = Duration::from_millis(5);

/// How long the handing ahead of a hook that ends a turn or a session waits before it asks again
/// for the lock of a segment of the spool that writers held through the asks of the drain (the
/// module doc, The serving).
const LOCK_AGAIN_AFTER: Duration = Duration::from_millis(5);

/// How long the handing ahead of a hook that ends a turn or a session waits before it reads again a
/// file of the spool whose read the system refused now (the module doc, The serving).
const READ_AGAIN_AFTER: Duration = Duration::from_millis(10);

/// Waits `pause`, or until `within` has passed: whether `within` is still to come.
async fn paused(within: &mut Deadline, pause: Duration) -> bool {
    tokio::select! {
        biased;
        () = &mut *within => false,
        () = Deadline::after(pause) => true,
    }
}

/// What the daemon says once all that waited of a session is in the log, but for those that were `lost` and those that were set
/// `aside`.
fn waited_line(of: &waits::Waiting, (lost, aside): (u64, u64), ends: EndsBy) -> String {
    let session = of.session;
    let mut but_for = Vec::new();
    if lost > 0 {
        but_for.push(format!("{lost} inputs that had no room"));
    }
    if aside > 0 {
        but_for.push(format!(
            "{aside} inputs that it refused for what they hold, which lie in {UNREAD}/ of the spool"
        ));
    }
    let lost = if but_for.is_empty() {
        String::new()
    } else {
        format!(", but for {}", but_for.join(" and "))
    };
    match ends {
        EndsBy::Answered => format!(
            "hive daemon: the folder of session {session} answers, and what waited for it is in the log{lost}"
        ),
        EndsBy::Filed => format!(
            "hive daemon: the log held a part of session {session} already, and what waited of it is there too{lost}"
        ),
        EndsBy::Over => format!(
            "hive daemon: the folder of session {session} is not known, or a checkout that holds it is not, and its wait is over, so what came of it is in the log without a project{lost}"
        ),
    }
}

/// How a session ends to wait for its folder.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum EndsBy {
    /// The folder answers.
    Answered,
    /// The log holds its run, and with it its project, whatever the folder does.
    Filed,
    /// The disk said for long enough that nothing is there ([`Drain::is_over`]).
    Over,
}

/// What came of `inputs`, which `hands` gives to the hub one behind the other, until one has its answer at once: as a rule, since
/// the queue of the keeper has no room for it. One behind it might find some, and would go to the log before it.
fn until_no_room(
    inputs: &[waits::Input],
    mut hands: impl FnMut(&waits::Input) -> Served,
) -> Vec<Served> {
    let mut given = Vec::new();
    for input in inputs {
        let served = hands(input);
        let is_whole = matches!(served, Served::Whole(_));
        given.push(served);
        if is_whole {
            break;
        }
    }
    given
}

fn locked(waits: &Mutex<Waits>) -> MutexGuard<'_, Waits> {
    waits.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the answer of the hub to a hook of the spool says of it: taken, refused for what it holds
/// (an error of the kind `InvalidData`), or not taken now, which a later pass tries again.
fn taken(answer: &Answer) -> io::Result<()> {
    match answer.status {
        200..=299 => Ok(()),
        // A hook refused for what it holds is refused again at every drain.
        400..=499 => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the hub refused it with {}", answer.status),
        )),
        status => Err(io::Error::other(format!("the hub answered {status}"))),
    }
}

/// The hooks of the spool from before a hook that ends a turn or a session, handed to the hub
/// ahead of it (the module doc, The serving): what the hub gave each, in the order of their
/// stamps, whether the handing ended before the last of them, the hooks of its session that
/// another hands, and the settling of their files, which is told what became of each once they are
/// kept, after the answer.
struct Ahead {
    /// What the hub gave each hook: its job, or a whole answer.
    given: Vec<Served>,
    /// Whether the handing ended before the last hook of the session from before the end, as where
    /// the budget of the end ran out: the rest waits for a pass.
    cut: bool,
    /// What becomes of each hook of the session from before the end that another hands now.
    waits: Vec<Outcome>,
    /// The files of the hooks whose jobs it queued, in flight until they are settled.
    flying: Flying,
    /// Settles the files of the hooks with what became of each, in the order of `given`.
    settle: Box<dyn FnOnce(Vec<io::Result<()>>) + Send>,
}

impl Ahead {
    /// Waits for the jobs of the hooks handed ahead, outside the lock of the hub, and answers each
    /// on the hub, so that the views catch up with it: what became of each, which those that wait
    /// for their files learn at once, with the settling of their files. A call on the hub that
    /// panicked says nothing of the hooks, and leaves their files to a pass.
    async fn kept<S>(self, hub: &Arc<Mutex<Hub<S>>>) -> Settling
    where
        S: Store + Send + 'static,
        S::Reader: Reader + Send + Sync,
    {
        let Self {
            given,
            waits,
            flying,
            settle,
            ..
        } = self;
        let handed = given.len();
        // The files in flight are those of the jobs, in the order of `given`.
        let jobs: Vec<bool> = given
            .iter()
            .map(|given| matches!(given, Served::Waits(_)))
            .collect();
        let mut became = Vec::with_capacity(handed);
        for given in given {
            became.push(match given {
                Served::Waits(waiting) => Became::Kept(waiting.kept().await),
                Served::Whole(answer) | Served::Stop(answer) => Became::Answered(answer),
                Served::Asset(_)
                | Served::Stream(_)
                | Served::List(_)
                | Served::Aside(..)
                | Served::Working(_)
                | Served::Behind(..)
                | Served::Reading(..)
                | Served::Telemetry(_) => Became::Answered(server::refuse(ErrorCode::Internal)),
            });
        }
        let taken = on_the_hub_with(hub, became, |hub, became: Vec<Became>| {
            became
                .into_iter()
                .map(|became| {
                    taken(&match became {
                        Became::Kept(kept) => hub.answer_kept(kept),
                        Became::Answered(answer) => answer,
                    })
                })
                .collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();
        flying.tell(
            taken
                .iter()
                .zip(&jobs)
                .filter(|(_, job)| **job)
                .map(|(taken, _)| settles(taken)),
        );
        Settling {
            handed,
            taken,
            waits,
            flying,
            settle,
        }
    }
}

/// What became of a hook handed ahead: its job, kept or not, or the whole answer of the hub.
enum Became {
    /// The job, as the keeper ended it.
    Kept(JobKept),
    /// The answer that the hub gave the hook in place of a job.
    Answered(Answer),
}

impl Keeps for Vec<Became> {
    fn each(&mut self, each: &mut dyn FnMut(&mut JobKept)) {
        for became in self {
            if let Became::Kept(kept) = became {
                each(kept);
            }
        }
    }
}

/// The hooks handed ahead of a hook, once their jobs ended and the hub answered each: what became
/// of each, the hooks of its session that another hands, and the settling of their files.
struct Settling {
    handed: usize,
    taken: Vec<io::Result<()>>,
    waits: Vec<Outcome>,
    flying: Flying,
    settle: Box<dyn FnOnce(Vec<io::Result<()>>) + Send>,
}

impl Settling {
    /// Whether a hook handed ahead stays for a later pass: not taken, and not refused for what it
    /// holds, which moves it aside. The hook that it came ahead of is then answered `503` (the
    /// module doc, The serving).
    fn left(&self) -> bool {
        self.taken.len() < self.handed || !self.taken.iter().all(settles)
    }

    /// Whether each hook of the session from before the hook that another hands is settled, waited
    /// for until `within`, the deadline of the budget of the hook, has passed (the module doc, The
    /// serving). One that stays for a pass, one whose outcome closed without a word, and one whose
    /// outcome did not come within the budget leave the hook to a pass after it.
    async fn others(&mut self, within: Option<Deadline>) -> bool {
        let settled = all_settled(std::mem::take(&mut self.waits));
        match within {
            Some(mut within) => tokio::select! {
                biased;
                settled = settled => settled,
                () = &mut within => false,
            },
            None => settled.await,
        }
    }

    /// Settles the files of the spool by what became of each hook, on a thread that may block. The
    /// files leave the files in flight once they are settled.
    async fn settled(self) {
        let Self {
            taken,
            flying,
            settle,
            ..
        } = self;
        let _ = tokio::task::spawn_blocking(move || {
            settle(taken);
            drop(flying);
        })
        .await;
    }
}

/// Whether each hook of `waits`, which another hands, is settled, waited for one after the other: at
/// the first that stays for a pass, or whose outcome closed without a word, it is not.
async fn all_settled(waits: Vec<Outcome>) -> bool {
    for mut outcome in waits {
        if !matches!(
            outcome.wait_for(Option::is_some).await.as_deref(),
            Ok(Some(true))
        ) {
            return false;
        }
    }
    true
}

/// What the handler does with a hook that ends a turn or a session, or takes one up again, before
/// the hub takes it: the drain hands the hooks of the spool of its session from before it to the hub ahead of it, within
/// the deadline of its budget (the module doc, The serving). A handler of a test has none, or one
/// of its own.
type Before = Option<HandAhead>;

/// The handing of [`Before`].
type HandAhead = Arc<dyn Fn(&End, &mut Deadline) -> Option<Ahead> + Send + Sync>;

/// What the drain hands the hooks of the spool ahead of (the module doc, The serving): a hook of
/// Claude Code with a stamp at a point that ends a turn or a session, or at a start that takes up a
/// session again ([`ends`]), or a read of the API or another request that comes after every hook
/// ([`End::read`], `Hub::comes_after_the_spool`).
struct End {
    /// Its stamp: the hooks of the spool whose stamps are not later than it come before it.
    stamp: Stamp,
    /// Whose hooks of the spool come before it.
    whose: Whose,
    /// Its budget, counted from the time of its stamp ([`budget`]).
    budget: Duration,
}

/// Whose hooks of the spool come before what the drain hands them ahead of ([`End`]).
#[derive(Clone, PartialEq, Eq, Debug)]
enum Whose {
    /// The hooks of Claude Code of one session, by the harness's own id of it, where the input of
    /// a hook that ends a turn or a session, or takes one up again, names one.
    Session(Option<String>),
    /// Every hook of the spool, of every harness and every session: those that a read of the API
    /// and what else needs them all come after (`Hub::comes_after_the_spool`).
    Every,
}

/// The most that a read of the API, a command that starts a session or sets a budget, a confirmation of the standing rules or the
/// turn of steer on waits for the hooks of the spool that the drain hands ahead of it (the module doc, The serving): half the
/// wait of a command of the command line for a whole request (`cli/client`, `WAIT`), so that the read is
/// answered within that wait whatever the spool holds. Under a disk that other programs kept busy with
/// synced writes, the daemon answered a hook within half a second, its slowest commit among it (`cli/hook`, `WAITED_ANSWER_WAIT`).
const READ_BUDGET: Duration = Duration::from_secs(5);

impl End {
    /// A read of the API or another request that comes after every hook that the spool holds
    /// (`Hub::comes_after_the_spool`): its stamp is the latest that a stamp can be, and its budget is
    /// [`READ_BUDGET`].
    fn read() -> Self {
        Self {
            stamp: Stamp {
                at: Timestamp::MAX,
                seed: [u8::MAX; SEED_BYTES],
            },
            whose: Whose::Every,
            budget: READ_BUDGET,
        }
    }

    /// What it is, as the daemon says it where its budget ran out.
    fn what(&self) -> &'static str {
        match self.whose {
            Whose::Session(_) => "a hook that ends a turn or a session or takes one up again",
            Whose::Every => "a read of the API or a request that needs every hook",
        }
    }

    /// What is left of its budget at `now`, counted as its shim counts it: from the time of its
    /// stamp, the moment at which the system made the shim's process. A stamp whose time is not
    /// before `now` has all of it.
    fn left(&self, now: Timestamp) -> Duration {
        let spent = now.since(self.stamp.at).map_or(Duration::ZERO, |spent| {
            Duration::from_millis(spent.as_millis())
        });
        self.budget.saturating_sub(spent)
    }
}

/// The points of Claude Code that end a turn or a session, by the names that the harness writes in
/// `hook_event_name`: the points that the harness waits for.
const ENDS: [&str; 4] = ["Stop", "StopFailure", "Interrupt", "SessionEnd"];

/// The point of Claude Code that starts a session, by the name that the harness writes in
/// `hook_event_name`.
const START: &str = "SessionStart";

/// The sources of a start of a session of Claude Code, by the words that the harness writes in
/// `source`, that take up a session whose earlier hooks the spool may hold: a resume, which takes
/// up under its id the session of an earlier process or of an earlier `/resume`, and a compaction,
/// which starts the session of its process again. A start from `startup`, `clear` or `fork` names a
/// session that the harness has just made, of which the spool holds no hook, and so does a start of
/// a word that no release named.
const AGAIN: [&str; 2] = ["resume", "compact"];

/// The budget of the hook of `point`, one of [`ENDS`] or [`START`], which its shim (block B12)
/// counts from the moment at which the system made its process: the hooks of `SessionEnd` share 1.5
/// seconds (the page "Hooks reference" of Claude Code, "Timeouts"), and setup gives the hook of each
/// other such point 5 seconds. The harness does not wait for the hook of a start, which setup writes
/// `async`, and its shim keeps it in the spool once its short wait passed, but the harness ends its
/// process at that timeout. Any other point is `None`.
fn budget(point: &str) -> Option<Duration> {
    match point {
        "SessionEnd" => Some(Duration::from_millis(1500)),
        point if ENDS.contains(&point) || point == START => Some(Duration::from_secs(5)),
        _ => None,
    }
}

/// A hook of Claude Code with a stamp before which the handler takes the hooks of the spool of its
/// session from before it (the module doc, The serving): at a point that ends a turn or a session,
/// `Stop`, `StopFailure`, `Interrupt` or `SessionEnd`, the points that the harness waits for
/// ([`ENDS`]), or at a start that takes up a session again, a `SessionStart` from a source of
/// [`AGAIN`]. Any other request is `None`, and so is a hook without a stamp, which no stamp of the
/// spool can be held against. The stamp is read first, and of the body only the point, at a start
/// its source, and at such a point or start the session, none of the rest built.
fn ends(own: Option<&Own<'_>>, headers: &[(&str, &str)], body: &[u8]) -> Option<End> {
    if !matches!(own, Some(Own::Hook { harness }) if *harness == HARNESS) {
        return None;
    }
    let stamp = Stamp::read(headers).ok().flatten()?;
    // Most hooks end nothing and take up no session again, and are not read as one.
    let holds = |word: &[u8]| body.windows(word.len()).any(|part| part == word);
    let again = holds(START.as_bytes()) && AGAIN.iter().any(|source| holds(source.as_bytes()));
    if !(holds(b"Stop") || holds(b"Interrupt") || holds(b"SessionEnd") || again) {
        return None;
    }
    let point = member(body, "hook_event_name")?;
    if point == START
        && !member(body, "source").is_some_and(|source| AGAIN.contains(&source.as_str()))
    {
        return None;
    }
    let budget = budget(&point)?;
    Some(End {
        stamp,
        whose: Whose::Session(member(body, "session_id")),
        budget,
    })
}

/// Whether the request of `method` to a path that is `own`, or no path of the daemon's own, is a
/// read of the API, which comes after every hook that the spool holds (the module doc, The
/// serving): a `GET` of a route. A hook, a status line, telemetry, the stop, the key of the hooks
/// and a page of the web UI are no such read.
fn reads(own: Option<&Own<'_>>, method: &str) -> bool {
    own.is_none() && method == "GET"
}

/// The text of the member `name` of the object `body`, read without the rest of the body: its
/// other members are kept raw, and none of them is built. A body that is no object, and a member
/// that is not there or holds no text, is `None`.
fn member(body: &[u8], name: &str) -> Option<String> {
    #[cfg(test)]
    tests::MEMBERS.with(|members| members.set(members.get() + 1));
    let members: BTreeMap<String, &RawValue> = serde_json::from_slice(body).ok()?;
    serde_json::from_str(members.get(name)?.get()).ok()
}

/// Drains the spool of `home` through `pass`, one pass of the drain ([`Drain::pass`]), at once, and
/// again at each of `ticks`, until `stopping` is set or the ticks end: a pass takes what the spool
/// holds, and finds nothing in an empty spool. A take that fails for anything but what the hook
/// holds, as the `503` of a keeper that is busy, ends that pass alone, and a later pass takes its
/// file. A pass that took or moved files says so through `say`; one that ended with files in place
/// says why, once, until a pass ends otherwise, so that a keeper that stays busy for a while is
/// said once (the module doc, The start). Hooks that were refused and stay in the spool are said once
/// for each reason, until a pass leaves none ([`stay_line`]). Every pass, one that a take ended as well, counts in
/// `misses` the passes in a row that did not read each file that the system did not let them read,
/// and a file missed in each of [`MISSES`] passes in a row is said once ([`missed`]). Before the first
/// pass it asks `put_back` to put back what a daemon of an earlier build set aside and this one reads
/// ([`Drain::put_back`]), and says how many hooks that were. Where some could not go back it asks
/// again before the next passes, [`MISSES`] times in all.
fn passes(
    home: &Path,
    ticks: &mpsc::Receiver<()>,
    stopping: &AtomicBool,
    misses: &Mutex<HashMap<PathBuf, u32>>,
    mut put_back: impl FnMut() -> io::Result<Back>,
    mut pass: impl FnMut() -> Result<Drained, Cut>,
    mut say: impl FnMut(String),
) {
    let (mut left, mut stay) = (None, None);
    let mut backs = Backs(MISSES);
    let mut keeps = HashMap::new();
    while !stopping.load(Ordering::SeqCst) {
        if let Some(line) = backs.ask(home, &mut put_back) {
            say(line);
        }
        let drained = pass();
        let line = drained_line(home, drained.as_ref().map_err(|cut| &cut.error));
        let again = drained.is_err() && line == left;
        if let Some(line) = line.clone().filter(|_| !again) {
            say(line);
        }
        // A pass that a take ended counts what it left before its end (the module doc, The start).
        let (did, cut) = match &drained {
            Ok(drained) => (drained, None),
            Err(cut) => (&cut.drained, Some(&*cut.got)),
        };
        let mut lines = missed(
            &mut misses.lock().unwrap_or_else(PoisonError::into_inner),
            &did.left,
            cut,
            unread_line,
        );
        // That a file or a folder was there says nothing of what could not be set aside.
        let none = Got::default();
        lines.extend(missed(&mut keeps, &did.kept, cut.map(|_| &none), kept_line));
        for line in lines {
            say(line);
        }
        let stays = match &drained {
            Ok(drained) => drained.stay,
            Err(cut) => cut.drained.stay,
        };
        if stays > 0 {
            let why = why_they_stay(home);
            if stay.as_ref() != Some(&why) {
                say(stay_line(home, stays, &why));
            }
            stay = Some(why);
        } else if cut.is_none() {
            stay = None;
        }
        left = line.filter(|_| drained.is_err());
        if ticks.recv().is_err() {
            return;
        }
    }
}

/// The most hooks that a pass hands to the keeper before it waits for their jobs, which the
/// keeper then commits together: within the most jobs that the writer of the store commits in one
/// group ([`GROUP_MOST`]), and far below it, so that a hook posted while the daemon drains a
/// large spool waits behind no more than this many jobs. Under WSL, in a build for tests, a pass
/// took about 15 ms a hook one at a time, about 5 ms a hook in batches of 32 or of 256, and a hook
/// posted meanwhile waited up to 0.15 s behind batches of 32 and up to 1.6 s behind batches of
/// 256: the commit is shared at 32 nearly as well as at 256. Where the queue of the keeper has no
/// room for the next hook of a batch, the pass waits for the hooks that it handed, and hands that
/// hook again.
const BATCH_MOST: usize = 32;

/// Has the drain pass at once where a folder answers for which a session waited.
fn ticks_on_answer(picture: &Picture, tick: &mpsc::SyncSender<()>) {
    let tick = tick.clone();
    picture.on_answer(move || {
        let _ = tick.try_send(());
    });
}

/// Has the standing rules answer what falls due, by the folders as they are read right before.
pub(super) async fn rules_answer<S>(hub: &Arc<Mutex<Hub<S>>>)
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let looked = look_before_the_rules(hub).await;
    if let Some(Some(waiting)) = on_the_hub(hub, move |hub| hub.fall_due_by(looked)).await {
        once_kept(hub, waiting, Hub::fell_due).await;
    }
}

/// Has the folders read that say whether a standing rule may answer what falls due now, before the job that asks it, and gives
/// since when. What the first ones say decides which others count, so it asks a few times. The hub is free meanwhile.
async fn look_before_the_rules<S>(hub: &Arc<Mutex<Hub<S>>>) -> Looked
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let mut looked = Looked(None);
    for _ in 0..LOOKS_BEFORE_THE_RULES {
        let ahead = on_the_hub(hub, move |hub| hub.looks_ahead(looked)).await;
        let Some(Some((picture, folders))) = ahead else {
            break;
        };
        looked.0.get_or_insert_with(|| picture.now());
        let reads = move || picture.brings(&folders, picture::WITHIN);
        if tokio::task::spawn_blocking(reads).await.is_err() {
            break;
        }
    }
    looked
}

/// How often [`look_before_the_rules`] asks: for the folder of the session, for that of the list, and once more.
const LOOKS_BEFORE_THE_RULES: usize = 3;

/// How long each pass has to hear that nothing is at the folder of a session before it waits no more: two questions for it.
const NOWHERE_FOR: Duration = Duration::from_secs(2 * picture::AGAIN.as_secs());

/// The most bytes that a step of the inputs that waited for a folder hands to the keeper, but for one input alone.
const STEP_MOST: u64 = 4 * 1024 * 1024;
const _: () = assert!(
    BATCH_MOST <= GROUP_MOST,
    "a batch fits one group of the writer"
);

/// The passes in a row in which the system did not let the drain read a file of the spool, after
/// which the daemon says it once, and the handing ahead of an end passes over the file until a pass
/// reads it (the module doc, The start and The serving).
const MISSES: u32 = 3;

/// Counts one more pass in a row for each file that the pass left unread, `left`, and gives the
/// line that says a file once it did not read in [`MISSES`] passes in a row (the module doc, The
/// start). A pass that went through the spool forgets the files that it did not leave: it read them, or
/// they went. One that a take ended, `cut`, did not reach every file. It forgets what the system let it have
/// ([`Cut::got`]), such as a folder that opened, and nothing else.
/// A file that is read is forgotten at its read all the same ([`Drain::learned`]). The count goes
/// on past [`MISSES`], so that the file stays marked ([`Drain::marked`]) until it reads. The work
/// grows with the files counted and left, and not with their product: it is done under the lock
/// that the handing ahead of every end takes for each file that it looks at.
fn missed(
    misses: &mut HashMap<PathBuf, u32>,
    left: &[(PathBuf, io::ErrorKind)],
    cut: Option<&Got>,
    says: fn(&Path, io::ErrorKind) -> String,
) -> Vec<String> {
    if !misses.is_empty() {
        let unread: HashSet<&Path> = left.iter().map(|(file, _)| file.as_path()).collect();
        misses.retain(|file, _| {
            unread.contains(file.as_path()) || cut.is_some_and(|got| !got.holds(file))
        });
    }
    let mut lines = Vec::new();
    for (file, kind) in left {
        let passes = misses.entry(file.clone()).or_default();
        *passes = passes.saturating_add(1);
        if *passes == MISSES {
            lines.push(says(file, *kind));
        }
    }
    lines
}

/// Lets go of the lock of the hub under which a hand of the drain served its hook, while the hand
/// still holds that of the flight ([`Drain::hand`]), and tells a test on its thread that it did
/// ([`seam`]): from here on the hand takes the lock of the hub no more.
fn let_go(hub: std::sync::MutexGuard<'_, Hub<SqliteStore>>) {
    drop(hub);
    #[cfg(test)]
    seam::served();
}

/// The seam of the drain, for its tests: a test is told on the thread of a hand that the hand let
/// go of the lock of the hub after it served its hook, while it still holds that of the flight
/// ([`let_go`]), and learns of any thread that a hand of the drain of a home is about to take the
/// lock of the hub ([`hands`]), and that one had it only once the daemon stopped, and so handed
/// nothing ([`refuses`]).
#[cfg(test)]
mod seam {
    use std::cell::RefCell;
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};

    thread_local! {
        /// What this thread is told after each hand served its hook.
        static SERVED: RefCell<Option<Box<dyn FnMut()>>> = const { RefCell::new(None) };
    }

    /// The homes of the tests whose drain began a hand, which takes the lock of the hub next. Each
    /// test has a home of its own, so the tests that run at one moment do not meet here.
    static HANDS: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

    /// The homes of the tests whose drain had a hand that took the lock of the hub once the
    /// daemon stopped, and so handed nothing.
    static REFUSED: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

    /// Says that a hand of the drain of `home` takes the lock of the hub next.
    pub(super) fn hands(home: &Path) {
        mark(&HANDS, home);
    }

    /// Whether a hand of the drain of `home` began, and took the lock of the hub next.
    pub(super) fn handed(home: &Path) -> bool {
        marked(&HANDS, home)
    }

    /// Says that a hand of the drain of `home` had the lock of the hub once the daemon stopped,
    /// and hands nothing.
    pub(super) fn refuses(home: &Path) {
        mark(&REFUSED, home);
    }

    /// Whether a hand of the drain of `home` had the lock of the hub once the daemon stopped, and
    /// handed nothing.
    pub(super) fn refused(home: &Path) -> bool {
        marked(&REFUSED, home)
    }

    fn mark(homes: &Mutex<Option<HashSet<PathBuf>>>, home: &Path) {
        homes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(HashSet::new)
            .insert(home.to_path_buf());
    }

    fn marked(homes: &Mutex<Option<HashSet<PathBuf>>>, home: &Path) -> bool {
        homes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_some_and(|homes| homes.contains(home))
    }

    /// Tells `told` on this thread after each hand served its hook.
    pub(super) fn on_served(told: impl FnMut() + 'static) {
        SERVED.with(|served| *served.borrow_mut() = Some(Box::new(told)));
    }

    /// Tells this thread that a hand served its hook.
    pub(super) fn served() {
        SERVED.with(|served| {
            if let Some(told) = served.borrow_mut().as_mut() {
                told();
            }
        });
    }
}

/// The tick of the drain of the spool: every `every` ([`Bounds::spool`]), the thread of the drain
/// looks at the spool again (the module doc, The start). A tick that finds the last one not taken
/// yet is dropped, as the thread is still draining. It runs until the runtime of the serving ends,
/// or the thread of the drain ended.
async fn drain_on_the_tick(tick: mpsc::SyncSender<()>, every: Duration) {
    loop {
        Deadline::after(every).await;
        if let Err(mpsc::TrySendError::Disconnected(())) = tick.try_send(()) {
            return;
        }
    }
}

/// The tick of the ends: a minute after the last tick, or `AGAIN_MS` after one that folded a group
/// (`Hub::ticked`), the hub takes a tick ([`tick_of_the_ends`]), on the timer of the daemon. It
/// runs until the runtime of the serving ends, or the home is another. Before the first, the memory
/// that the start let go is given back to the system (`memory.rs`).
pub(super) async fn close_on_the_tick(hub: Arc<Mutex<Hub<SqliteStore>>>, stands: Stands) {
    // What the start let go, at once: a page that is free and in the swap costs a read to give back.
    let gives = on_the_hub_alone(&hub, |hub| Arc::clone(&hub.gives_back)).await;
    given_back(gives).await;
    let mut wait = CLOSE_EVERY;
    loop {
        Deadline::after(wait).await;
        match tick_in_the_home(&hub, &stands).await {
            Some(next) => wait = next,
            None => return,
        }
    }
}

/// One tick of the ends ([`tick_of_the_ends`]) and the wait after it, or `None` with no tick where
/// the home is not the daemon's any more, as `stands` says (`listen/standing.rs`): the tick writes
/// the watch of the harnesses, the count of the asks that no rule answered and the record of the
/// takes by the path of the home.
async fn tick_in_the_home(hub: &Arc<Mutex<Hub<SqliteStore>>>, stands: &Stands) -> Option<Duration> {
    if !stands() {
        return None;
    }
    Some(tick_of_the_ends(hub).await)
}

/// One tick of the ends: the hub rebuilds its projections apart where they do not follow the log or
/// price by another table than the registry gave last (`Hub::refold`), closes the runs that are
/// due, ends the sessions whose harness is gone, where the tick counts (`Hub::tick`), looks whether the
/// sanitizer is closed, so that the person is told since when (`Doors::asks`), ends the sessions
/// whose transcripts stay quiet, settles the standing rules with the store (`Hub::settle_rules`), and
/// then writes what falls due in the inbox where its setting is on (`Hub::fall_due`), folds the
/// groups that ended past the hold, and the job of each is waited for outside its lock, and then, where
/// the tick counts, writes the count of the asks that no rule answered, forgets the takes that are due
/// (the module doc, The serving), and drops the old commands from the file of those that act
/// (`once.rs`). It gives the wait of the timer before the next tick
/// (`Hub::ticked`).
pub(super) async fn tick_of_the_ends(hub: &Arc<Mutex<Hub<SqliteStore>>>) -> Duration {
    // The watch of the harnesses and the forget of the takes count the ticks, and run on a
    // tick of a minute at the soonest, while the ticks that fold come back to back
    // (`hub/fold.rs`, The tick).
    let counts = on_the_hub(hub, Hub::tick).await.unwrap_or(true);
    // A fold that failed, or a rebuild by a new price table that failed, is asked for again,
    // apart (the module doc, The serving).
    if let Some(Some(rebuild)) = on_the_hub(hub, |hub| hub.refold()).await {
        rebuilt_apart(hub, rebuild).await;
    }
    if let Some(Some(waiting)) = on_the_hub(hub, Hub::close_runs).await {
        once_kept(hub, waiting, Hub::closed).await;
    }
    if counts && let Some(Some(waiting)) = on_the_hub(hub, Hub::lose_gone).await {
        once_kept(hub, waiting, Hub::lost).await;
    }
    // Where no hook comes and nobody asks, nobody else finds that the vault went away.
    if let Some(doors) = on_the_hub(hub, |hub| hub.doors()).await {
        let _ = tokio::task::spawn_blocking(move || doors.asks()).await;
    }
    if let Some(Some(waiting)) = on_the_hub(hub, Hub::lose_quiet).await {
        once_kept(hub, waiting, Hub::lost_quiet).await;
    }
    lose_let_go_apart(hub).await;
    settle_rules(hub).await;
    rules_answer(hub).await;
    // The groups that ended past the hold fold a step at a time, each step one turn at the
    // projections with the hub free while it works, and the job of each step's rows is waited for
    // outside both, behind the jobs of the hooks handed before it, before the next step
    // (`hub/fold.rs`). Whether another step follows is read once the job is kept, as the job may
    // leave rows to it.
    while let Some(waiting) = a_step_of_the_fold(hub).await {
        if let Some(waiting) = waiting {
            let _ = waiting.kept().await;
        }
        if on_the_hub(hub, |hub| hub.folds_more()).await != Some(true) {
            break;
        }
    }
    if counts {
        write_late_apart(hub).await;
        forget_apart(hub).await;
        if let Some(Some(tidies)) = on_the_hub_alone(hub, |hub| hub.tidies_once()).await {
            let _ = tokio::task::spawn_blocking(tidies).await;
        }
    }
    // The memory of what folded since the last time goes back to the system (`memory.rs`).
    let gives = on_the_hub_alone(hub, Hub::lets_go).await;
    given_back(gives.flatten()).await;
    // A tick that folded a group comes again after `AGAIN_MS`, and one that folded none after a
    // minute, so that what stands unfolded past the hold is what the hooks ended in a tick and that
    // wait (`hub/fold.rs`, The tick).
    on_the_hub(hub, Hub::ticked).await.unwrap_or(CLOSE_EVERY)
}

/// The search of what was written while the sanitizer was closed (`unsearched.rs`): `every` after the last look,
/// or [`SEARCH_AGAIN`] after a step that has another behind it, one step ([`search_a_step`]). It runs until the
/// runtime of the serving ends, or the home is another.
async fn search_on_the_tick(hub: Arc<Mutex<Hub<SqliteStore>>>, stands: Stands, every: Duration) {
    let mut wait = every;
    loop {
        Deadline::after(wait).await;
        if !stands() {
            return;
        }
        wait = if search_a_step(&hub).await {
            SEARCH_AGAIN
        } else {
            every
        };
    }
}

/// One step of the search, off the lock of the hub, and its end where the step reached the end of the log. It
/// says whether another step follows.
pub(super) async fn search_a_step<S>(hub: &Arc<Mutex<Hub<S>>>) -> bool
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let Some(Some(searching)) = on_the_hub(hub, Hub::search).await else {
        return false;
    };
    let Ok(step) = tokio::task::spawn_blocking(move || searching.run()).await else {
        return false;
    };
    let goes_on = step.goes_on();
    let Some(Some(waiting)) = on_the_hub_alone(hub, move |hub| hub.searched(step)).await else {
        return goes_on;
    };
    let kept = waiting.kept().await;
    (on_the_hub_with(hub, kept, Hub::search_ended).await).unwrap_or(false)
}

/// Waits for the job of `waiting` outside the lock of the hub, and gives `takes` what became of it once
/// the projections caught up with what it wrote, with the hub free for that ([`on_the_hub_with`]).
async fn once_kept<S>(hub: &Arc<Mutex<Hub<S>>>, waiting: Waiting, takes: fn(&mut Hub<S>, JobKept))
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let kept = waiting.kept().await;
    let _ = on_the_hub_with(hub, kept, takes).await;
}

/// A step of the fold ([`step_apart`]) on a thread that may block, or `None` where it panicked.
async fn a_step_of_the_fold(hub: &Arc<Mutex<Hub<SqliteStore>>>) -> Option<Option<Waiting>> {
    let hub = Arc::clone(hub);
    tokio::task::spawn_blocking(move || step_apart(&hub))
        .await
        .ok()
}

/// Runs `gives`, what gives the memory that the daemon let go back to the system (`memory.rs`), on a
/// thread that may block and with no lock of the daemon held.
async fn given_back(gives: Option<GivesBack>) {
    if let Some(gives) = gives {
        let _ = tokio::task::spawn_blocking(move || gives()).await;
    }
}

/// The write of the count of the asks that no rule answered, on the tick of the ends and off the lock
/// of the hub, as it waits for the disk (`WriteLate`).
async fn write_late_apart<S>(hub: &Arc<Mutex<Hub<S>>>)
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    if let Some(Some(writing)) = on_the_hub_alone(hub, |hub| hub.write_late()).await {
        let _ = tokio::task::spawn_blocking(move || writing.run()).await;
    }
}

/// The last step of the tick of the ends: the hub forgets the takes that are due under its lock
/// (`Hub::forget_takes`), and the inputs of the ends of turns go off that lock, as their record
/// waits for the job of a hook that holds it and their files are removed with no lock held
/// (`ForgetEnds`).
async fn forget_apart<S>(hub: &Arc<Mutex<Hub<S>>>)
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    if let Some(forgetting) = on_the_hub_alone(hub, Hub::forget_takes).await {
        let _ = tokio::task::spawn_blocking(move || forgetting.run()).await;
    }
}

/// The step of the tick of the ends for the launched sessions that nothing sees (`hub/let_go.rs`): the home and the log are
/// asked about them with no lock of the hub held, and the hub takes the answer, which ends one of them at most.
async fn lose_let_go_apart<S>(hub: &Arc<Mutex<Hub<S>>>)
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let Some(Some(asks)) = on_the_hub_alone(hub, Hub::asks_of_the_launched).await else {
        return;
    };
    let Ok(Some(said)) = tokio::task::spawn_blocking(move || asks.run()).await else {
        return;
    };
    if let Some(Some(waiting)) = on_the_hub(hub, move |hub| hub.lose_let_go(said)).await {
        once_kept(hub, waiting, Hub::lost_quiet).await;
    }
}

/// The passes of the writer of shadow mode: each time that the hub wakes it, it hands a pass to the
/// writer where one is asked for, waits for it outside the lock of the hub, and hands what became
/// of it back (the module doc, The serving). The wakes that come meanwhile make one pass more. It
/// runs until the runtime of the serving ends.
async fn decide_on_notice(hub: Arc<Mutex<Hub<SqliteStore>>>) {
    let Some(notice) = on_the_hub(&hub, |hub| hub.shadow_notice()).await else {
        return;
    };
    loop {
        notice.notified().await;
        let decides = |hub: &mut Hub<SqliteStore>| {
            if hub.shadow_due() {
                hub.decide_shadow()
            } else {
                None
            }
        };
        // Where a folder waits to be asked for, the disk is asked first, with the hub free.
        let handed = on_the_hub(&hub, move |hub| {
            let door = hub.leads_ahead();
            let waiting = if door.is_none() { decides(hub) } else { None };
            (door, waiting)
        });
        let asked = match handed.await {
            Some((Some(door), _)) => {
                let _ = tokio::task::spawn_blocking(move || door.leads()).await;
                on_the_hub(&hub, decides).await.flatten()
            }
            Some((None, waiting)) => waiting,
            None => None,
        };
        if let Some(waiting) = asked {
            once_kept(&hub, waiting, Hub::shadow_decided).await;
        }
    }
}

/// The looks at the processes of Hive that run on though their session counts as ended (`hub/runs_on.rs`): a minute
/// after the last look, [`LOOK_SOON`] after the hub asked for one, and [`LOOK_AGAIN`] after one that found any. They
/// run until the runtime of the serving ends, or the home is another.
async fn look_who_runs_on<S>(hub: Arc<Mutex<Hub<S>>>, stands: Stands)
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let Some(soon) = on_the_hub_alone(&hub, |hub| hub.looks_soon()).await else {
        return;
    };
    let mut found = Found::default();
    loop {
        let wait = if found.is_empty() {
            CLOSE_EVERY
        } else {
            LOOK_AGAIN
        };
        tokio::select! {
            () = Deadline::after(wait) => {}
            () = soon.notified() => Deadline::after(LOOK_SOON).await,
        }
        if !stands() {
            return;
        }
        found = look_once(&hub, found).await;
    }
}

/// One of those looks, after the one that `found` this: what it found in its turn. The system is asked with the hub
/// free.
async fn look_once<S>(hub: &Arc<Mutex<Hub<S>>>, found: Found) -> Found
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let Some(Some(launches)) = on_the_hub_alone(hub, |hub| hub.who_holds()).await else {
        return Found::default();
    };
    let held = tokio::task::spawn_blocking(move || launches.holds()).await;
    let Ok(Some(held)) = held.map(|held| held.filter(|held| !held.is_empty())) else {
        return Found::default();
    };
    let Some(Some(look)) = on_the_hub(hub, move |hub| hub.looks_at(&held)).await else {
        return Found::default();
    };
    let Ok((found, due)) = tokio::task::spawn_blocking(move || look.run(&found)).await else {
        return Found::default();
    };
    if !due.is_empty()
        && let Some(Some(waiting)) = on_the_hub(hub, |hub| hub.records_who_runs_on(due)).await
    {
        once_kept(hub, waiting, Hub::recorded).await;
    }
    found
}

/// The tick of the scheduler: it waits until the next timer is due, never more than
/// `LOOK_EVERY`, and looks on the clock; each batch of the look is waited for outside the lock of
/// the hub, in its order, and its answer goes back to the scheduler, and each ask of a job runs on
/// a task of its own (the module doc, The serving). It runs until the runtime of the serving ends.
async fn look_on_the_clock(hub: Arc<Mutex<Hub<SqliteStore>>>) {
    loop {
        let wait = on_the_hub(&hub, |hub| hub.schedule_wait())
            .await
            .unwrap_or(LOOK_EVERY);
        Deadline::after(wait).await;
        let Some(Looking {
            waits,
            outside,
            seams,
        }) = on_the_hub(&hub, Hub::look_on_the_clock).await
        else {
            continue;
        };
        for waiting in waits {
            once_kept(&hub, waiting, Hub::timers_written).await;
        }
        for firing in outside {
            tokio::spawn(asked(Arc::clone(&hub), firing, Arc::clone(&seams)));
        }
    }
}

/// Answers what the job of a firing asks through its seam, on a thread that may block, ends the
/// firing with the answer, and gives the scheduler what the writer answered of its batch. A seam
/// that panicked fails the firing, so that its timer does not stay in flight.
async fn asked(hub: Arc<Mutex<Hub<SqliteStore>>>, firing: Outside, seams: Arc<dyn Seams>) {
    let ask = firing.ask.clone();
    let answer = tokio::task::spawn_blocking(move || scheduler::answer(&ask, seams.as_ref()))
        .await
        .unwrap_or_else(|_| JobAnswer::Failed("the seam of the job panicked".to_owned()));
    if let Some(Some(waiting)) =
        on_the_hub(&hub, move |hub| hub.fired_outside(firing, answer)).await
    {
        once_kept(&hub, waiting, Hub::timers_written).await;
    }
}

/// The scans of the definition files: when the registry names its next scan, by the clock of the
/// daemon, the files are scanned on a thread that may block, and where anything changed the hub
/// takes what they define now, and the daemon says how many files changed (the module doc, The
/// serving). Before each scan the places of the runs are read that nobody asked yet, where the list in force
/// holds the rule of the router (`placing/learning.rs`), and the registry reads the folders that the person
/// confirmed with the standing rules of the inbox and that do not load. After a scan that changed no file the
/// daemon looks at the folders of the projects again (`inbox/confirmed.rs`); without a confirmation it does
/// neither. Where a checkout is gone with its folder, the hub is asked before a scan which sessions are filed
/// under no project (`defined/kept.rs`), at most once a minute. `rules` take their file again on the same
/// thread, with no lock of the hub held, as they write their table, and what they say of it is said
/// ([`scanned`]). It runs until the runtime of the serving ends;
/// a scan that panicked ends it, and the panic is said as every panic is, with what that means ([`no_more_scans`]).
/// A home that is not the daemon's any more, as `stands` says, ends it as well ([`scanned_at_home`]).
///
/// A session that waits for the next scan, since its checkout is back (`defined/below.rs`), has it run at once, and the
/// drain is woken behind it.
async fn scan_on_the_clock(
    mut watching: Watching,
    stands: Stands,
    drain: mpsc::SyncSender<()>,
    rules: Option<Arc<Rules>>,
    hub: Arc<Mutex<Hub<SqliteStore>>>,
    diagnostics: Diagnostics,
) {
    let mut first = true;
    let rounds = watching.rounds();
    loop {
        let mut is_wanted = false;
        // Also after a scan, since the list may hold the router from then on.
        let learns = |hub: &mut Hub<SqliteStore>| hub.learns_ahead();
        let learning = on_the_hub_where(&hub, Hub::asks_the_router, learns).await;
        if let Some(learning) = learning.flatten() {
            let _ = tokio::task::spawn_blocking(move || learning.learns()).await;
        }
        // The rules that the person confirmed answer nothing before their folders are read, so the
        // first scan waits for no time.
        if !first {
            let mut due = Deadline::after(watching.due_in());
            tokio::select! {
                () = &mut due => {}
                () = rounds.wanted() => is_wanted = true,
            }
        }
        let folders = on_the_hub(&hub, |hub| hub.folders_to_load())
            .await
            .flatten();
        if watching.asks_for_the_unfiled()
            && let Some(unfiled) = on_the_hub(&hub, |hub| hub.unfiled_sessions())
                .await
                .flatten()
        {
            watching.hears(&unfiled);
        }
        let (rules, stands) = (rules.clone(), Arc::clone(&stands));
        let job = move || {
            let scan =
                scanned_at_home(&mut watching, folders.as_deref(), rules.as_deref(), &stands)?;
            Some((watching, scan))
        };
        let scanned = tokio::task::spawn_blocking(job).await;
        if let Some(line) = scanned.as_ref().err().and_then(no_more_scans) {
            diagnostics.say(line);
        }
        let Ok(Some((back, scan))) = scanned else {
            return;
        };
        watching = back;
        let Scan {
            defined,
            looked,
            said,
        } = scan;
        if let Some(standing) = looked {
            let _ = on_the_hub(&hub, move |hub| hub.define_standing(standing)).await;
            settle_rules(&hub).await;
        }
        for line in said {
            diagnostics.say(line);
        }
        if let Some(defined) = defined {
            take_defined(&hub, defined).await;
        }
        if is_wanted {
            // The drain hands on what waited for this scan.
            let _ = drain.try_send(());
        }
        if std::mem::take(&mut first) {
            let _ = on_the_hub(&hub, Hub::folders_were_read).await;
            // An entry that went while no daemon ran was found as the hub was made.
            end_yeses(&hub).await;
        }
    }
}

/// What the daemon says where a scan ended by a panic, as none comes after it: `None` where the runtime ended it.
fn no_more_scans(ended: &tokio::task::JoinError) -> Option<String> {
    let line = "hive daemon: the scan of the definition files panicked, so no change of a file is read until the daemon starts again, and a session in a checkout that was gone and is back waits until then, but for a day at most, and has no project after that";
    ended.is_panic().then(|| line.to_owned())
}

/// What a scan gives the hub.
struct Scan {
    /// What the files define, where one changed.
    defined: Option<Defined>,
    /// What they declare of the standing rules, where that is something else though no file changed.
    looked: Option<Arc<Declares>>,
    /// What the daemon says of it.
    said: Vec<String>,
}

/// A scan of `watching`, once it read the confirmed `folders` that do not load, with another look at the folders of
/// the projects where the person confirmed the rules and no file changed. `stands` says before all of it and after
/// it that the home at the path is the daemon's. Else nothing is taken: what was read may be another home's, and the
/// rules would write their table there (`listen/standing.rs`).
fn scanned_at_home(
    watching: &mut Watching,
    folders: Option<&[PathBuf]>,
    rules: Option<&Rules>,
    stands: &Stands,
) -> Option<Scan> {
    if !stands() {
        return None;
    }
    watching.read_folders(folders.unwrap_or_default());
    let changed = watching.scan();
    let looks = folders.is_some() && changed.is_none();
    let looked = looks.then(|| watching.look()).flatten();
    if !stands() {
        return None;
    }
    let (defined, said) = scanned(changed, rules);
    Some(Scan {
        defined,
        looked,
        said,
    })
}

/// What a scan changed of the definition files, with the lines to say of it, once `rules` took
/// its file of rules. A scan that changed nothing has the rules publish the table of their list
/// again where it was not written, since the fault that kept it from the disk passes without a
/// change of a file.
fn scanned(
    changed: Option<(Defined, String)>,
    rules: Option<&Rules>,
) -> (Option<Defined>, Vec<String>) {
    let Some((defined, line)) = changed else {
        return (
            None,
            rules.and_then(Rules::publish_again).into_iter().collect(),
        );
    };
    let mut said = vec![line];
    if let Some(rules) = rules {
        said.extend(rules.take(defined.rules.clone()));
    }
    (Some(defined), said)
}

/// The line that says a file or a folder of the spool that [`MISSES`] passes in a row did not read.
fn unread_line(path: &Path, kind: io::ErrorKind) -> String {
    let shown = path.display();
    if path.file_name().is_some_and(|name| name == OPEN) {
        let folder = path.parent().and_then(Path::file_name);
        let ends = if folder.is_some_and(|name| name == HARNESS) {
            "a hook that ends a turn or a session is held up"
        } else {
            "no hook that ends a turn or a session waits for them"
        };
        return format!(
            "hive daemon: the system did not let the drain move the file {shown} of the spool in {MISSES} passes in a row ({kind}), so the hooks in it stay for a later pass. Until it moves, a command that starts a session, confirms the standing rules or turns steer on is refused as busy, a read of the API waits up to {} seconds and goes without those hooks, and {ends}",
            READ_BUDGET.as_secs()
        );
    }
    if !path.is_dir() {
        return format!(
            "hive daemon: the system did not let the drain read or move the file {shown} of the spool in {MISSES} passes in a row ({kind}), so it stays for a later pass, and no command and no hook that ends a turn or a session waits for it until it reads"
        );
    }
    let folder = format!(
        "hive daemon: the system did not let the drain into the folder {shown} of the spool in {MISSES} passes in a row ({kind})"
    );
    if path.file_name().is_some_and(|name| name == UNREAD) {
        return format!(
            "{folder}, so what the daemon refuses for what it holds stays in the spool until the folder opens"
        );
    }
    format!(
        "{folder}, so what it holds stays for a later pass. Until the folder opens, a command that starts a session, confirms the standing rules or turns steer on is refused as busy, a read of the API waits up to {} seconds and goes without its hooks, and a hook that ends a turn or a session no longer waits for them",
        READ_BUDGET.as_secs()
    )
}

/// The line that says a file which the daemon refused and could not set aside in [`MISSES`] passes in a row.
fn kept_line(file: &Path, kind: io::ErrorKind) -> String {
    format!(
        "hive daemon: the daemon refused the file {} of the spool for what it holds, and the system did not let it set the file aside in {MISSES} passes in a row ({kind}), so it stays in the spool and is read again at each pass",
        file.display()
    )
}

/// Why hooks that the daemon refused stay in the spool of `home`: a link in the place of a folder of the
/// spool, or that nothing can search them now.
fn why_they_stay(home: &Path) -> String {
    let links = spool::aside::links(home).unwrap_or_default();
    if links.is_empty() {
        return "they cannot be searched for secrets now".to_owned();
    }
    let links: Vec<String> = (links.iter())
        .map(|link| link.display().to_string())
        .collect();
    format!(
        "a link or a file stands in the place of a folder of the spool: {}",
        links.join(", ")
    )
}

/// The line that says that `stay` hooks and files which the daemon refused stay in the spool, and `why`.
fn stay_line(home: &Path, stay: u64, why: &str) -> String {
    format!(
        "hive daemon: {stay} hooks and files that do not read stay in the spool {} and are not set aside: {why}",
        home.join(SPOOL).display()
    )
}

/// How often the passes still ask for the hooks that an earlier build set aside to go back into the spool: until
/// all of them went, and so once where none lies there.
struct Backs(u32);

impl Backs {
    /// Asks `put_back` where that is still to be done, and gives what to say of it: how many hooks went back into
    /// the spool of `home`, and after the last time how many lie there still, or why nobody could look.
    fn ask(&mut self, home: &Path, put_back: impl FnOnce() -> io::Result<Back>) -> Option<String> {
        self.0 = self.0.checked_sub(1)?;
        let back = put_back();
        if matches!(back, Ok(Back { left: 0, .. })) {
            self.0 = 0;
        }
        let is_last = self.0 == 0;
        let whose = "that an earlier build had set aside, since it did not know their form";
        let mut said = Vec::new();
        match back {
            Err(error) if is_last => said.push(format!(
                "could not look in {UNREAD}/ for hooks {whose}, so the next start does: {error}"
            )),
            Err(_) => {}
            Ok(Back { hooks, left }) => {
                if hooks > 0 {
                    said.push(format!("put {hooks} hooks back {whose}"));
                }
                if left > 0 && is_last {
                    said.push(format!(
                        "left {left} hooks in {UNREAD}/ {whose}: the spool has no room for them or the system does not let them be moved, so the next start asks again"
                    ));
                }
            }
        }
        let said = (!said.is_empty()).then(|| said.join(", and "))?;
        let spool = home.join(SPOOL);
        Some(format!(
            "hive daemon: in the spool {}: {said}",
            spool.display()
        ))
    }
}

/// The line that says what a drain did, `None` where it did nothing.
fn drained_line(home: &Path, drained: Result<&Drained, &io::Error>) -> Option<String> {
    let spool = home.join(SPOOL);
    let drained = match drained {
        Ok(drained) => drained,
        Err(error) => {
            return Some(format!(
                "hive daemon: the spool {} was drained in part, so a later pass takes the rest: {error}",
                spool.display()
            ));
        }
    };
    let Drained {
        taken,
        unread,
        gone,
        ..
    } = drained;
    let mut did = Vec::new();
    if *unread > 0 {
        did.push(format!(
            "set {unread} hooks that do not read aside into {UNREAD}/ beside them"
        ));
    }
    if gone.torn > 0 {
        did.push(format!(
            "dropped {} torn hooks of {} bytes, which cannot be searched for secrets",
            gone.torn, gone.torn_bytes
        ));
    }
    if gone.files > 0 {
        did.push(format!(
            "removed {} files of {} bytes from {UNREAD}/, the oldest there",
            gone.files, gone.bytes
        ));
    }
    if *taken == 0 && did.is_empty() {
        return None;
    }
    did.insert(
        0,
        format!(
            "hive daemon: took {taken} hooks from the spool {}",
            spool.display()
        ),
    );
    let last = did.pop()?;
    Some(if did.is_empty() {
        last
    } else {
        format!("{}, and {last}", did.join(", "))
    })
}

/// Starts the parts of the daemon (`parts.rs`) in the order of their list, each told to ask
/// `stands` whether the home is still the daemon's, and given the writer of the store through
/// `hub`, the clock of the hub, the port on which the daemon serves and the log as `hub` lends it,
/// and the grace of the stop, with what the definition files say, for a part that reads them and once more where
/// a part may start sessions by them. A part that does not start stops those that started before it, in the
/// reverse order, and its error ends the start.
fn started_parts(
    home: &Path,
    stands: &Stands,
    (read, files): (Option<&OfFiles>, Option<&OfFiles>),
    diagnostics: &Diagnostics,
    port: u16,
    hub: &Arc<Mutex<Hub<SqliteStore>>>,
    grace: Duration,
) -> io::Result<Vec<Box<dyn Part>>> {
    let writer: Arc<dyn Write> = Arc::new(Through(Arc::clone(hub)));
    let (clock, guard) = {
        let hub = hub.lock().unwrap_or_else(PoisonError::into_inner);
        (hub.clock(), hub.guard())
    };
    let with = With {
        home,
        diagnostics,
        writer: &writer,
        clock: &clock,
        port,
        log: &**hub,
        grace,
    };
    let mut started: Vec<Box<dyn Part>> = Vec::new();
    for mut part in parts::parts() {
        part.home_stands(stands);
        if let Some(guard) = &guard {
            part.masks_by(guard);
        }
        if let Some(read) = read {
            part.reads_files(read);
        }
        if let Some(files) = files {
            part.may_launch_by(files, guard.as_ref());
        }
        if let Err(error) = part.start(&with) {
            for begun in started.iter_mut().rev() {
                begun.stop();
            }
            return Err(io::Error::new(
                error.kind(),
                format!(
                    "the part {} of the daemon did not start: {error}",
                    part.name()
                ),
            ));
        }
        started.push(part);
    }
    Ok(started)
}

/// Ends a daemon that started and does not serve, as the stop of a serving daemon ends: removes
/// `api.json`, ends the writer thread of the store and closes the store, and lets go of the lock of
/// the home last, so that a start that follows in the home opens the store at once.
pub fn stop(started: Started) -> io::Result<()> {
    let Started {
        hub,
        running,
        home,
        lock,
        ..
    } = started;
    let removed = remove_api_file(&home);
    let takes = hub.lock().unwrap_or_else(PoisonError::into_inner).takes();
    let stored = closed(running);
    close_takes(&takes);
    drop(hub);
    let released = lock.release();
    removed.and(stored).and(released)
}

/// The stop as the handler knows it (the module doc, The stop): what the handler tells once it
/// answered a stop asked through the API, and the door of the stop, which judges and answers a stop
/// with the token of `api.json` without the lock of the hub, and what it asks of a hook without that
/// lock. A handler without the door of the stop asks the hub for every stop, as the handlers of some
/// tests do.
#[derive(Default)]
struct Stop {
    /// Told once a stop asked through the API was answered.
    asked: Arc<Notify>,
    /// The door of the stop ([`Hub::door_of_the_stop`]).
    door: Option<StopDoor>,
    /// The door of the hooks of the key ([`Hub::door_of_the_hooks`]). A handler without it asks the
    /// hub for every hook, as the handlers of some tests do.
    hooks: Option<DoorOfHooks>,
    /// The places of the hooks of the key that wait for the hub.
    places: Places,
}

/// The most hooks of the key that wait for the hub at once, those whose client went among them: as
/// many as the daemon serves connections ([`CONNECTIONS_MOST`]).
pub const HOOKS_WAIT_MOST: usize = CONNECTIONS_MOST;

/// The most bytes that the inputs of the hooks that wait for the hub hold together: 64 MiB.
pub const HOOKS_WAIT_BYTES: usize = 64 << 20;

/// The places of the hooks of the key that came whole and wait for the hub, in the order in which
/// they came (the module doc, The serving).
#[derive(Clone)]
struct Places {
    /// The places that are free, of [`HOOKS_WAIT_MOST`].
    free: Arc<Semaphore>,
    /// The bytes that are free, of [`HOOKS_WAIT_BYTES`].
    bytes: Arc<Semaphore>,
    /// Told once the hook that came last gave its place back. It is held as a hook takes its place,
    /// so that the times are read in the order of the places.
    last: Arc<Mutex<Option<oneshot::Receiver<()>>>>,
    /// Held for reading by the task of each hook of the key, from its spawn until its job is with
    /// the writer, and taken for writing by the stop, which so waits for them.
    tasks: Arc<tokio::sync::RwLock<()>>,
}

impl Default for Places {
    fn default() -> Self {
        Self::of(HOOKS_WAIT_MOST, HOOKS_WAIT_BYTES)
    }
}

impl Places {
    /// The places of `most` hooks with inputs of `bytes` in all.
    fn of(most: usize, bytes: usize) -> Self {
        Self {
            free: Arc::new(Semaphore::new(most)),
            bytes: Arc::new(Semaphore::new(bytes)),
            last: Arc::default(),
            tasks: Arc::default(),
        }
    }

    /// A place for a hook that came whole now, by `now`, with an input of `bytes`, behind every hook
    /// that has one, or `None` where the places or their bytes are taken.
    fn take(&self, bytes: usize, now: impl FnOnce() -> Timestamp) -> Option<Place> {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        let free = Arc::clone(&self.free).try_acquire_owned().ok()?;
        let bytes = Arc::clone(&self.bytes)
            .try_acquire_many_owned(u32::try_from(bytes).ok()?)
            .ok()?;
        let (ends, ended) = oneshot::channel();
        Some(Place {
            came: now(),
            before: last.replace(ended),
            _held: (free, bytes, ends),
        })
    }

    /// Waits until the task of every hook of the key ended, within `grace`.
    async fn empty(&self, grace: &mut Deadline) {
        tokio::select! {
            biased;
            _ = self.tasks.write() => (),
            () = grace => (),
        }
    }
}

/// The place of a hook that waits for the hub, which it holds until its job is with the writer.
struct Place {
    /// When the hook came whole.
    came: Timestamp,
    /// Told once the hook before it gave its place back, where one came before it.
    before: Option<oneshot::Receiver<()>>,
    /// The place and its bytes, and what tells the hook behind it, which the drop gives back.
    _held: (
        OwnedSemaphorePermit,
        OwnedSemaphorePermit,
        oneshot::Sender<()>,
    ),
}

impl Place {
    /// Waits until every hook that came before this one gave its place back.
    async fn comes(&mut self) {
        if let Some(before) = self.before.take() {
            // The one before it sends nothing: its end is that it let go.
            let _ = before.await;
        }
    }
}

/// The serving: every request to the one handler, until `stopped` ends and what is under way is
/// answered, or the grace of `bounds` has passed since. It gives how the serving ended, and the
/// grace where a stop began, so that the stop waits for the drain within what is left of it alone
/// (`shut_down`).
async fn transport(
    listener: TcpListener,
    hub: Arc<Mutex<Hub<SqliteStore>>>,
    proof: ProofKey,
    stopped: impl Future<Output = ()> + Send + 'static,
    stop: Stop,
    (bounds, clock): (Bounds, Arc<dyn Clock>),
    before: Before,
) -> (io::Result<()>, Option<Deadline>) {
    let ruled = Ruling {
        clock,
        most: bounds.ruled,
        steer: bounds.steer,
        doors: hub.lock().unwrap_or_else(PoisonError::into_inner).doors(),
    };
    let proof = Arc::new(proof);
    let stop = Arc::new(stop);
    let app = axum::Router::new().fallback(move |request: axum::extract::Request| {
        let hub = Arc::clone(&hub);
        let proof = Arc::clone(&proof);
        let stop = Arc::clone(&stop);
        let (before, ruled) = (before.clone(), ruled.clone());
        async move { answer(&hub, &proof, &stop, &before, ruled, request).await }
    });
    carried(listener, app, stopped, bounds, Arc::default(), None).await
}

/// The time of an answer of the rules to a hook that comes to the socket (`ruled.rs`, The time of an
/// answer): the clock of the hub, which the handler reads without its lock, and the bound.
#[derive(Clone)]
struct Ruling {
    clock: Arc<dyn Clock>,
    most: Duration,
    /// The most that a turn of steer off waits ([`Bounds::steer`]).
    steer: Duration,
    /// What has the sanitizer of the home make its matcher, and read an input, before a request that
    /// brings a text takes the lock of the hub (`through.rs`).
    doors: Doors,
}

/// The one that listens next on the listener of a serving (`listen/front.rs`).
struct Next {
    /// Where the listener goes once the serving takes no more connections.
    back: oneshot::Sender<tokio::net::TcpListener>,
    /// Ends the taking of connections ahead of the stop. Those that come wait for the next one.
    rests: oneshot::Receiver<()>,
}

/// Serves `app` on `listener` until `stopped`, each connection paced and counted ([`Listening`]):
/// how it ended, and what is left of the grace of its stop, where one began. The listener goes to
/// `next` once it takes no more connections, where one is given, and closes otherwise.
async fn carried(
    listener: TcpListener,
    app: axum::Router,
    stopped: impl Future<Output = ()> + Send + 'static,
    bounds: Bounds,
    connections: Arc<Connections>,
    next: Option<Next>,
) -> (io::Result<()>, Option<Deadline>) {
    let ending = Arc::clone(&connections);
    let listener = match listener
        .set_nonblocking(true)
        .and_then(|()| tokio::net::TcpListener::from_std(listener))
    {
        Ok(listener) => Listening {
            listener: Some(listener),
            next,
            bounds,
            connections,
        },
        Err(error) => return (Err(error), None),
    };
    let (began, beginning) = oneshot::channel::<()>();
    let stopped = async move {
        stopped.await;
        // Before the transport is told, which then ends the connections that idle.
        ending.stop();
        let _ = began.send(());
    };
    let serving = axum::serve(listener, app.into_make_service_with_connect_info::<Pace>())
        .with_graceful_shutdown(stopped)
        .into_future();
    tokio::pin!(serving);
    // The grace begins with the stop. A serving that ended before, or as it began, gives no
    // grace, and the stop then gives the drain a grace of its own.
    let began = tokio::select! {
        served = &mut serving => return (served, None),
        began = beginning => began.is_ok(),
    };
    if !began {
        return (serving.await, None);
    }
    let mut grace = Deadline::after(bounds.grace);
    let served = tokio::select! {
        served = &mut serving => served,
        () = &mut grace => Ok(()),
    };
    (served, Some(grace))
}

/// A request as the socket took it, owned, so that the door and the hub take it on a thread of
/// their own (the module doc, The serving).
struct Owned {
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
}

impl Owned {
    /// The headers, as the door and the hub read them.
    fn headers(&self) -> Vec<(&str, &str)> {
        self.headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect()
    }
}

/// Runs `call` on the hub under its one lock, on a thread of the runtime that may block, so that a
/// long call of the hub, or a wait for its lock, holds no thread that serves connections (the
/// module doc, The serving). A call that panicked is `None`, and the panic is said as every panic
/// is. The call may take the projections: it waits for a job of the writer that has them before it
/// takes the hub (`hub/turn.rs`).
async fn on_the_hub<S, T>(
    hub: &Arc<Mutex<Hub<S>>>,
    call: impl FnOnce(&mut Hub<S>) -> T + Send + 'static,
) -> Option<T>
where
    S: Store + Send + 'static,
    T: Send + 'static,
{
    on_the_hub_where(hub, |_| true, call).await
}

/// [`on_the_hub`] with what became of a job, or of several, once the projections caught up with what
/// they wrote, with the hub free for that (`hub/follow.rs`).
async fn on_the_hub_with<S, K, T>(
    hub: &Arc<Mutex<Hub<S>>>,
    kept: K,
    call: impl FnOnce(&mut Hub<S>, K) -> T + Send + 'static,
) -> Option<T>
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
    K: Keeps + Send + 'static,
    T: Send + 'static,
{
    let hub = Arc::clone(hub);
    tokio::task::spawn_blocking(move || with_the_log_followed(&hub, kept, call))
        .await
        .ok()
}

/// [`on_the_hub`] for a call that takes the projections only where `needs` says so, and otherwise
/// waits for no job that has them.
async fn on_the_hub_where<S, T>(
    hub: &Arc<Mutex<Hub<S>>>,
    needs: impl FnOnce(&Hub<S>) -> bool + Send + 'static,
    call: impl FnOnce(&mut Hub<S>) -> T + Send + 'static,
) -> Option<T>
where
    S: Store + Send + 'static,
    T: Send + 'static,
{
    on_the_hub_after(hub, || (), needs, move |hub, ()| call(hub)).await
}

/// [`on_the_hub_where`], with `first` run on the same thread before the hub is asked for anything, whose
/// answer the call is given.
async fn on_the_hub_after<S, F, T>(
    hub: &Arc<Mutex<Hub<S>>>,
    first: impl FnOnce() -> F + Send + 'static,
    needs: impl FnOnce(&Hub<S>) -> bool + Send + 'static,
    call: impl FnOnce(&mut Hub<S>, F) -> T + Send + 'static,
) -> Option<T>
where
    S: Store + Send + 'static,
    T: Send + 'static,
{
    let hub = Arc::clone(hub);
    tokio::task::spawn_blocking(move || {
        let first = first();
        with_the_turn(&hub, needs, |hub| call(hub, first))
    })
    .await
    .ok()
}

/// [`on_the_hub`] for a call that needs no projections.
async fn on_the_hub_alone<S, T>(
    hub: &Arc<Mutex<Hub<S>>>,
    call: impl FnOnce(&mut Hub<S>) -> T + Send + 'static,
) -> Option<T>
where
    S: Store + Send + 'static,
    T: Send + 'static,
{
    on_the_hub_where(hub, |_| false, call).await
}

/// The most bytes of a body that the daemon reads on the path of `own`, `None` for a route of the
/// API (the module doc, The serving): the bound of a hook on the path of a hook or of a status
/// line, which the hub takes as a hook; that of telemetry on a path of telemetry; and one byte past
/// the bound of the API on the path of a route, of the stop, of the setting steer or of a page, so that the hub refuses a
/// longer body without waiting for the rest of it.
fn body_most(own: Option<&Own<'_>>) -> usize {
    match own {
        Some(Own::Hook { .. } | Own::StatusLine { .. }) => HOOK_MOST,
        Some(Own::Telemetry { .. }) => TELEMETRY_MOST,
        Some(
            Own::Stop | Own::HookKey | Own::Code | Own::Steer { .. } | Own::Over | Own::Page { .. },
        )
        | None => BODY_MOST + 1,
    }
}

/// Gives the hub what a scan defined (`Hub::defined`, `Hub::declare`) under its lock, and where the
/// price table changed, rebuilds the projections on the reader apart of the hub with no lock held
/// and swaps them in under it, so that no request waits for a read of the whole log.
async fn take_defined<S>(hub: &Arc<Mutex<Hub<S>>>, defined: Defined)
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync + 'static,
{
    let rebuild = on_the_hub(hub, move |hub| {
        // The standing rules are compared after this, beside the lock ([`settle_rules`]).
        let rebuild = hub.defined(defined.world, defined.prices);
        hub.declare(defined.declarations);
        hub.define_policies(defined.policies);
        hub.define_standing(defined.standing);
        hub.define_sanitizer(defined.sanitizer);
        hub.define_using(defined.using);
        rebuild
    })
    .await
    .flatten();
    settle_rules(hub).await;
    if let Some(rebuild) = rebuild {
        rebuilt_apart(hub, rebuild).await;
    }
    end_yeses(hub).await;
}

/// Writes at once which yeses to a text of `sanitizer.toml` are spent, where the hub found that one is
/// (`Hub::end_yeses`).
async fn end_yeses<S>(hub: &Arc<Mutex<Hub<S>>>)
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync + 'static,
{
    if let Some(Some(waiting)) = on_the_hub(hub, Hub::end_yeses).await {
        once_kept(hub, waiting, Hub::fell_due).await;
    }
}

/// Compares the standing rules of the inbox with the confirmed ones where that is due, with no lock of the
/// hub held, and swaps the comparison in under it, so that no request waits while project files as long as
/// a session can write them are compared (`inbox/confirmed.rs`). Whoever comes meanwhile waits for that one.
async fn compare_rules<S>(hub: &Arc<Mutex<Hub<S>>>)
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let turn = on_the_hub_alone(hub, |hub| {
        hub.rules_are_due().then(|| hub.turn_to_compare())
    });
    let Some(Some(turn)) = turn.await else {
        return;
    };
    let turn = turn.lock_owned().await;
    let hub = Arc::clone(hub);
    let _ = tokio::task::spawn_blocking(move || {
        // It ends with the comparison, also where whoever asked for that is gone.
        let _turn = turn;
        while let Some(comparing) = with_the_turn(&hub, |_| false, |hub| hub.rules_to_compare()) {
            let compared = comparing.run();
            drop(with_the_turn(
                &hub,
                |_| false,
                move |hub| hub.rules_compared(compared),
            ));
        }
    })
    .await;
}

/// Compares the standing rules before the hub takes `owned`, where that asks for the inbox, so that what a
/// surface reads after a confirmation, or confirms, is of the confirmation and the files that the hub has.
async fn rules_compared_before<S>(hub: &Arc<Mutex<Hub<S>>>, owned: &Arc<Owned>)
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    if owned.path == "/v1/inbox" || owned.path.starts_with("/v1/inbox/") {
        compare_rules(hub).await;
    }
}

/// Has the rules compared where that is due ([`compare_rules`]) and the writer do what the standing rules
/// ask of it (`Hub::settle_rules`), and waits for it outside the lock of the hub: it reads the body of the
/// last confirmation, and then writes what lapsed from it.
async fn settle_rules<S>(hub: &Arc<Mutex<Hub<S>>>)
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync + 'static,
{
    for _ in 0..2 {
        compare_rules(hub).await;
        let Some(Some(waiting)) = on_the_hub(hub, Hub::settle_rules).await else {
            break;
        };
        let kept = waiting.kept().await;
        let _ = on_the_hub_with(hub, kept, Hub::rules_settled).await;
    }
    compare_rules(hub).await;
}

/// Runs `rebuild` on a thread that may block, with no lock of the hub held, and hands what it
/// rebuilt to the hub under its lock (`Hub::rebuilt`). A rebuild that panicked changes nothing.
async fn rebuilt_apart<S>(hub: &Arc<Mutex<Hub<S>>>, rebuild: Rebuild)
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync + 'static,
{
    if let Ok(rebuilt) = tokio::task::spawn_blocking(move || rebuild.run()).await {
        let _ = on_the_hub(hub, move |hub| hub.rebuilt(rebuilt)).await;
    }
}

/// The answer of a list of the events: its page read on the reader apart of the hub with no lock
/// held, on a thread of the runtime that may block, with the views lent under the lock of the hub
/// for each judgement alone, as a stream reads. A read that panicked is `None`.
async fn listed<S>(hub: &Arc<Mutex<Hub<S>>>, listing: Listing) -> Option<Answer>
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync + 'static,
{
    let hub = Arc::clone(hub);
    (tokio::task::spawn_blocking(move || listed_now(&hub, &listing)).await).ok()
}

/// The answer of a list of the events, on this thread ([`listed`]).
pub(super) fn listed_now<S>(hub: &Mutex<Hub<S>>, listing: &Listing) -> Answer
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync + 'static,
{
    let reader = with_the_turn(hub, |_| false, |hub| hub.reader_apart());
    listing.answer(reader.as_ref(), &|judge| lend(hub, judge))
}

/// What the call on the hub gives a request: what the hub served, or, for a job of a hook or of
/// telemetry that it handed over to the writer, the task that waits for the job and answers it,
/// spawned with the hand over (the module doc, The serving).
enum Handed {
    /// What the hub served, where it handed no job over.
    Served(Box<Served>),
    /// The task that waits for a job and gives the answer of the hub after it.
    Answering(tokio::task::JoinHandle<Option<Answer>>),
}

/// Hands the hooks of the spool of the session of `end` ahead of it through `before`, on a thread
/// that may block, within the budget of `end` on the clock of the hub (the module doc, The
/// serving): what the handing gave, and the deadline of the budget, within which the job of `end`
/// waits for room too.
async fn handed_ahead<S>(
    hub: &Arc<Mutex<Hub<S>>>,
    before: &HandAhead,
    end: End,
) -> (Option<Ahead>, Option<Deadline>)
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let now = on_the_hub_alone(hub, |hub| hub.now()).await;
    let mut within = Deadline::after(now.map_or(end.budget, |now| end.left(now)));
    let before = Arc::clone(before);
    match tokio::task::spawn_blocking(move || {
        let ahead = before(&end, &mut within);
        (ahead, within)
    })
    .await
    {
        Ok((ahead, within)) => (ahead, Some(within)),
        Err(_) => (None, None),
    }
}

/// Hands every hook that the spool holds to the hub ahead of a read of the API, or of a command that
/// starts a session or sets a budget, through `before`, on a thread that may block, and waits for their jobs and for the
/// hooks that another hands now, so that the views that answer it hold them (the module doc, The
/// serving). All of it has one deadline, `READ_BUDGET` from the start, past which the read is
/// answered with what the hub holds. What was not handed by then is left to a pass. The jobs handed
/// go on in a task of their own, which answers each on the hub and settles the files of the spool as
/// they end, and for which nobody waits longer. It says whether the hub holds every hook that the
/// spool held.
///
/// The handing looks at the deadline `within` itself, between its reads. One that hangs inside a call of the
/// system does not, so `over`, of the same moment, ends the wait for the handing too.
async fn after_every_hook<S>(
    hub: Arc<Mutex<Hub<S>>>,
    before: HandAhead,
    (mut within, over): (Deadline, Deadline),
) -> bool
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let mut handing = tokio::task::spawn_blocking(move || {
        let ahead = before(&End::read(), &mut within);
        (ahead, within)
    });
    let handed = tokio::select! {
        biased;
        handed = &mut handing => handed,
        () = over => {
            // What it hands once it comes back is settled all the same, or its files stayed in flight.
            tokio::spawn(async move {
                if let Ok((Some(ahead), _)) = handing.await {
                    ahead.kept(&hub).await.settled().await;
                }
            });
            return false;
        }
    };
    let (ahead, within) = match handed {
        Ok((Some(ahead), within)) => (ahead, within),
        // The spool holds nothing.
        Ok((None, _)) => return true,
        Err(_) => return false,
    };
    let cut = ahead.cut;
    let (kept, taken) = oneshot::channel();
    tokio::spawn(async move {
        let mut settling = ahead.kept(&hub).await;
        let left = settling.left();
        // Nobody takes them once the budget ran out.
        let _ = kept.send((left, std::mem::take(&mut settling.waits)));
        settling.settled().await;
    });
    let settled = async {
        match taken.await {
            Ok((left, waits)) => all_settled(waits).await && !left,
            Err(_) => false,
        }
    };
    tokio::select! {
        biased;
        settled = settled => settled && !cut,
        () = within => false,
    }
}

/// Waits until the store is synced through every job that was answered before this call, or until
/// `within` has passed, as the answer by which a rule lets a hook go on does (the module doc of
/// `hub.rs`, The rules). A sync that failed ends the wait.
async fn synced<S>(hub: &Arc<Mutex<Hub<S>>>, within: Deadline)
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let synced = async {
        let (done, synced) = tokio::sync::oneshot::channel();
        // Where the call panicked, it dropped the sender, which ends the wait.
        on_the_hub_alone(hub, move |hub| {
            hub.once_synced(Box::new(move || {
                let _ = done.send(());
            }));
        })
        .await;
        let _ = synced.await;
    };
    // The wait for the lock of the hub counts too.
    tokio::select! {
        biased;
        () = synced => {}
        () = within => {}
    }
}

/// A hook as its request brought it, for each time that it is handed to the hub.
#[derive(Clone)]
struct Posted {
    owned: Arc<Owned>,
    body: Arc<Vec<u8>>,
    since: Since,
    /// Its input as the sanitizer read it, once that was done (`through.rs`).
    reading: Option<AsRead>,
    /// What was read of the disk for it.
    laid: Option<Arc<Laid>>,
    /// Who sent it, where its route asks ([`sent_by`]).
    sender: Sender,
    /// The connection that it came over, for a command that is judged once more ([`worked`]).
    accepted: Option<Accepted>,
}

impl Posted {
    /// Whether serving it needs the projections.
    fn needs_projections<S>(&self, hub: &Hub<S>) -> bool
    where
        S: Store + Send + 'static,
        S::Reader: Reader + Send + Sync,
    {
        hub.needs_projections(&Asked {
            method: &self.owned.method,
            path: &self.owned.path,
            headers: &self.owned.headers(),
        })
    }

    /// Serves it on `hub`, about which the list was asked `asks` times before, with the rows that were read
    /// before the call, or gives which are to be read.
    fn served<S>(
        &self,
        hub: &mut Hub<S>,
        asks: AskedBefore,
        ready: Ready,
    ) -> Result<Served, Box<Wanted>>
    where
        S: Store + Send + 'static,
        S::Reader: Reader + Send + Sync,
    {
        let headers = self.owned.headers();
        let request = Request {
            method: &self.owned.method,
            path: &self.owned.path,
            query: &self.owned.query,
            headers: &headers,
            body: &self.body,
        };
        let (reading, laid) = (self.reading.as_ref(), self.laid.as_ref());
        hub.serve_laid(
            &request,
            self.since,
            reading,
            (laid, asks),
            (ready, &self.sender),
        )
    }

    /// What became of the job of this hook, for which `waiting` waits. Where the list gave no answer to a call
    /// that starts workers, the hook is handed in again after the pause that its job names, in which the writer
    /// has other hooks (`ruled.rs`). The answer alone where the hub hands no job over for it then.
    async fn kept<S>(
        self,
        hub: &Arc<Mutex<Hub<S>>>,
        waiting: Waiting,
    ) -> Result<JobKept, Option<Answer>>
    where
        S: Store + Send + 'static,
        S::Reader: Reader + Send + Sync,
    {
        let mut kept = waiting.kept().await;
        let mut asks = AskedBefore::default();
        while let Some(end) = kept.again().map(Pause::end) {
            end.await;
            asks = asks.next();
            let (asking, handed) = (self.clone(), self.clone());
            let needs = move |hub: &Hub<S>| asking.needs_projections(hub);
            // A hook wants no rows.
            let serves = move |hub: &mut Hub<S>| handed.served(hub, asks, Ready::default());
            let served = on_the_hub_where(hub, needs, serves).await;
            kept = match served {
                Some(Ok(Served::Waits(waiting))) => waiting.kept().await,
                Some(Ok(Served::Whole(answer))) => return Err(Some(answer)),
                _ => return Err(None),
            };
        }
        Ok(kept)
    }
}

/// The answer to a hook whose job the hub queued, once its job and those of the hooks handed
/// ahead of it ended (the module doc, The serving): the answer of the hub, or `503 busy` where a
/// hook handed ahead of it stays for a later pass, or a hook of its session that another hands is
/// not settled within `within`, the deadline of its budget, so that its shim spools it and a pass
/// takes it after that one, in the order of their stamps. An answer that a rule decided is given in
/// either case, since the log says that it was applied. The files of the spool are settled after the
/// answer, which never waits for them. An answer by which a rule lets the hook go on waits for the
/// sync of its decision while anything is left of the time of the answer by `ruled`.
async fn answered_after<S>(
    hub: Arc<Mutex<Hub<S>>>,
    (posted, waiting): (Posted, Waiting),
    ahead: Option<Ahead>,
    within: Option<Deadline>,
    ruled: Ruling,
) -> Option<Answer>
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let settling = match ahead {
        Some(ahead) => Some(ahead.kept(&hub).await),
        None => None,
    };
    let kept = match posted.kept(&hub, waiting).await {
        Ok(kept) => kept,
        Err(answer) => {
            if let Some(settling) = settling {
                tokio::spawn(settling.settled());
            }
            return answer;
        }
    };
    let (waits, decided) = kept.ruled().map_or((false, false), |answer| {
        (
            answer.waits_for_the_sync(),
            answer.decides || answer.holds_back(),
        )
    });
    // The wait for the lock of the hub counts too.
    let left = kept
        .due()
        .filter(|_| waits)
        .map(|due| due.left(ruled.clock.now()).min(ruled.most))
        .filter(|left| !left.is_zero())
        .map(Deadline::after);
    let answered = on_the_hub_with(&hub, kept, |hub, kept| {
        (hub.answer_kept(kept), hub.rules_are_left())
    })
    .await;
    let (answer, uncompared) = answered.unzip();
    if uncompared == Some(true) {
        // The person confirmed rules. The answer waits for no comparison, and the next question of the
        // inbox does ([`rules_compared_before`]).
        let hub = Arc::clone(&hub);
        tokio::spawn(async move { settle_rules(&hub).await });
    }
    if let Some(left) = left {
        synced(&hub, left).await;
    }
    let Some(mut settling) = settling else {
        return answer;
    };
    let left = settling.left() || !settling.others(within).await;
    tokio::spawn(settling.settled());
    match answer {
        Some(answer) if left && !decided && (200..300).contains(&answer.status) => {
            Some(server::refuse(ErrorCode::Busy))
        }
        answer => answer,
    }
}

/// The answer to a body of telemetry that its receiver takes, taken in its parts
/// (`telemetry.rs`, In parts): the parts are made on a thread that may block, and each is handed
/// once the writer holds no job of the hub and the hub has handed it none for the quiet
/// ([`Flight::give_way`](super::served::Flight::give_way)), for at most [`GIVES_WAY_MOST`] over
/// all the parts of the body, or until the daemon stops ([`stop_begins`]), and once the part
/// before it is kept and answered. The first answer that is not `200` ends the body, and the
/// answer of the last part answers it. `None` where a call on the hub panicked.
async fn told_in_parts<S>(hub: Arc<Mutex<Hub<S>>>, telemetering: Telemetering) -> Option<Answer>
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let (flight, clock, ending) =
        on_the_hub_alone(&hub, |hub| (hub.flight(), hub.clock(), hub.ending())).await?;
    let stops = move || ending.ended();
    let telemetering = Arc::new(telemetering);
    let splitting = Arc::clone(&telemetering);
    let parts = tokio::task::spawn_blocking(move || splitting.parts())
        .await
        .ok()?;
    let count = parts.len();
    let mut most = Deadline::after(GIVES_WAY_MOST);
    let mut answer = None;
    for (n, part) in parts.into_iter().enumerate() {
        flight.give_way(clock.as_ref(), &mut most, &stops).await;
        let taking = Arc::clone(&telemetering);
        let waiting = match on_the_hub_alone(&hub, move |hub| {
            hub.telemetry_part(&taking, part, n + 1 == count)
        })
        .await?
        {
            Ok(waiting) => waiting,
            Err(answer) => return Some(answer),
        };
        let kept = waiting.kept().await;
        let answered = on_the_hub_with(&hub, kept, Hub::answer_kept).await?;
        if answered.status != 200 {
            return Some(answered);
        }
        answer = Some(answered);
    }
    answer
}

/// Why a request goes to the hub again.
enum Again {
    /// Its answer reads rows that are to be read before the call.
    Rows(Box<Wanted>),
    /// The hooks handed ahead of it hold the room of the queue: they, its budget, and the refusal
    /// that it is answered with where that runs out.
    Room(Box<(Option<Ahead>, Option<Deadline>, Answer)>),
    /// The same command is under way, until this watch ends, for which the request waits in this room.
    Same(watch::Receiver<()>, live::Room),
}

/// Whose the node of the daemon of `home` is, by the word of the registry where the start loaded one: the picture and the ingest
/// then judge one link alike.
fn person_of(home: &Path, watching: Option<&Watching>) -> Person {
    let mut homes = vec![home.to_owned()];
    homes.extend(home.canonicalize());
    homes.dedup();
    let whose = watching.map_or_else(|| WhoseLinks::at_home(home, None), Watching::whose);
    Person { homes, whose }
}

/// The picture of the disk of this node, which is that of `person`.
fn picture_of(person: Person, clock: &Arc<dyn Clock>) -> Picture {
    // Of the folder of a session nothing is needed but where it lies, which whoever looks asks for himself.
    let nothing_else = Arc::new(|_: &Path, _: &dyn Files, _: &dyn Resolve| ());
    Picture::new(
        Arc::new(FilesOnDisk),
        Arc::new(FoldersOnDisk),
        nothing_else,
        person,
        Arc::clone(clock),
    )
}

/// What the files of the place say for the hook `body` to `path`, where it is of a call of a worker about
/// which the rules ask the router: read before the hub takes the hook, on a thread that may block and
/// with no lock held (`placing/laid.rs`). What is not read in the time that the hook has, which came at `since`,
/// is late: the rules answer without it. The hub reads no file by itself. So it is for a launch, which waits
/// for its files as long as [`laid::LAUNCH_WAITS`] says, and for a confirmation of the standing rules, which waits as long
/// for its folders.
async fn read_ahead<S>(
    hub: &Arc<Mutex<Hub<S>>>,
    owned: &Arc<Owned>,
    body: &Arc<Vec<u8>>,
    since: Since,
) -> Option<Arc<Laid>>
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let (method, path, _) = laid::LAUNCHES;
    let ahead = if let Some(Own::Hook { harness }) = Own::of(&owned.path) {
        let (call, harness) = (Call::of(body)?, harness.to_owned());
        let of = (harness.clone(), call.clone());
        let needs = move |hub: &Hub<S>| hub.reads_for(&of.0, &of.1, None);
        let came = (since, waited_by_the_shim(&owned.headers()));
        let reads = move |hub: &mut Hub<S>| hub.reads_ahead(&harness, call, came, None);
        on_the_hub_where(hub, needs, reads).await??
    } else if (owned.method.as_str(), owned.path.as_str()) == (method, path) {
        let (owned, body) = (Arc::clone(owned), Arc::clone(body));
        let reads = move |hub: &mut Hub<S>| {
            let asked = Asked {
                method: &owned.method,
                path: &owned.path,
                headers: &owned.headers(),
            };
            hub.reads_launch(&asked, &body)
        };
        on_the_hub(hub, reads).await??
    } else if (owned.method.as_str(), owned.path.as_str()) == (CONFIRMS.0, CONFIRMS.1) {
        let owned = Arc::clone(owned);
        let reads = move |hub: &mut Hub<S>| {
            hub.reads_falls(&Asked {
                method: &owned.method,
                path: &owned.path,
                headers: &owned.headers(),
            })
        };
        let falls = on_the_hub(hub, reads).await??;
        let deadline = falls.deadline();
        return Some(read_within(move |_| falls.read(), deadline).await);
    } else {
        return None;
    };
    let deadline = ahead.deadline();
    let Some(reading) = ahead.reading else {
        return Some(Arc::new(Laid::Late));
    };
    Some(read_within(move |so_far| reading.read(so_far), deadline).await)
}

/// The answer to a turn of steer off, or to the question how it stands, whose job `waiting` waits for: once the
/// projections caught up with it, or after `most` with what is known by then (`steered.rs`, What a turn off waits
/// for). The catch up goes on after that. A turn off waits for the acts that are under way as well, no longer in all. An
/// answer that is ready by then is given as it is, with what may still arrive beside it.
async fn answered_soon<S>(
    hub: Arc<Mutex<Hub<S>>>,
    waiting: Waiting,
    mut most: Deadline,
) -> Option<Answer>
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let (turns_off, withdrawn) = (waiting.turns_off(), waiting.withdrawn());
    let known: Arc<OnceLock<Option<steered::Stands>>> = Arc::default();
    let (says, after) = (Arc::clone(&known), Arc::clone(&hub));
    let whole = tokio::spawn(async move {
        let kept = waiting.kept().await;
        let _ = says.set(kept.steer());
        on_the_hub_with(&after, kept, Hub::answer_kept).await
    });
    let mut answer = tokio::select! {
        biased;
        answer = whole => answer.ok().flatten(),
        () = &mut most => {
            let stands = known.get().copied().flatten();
            on_the_hub_alone(&hub, move |hub| hub.steer_is_late(stands, turns_off)).await
        }
    }?;
    if let Some(withdrawn) = withdrawn {
        // What is on its way into a session goes there before the person reads that nothing does.
        if turns_off {
            tokio::select! {
                biased;
                () = withdrawn.acted() => {}
                () = most => {}
            }
        }
        withdrawn.still_out_beside(&mut answer.body);
    }
    Some(answer)
}

/// What `reads` gives on a thread that may block, or what it has by `deadline`.
async fn read_within(
    reads: impl FnOnce(&SoFar) -> Laid + Send + 'static,
    deadline: Deadline,
) -> Arc<Laid> {
    let so_far = SoFar::default();
    let told = so_far.clone();
    let read = tokio::task::spawn_blocking(move || reads(&told));
    Arc::new(tokio::select! {
        biased;
        read = read => read.unwrap_or(Laid::Late),
        () = deadline => so_far.taken(),
    })
}

/// Serves the request `owned` with its body `body` on the hub: what the hub served, or the task
/// that waits for its job and answers it, spawned as the job is handed over. Where the request is
/// a hook that ends a turn or a session, `ending` hands the hooks of the spool of its session from
/// before it to the hub first, and its job waits for room within its budget (the module doc, The
/// serving). The time of an answer of the rules counts from `since`. A command with work before it is
/// judged once more over the connection `accepted`. `None` where a call on the hub panicked.
async fn served<S>(
    hub: Arc<Mutex<Hub<S>>>,
    owned: Arc<Owned>,
    body: Vec<u8>,
    ending: Option<(HandAhead, End)>,
    (ruled, since): (Ruling, Since),
    (sender, accepted): (Sender, Option<Accepted>),
) -> Option<Handed>
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let runtime = tokio::runtime::Handle::current();
    let (mut ahead, mut within) = match ending {
        Some((before, end)) => handed_ahead(&hub, &before, end).await,
        None => (None, None),
    };
    // A handing that ended before the last of those hooks leaves the rest to a pass, and this hook
    // too, which comes after them.
    if let Some(cut) = ahead.take_if(|ahead| ahead.cut) {
        let after = Arc::clone(&hub);
        runtime.spawn(async move { cut.kept(&after).await.settled().await });
        return Some(Handed::Served(Box::new(Served::Whole(server::refuse(
            ErrorCode::Busy,
        )))));
    }
    // The job of a hook or of telemetry is waited for outside the lock of the hub, so that the
    // requests in flight share one commit of the store (`keep.rs`, Jobs in flight). The wait and
    // the answer run as a task of their own, spawned under the call on the hub as it hands the job
    // over: a client that goes at any moment, the moment of the hand over included, ends the
    // request and not the task, so the views catch up and the live streams wake after every kept
    // job (the module doc).
    let body = Arc::new(body);
    let laid = read_ahead(&hub, &owned, &body, since).await;
    let posted = Posted {
        owned,
        body,
        since,
        reading: None,
        laid,
        sender,
        accepted,
    };
    // A turn of steer off waits for room in the queue as well, so that the log has it behind the job that runs.
    let turns_off = posted.owned.path == STEER_OFF;
    if turns_off {
        within = Some(Deadline::after(ruled.steer));
    }
    let mut ready = Ready::default();
    // How long the request waits for commands that are the same as its own, however many it finds.
    let mut behind = None;
    loop {
        // Before each call, since files can come while the rows for the next one are read.
        rules_compared_before(&hub, &posted.owned).await;
        let read = core::mem::take(&mut ready);
        let (asking, posted) = (posted.clone(), posted.clone());
        let (spawning, after) = (runtime.clone(), Arc::clone(&hub));
        let (handing, budget) = (ahead.take(), within.take());
        // A request that brings a text waits for the matcher of the values, which may ask a store of
        // the system, before it takes the lock, and the sanitizer reads the input of a hook then.
        let (doors, brings) = (ruled.doors.clone(), posted.clone());
        let first = move || before_the_lock(&doors, &brings.owned, &brings.body);
        let ruled = ruled.clone();
        let needs = move |hub: &Hub<S>| asking.needs_projections(hub);
        let served = on_the_hub_after(&hub, first, needs, move |hub, reading| {
            let posted = Posted { reading, ..posted };
            let served = match posted.served(hub, AskedBefore::default(), read) {
                Ok(served) => served,
                Err(wanted) => return Err(Again::Rows(wanted)),
            };
            match served {
                Served::Waits(waiting) if waiting.is_soon() => {
                    let most = budget.unwrap_or_else(|| Deadline::after(ruled.steer));
                    Ok(Handed::Answering(
                        spawning.spawn(answered_soon(after, waiting, most)),
                    ))
                }
                Served::Waits(waiting) => {
                    let hook = (posted, waiting);
                    Ok(Handed::Answering(spawning.spawn(answered_after(
                        after, hook, handing, budget, ruled,
                    ))))
                }
                // The work before a command runs in a task of its own as well, so a client that goes
                // ends the request and not the work.
                Served::Working(works) => Ok(Handed::Answering(
                    spawning.spawn(worked(after, posted, *works)),
                )),
                Served::Behind(first, room) => Err(Again::Same(first, room)),
                // A body of telemetry is taken in its parts by a task of its own, as the job of a
                // hook is waited for.
                Served::Telemetry(telemetering) => {
                    if let Some(handing) = handing {
                        let settling = Arc::clone(&after);
                        spawning
                            .spawn(async move { handing.kept(&settling).await.settled().await });
                    }
                    Ok(Handed::Answering(
                        spawning.spawn(told_in_parts(after, *telemetering)),
                    ))
                }
                // The jobs of the hooks handed ahead of this one may hold the room of the queue.
                Served::Whole(answer)
                    if answer.status == 503 && (handing.is_some() || turns_off) =>
                {
                    Err(Again::Room(Box::new((handing, budget, answer))))
                }
                served => {
                    if let Some(handing) = handing {
                        spawning.spawn(async move { handing.kept(&after).await.settled().await });
                    }
                    Ok(Handed::Served(Box::new(served)))
                }
            }
        })
        .await;
        match served {
            Some(Ok(handed)) => return Some(handed),
            // The rows of the folded groups are read with the hub free (`hub/fold/ready.rs`). Only a
            // request that reads asks for them, which hands no hooks ahead and has no budget.
            Some(Err(Again::Rows(wanted))) => {
                match tokio::task::spawn_blocking(move || wanted.read()).await {
                    Ok(read) => ready = read,
                    Err(_) => return None,
                }
            }
            // Its sender is dropped with the first command, once that was answered.
            Some(Err(Again::Same(first, room))) => {
                let within = behind.get_or_insert_with(|| Deadline::after(live::WORK_WAITS));
                if !room.behind(first, within).await {
                    return Some(Handed::Served(Box::new(Served::Whole(still_under_way()))));
                }
            }
            Some(Err(Again::Room(held))) => {
                let (handing, budget, answer) = *held;
                // It waits for room within its budget, and is answered `503` once that ran out,
                // which leaves it to a pass after the hooks handed ahead of it.
                within = budget;
                if let Some(within) = within.as_mut()
                    && paused(within, ROOM_AFTER).await
                {
                    ahead = handing;
                    continue;
                }
                if let Some(handing) = handing {
                    let after = Arc::clone(&hub);
                    runtime.spawn(async move { handing.kept(&after).await.settled().await });
                }
                return Some(Handed::Served(Box::new(Served::Whole(answer))));
            }
            None => return None,
        }
    }
}

/// The answer to a command with work before it (`served.rs`, Work before a command), which `posted` sent: the
/// work runs in its room, the command is judged once more, by the work itself right before it acts or else after
/// it, and its job goes to the writer. `None` where the work or a call on the hub panicked.
async fn worked<S>(
    hub: Arc<Mutex<Hub<S>>>,
    posted: Posted,
    Works {
        named,
        work,
        judged,
        conflict,
        room,
        under,
    }: Works,
) -> Option<Answer>
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let (posted, passed) = (Arc::new(posted), Arc::new(AtomicBool::new(false)));
    let (judging, asked, passes) = (Arc::clone(&hub), Arc::clone(&posted), Arc::clone(&passed));
    let runtime = tokio::runtime::Handle::current();
    // The work runs on a thread that may block, so it waits there for what the hub says.
    judged.by(
        move || match runtime.block_on(refused_since(&judging, &asked)) {
            Some(refused) => Err(refused),
            None => {
                passes.store(true, Ordering::Release);
                Ok(())
            }
        },
    );
    let gave = match room.done(work).await {
        Ok(gave) => gave,
        Err(Ran::Busy) => return Some(too_much()),
        Err(_) => return None,
    };
    if gave.is_ok()
        && !passed.load(Ordering::Acquire)
        && let Some(refused) = refused_since(&hub, &posted).await
    {
        return Some(refused);
    }
    let named = if passed.load(Ordering::Acquire) {
        named.that_acted()
    } else {
        named
    };
    let command = Command::worked(gave, conflict);
    let handed = on_the_hub(&hub, move |hub| hub.command_of(named, command, None)).await?;
    let answer = match handed {
        Served::Waits(waiting) => {
            let kept = waiting.kept().await;
            on_the_hub(&hub, move |hub| hub.answer_kept(kept)).await
        }
        Served::Whole(answer) => Some(answer),
        _ => None,
    };
    // Who sent the same command waited for this, and finds the answer in the ledger.
    drop(under);
    answer
}

/// The refusal of a command whose work ran meanwhile, by what holds now (`Hub::refused_since`). The
/// system is asked once more whose the connection is.
async fn refused_since<S>(hub: &Arc<Mutex<Hub<S>>>, posted: &Posted) -> Option<Answer>
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let (accepted, sender) = (posted.accepted.clone(), posted.sender.clone());
    let judged = judged_by(
        hub,
        &posted.owned,
        &posted.body,
        move |harnesses, for_a_name| whose_is(accepted.clone(), harnesses, for_a_name),
        move |hub, asked, given, told| {
            let untold = holder::Whose::Untold(holder::Untold::Unanswered);
            let whose = told.map_or(untold, |told| told.whose);
            hub.refused_since(asked, given, whose, &sender)
        },
    );
    judged.await.unwrap_or_else(Some)
}

/// The paths below which the inputs of the harnesses are posted, their hooks and their status lines.
const INPUTS: [&str; 2] = ["/hooks/", "/statusline/"];

/// The path of what the daemon says of its installation.
const INSTALLATION: &str = "/v1/installation";

/// Has the sanitizer behind `doors` know the values before the lock of the hub is taken for
/// `asking`, a request with this body that can bring a text, and gives the reading of the body where
/// it is the input of a harness, whose folder is read then too.
///
/// The one read that waits for the vault, for a second at the most, is that of the installation, which says whether the
/// sanitizer is closed: a vault that the person mended a moment ago is read first, and the answer says what is so now.
fn before_the_lock(doors: &Doors, asking: &Owned, body: &[u8]) -> Option<AsRead> {
    if asking.method == "GET" {
        if asking.path == INSTALLATION {
            doors.asks();
        }
        return None;
    }
    if let Some(harness) = (INPUTS.iter()).find_map(|path| asking.path.strip_prefix(path)) {
        let came = doors.looks(body);
        return Some(doors.read_posted(harness, body).since(came));
    }
    // The turn of steer off brings none, and waits for no vault.
    if asking.path != STEER_OFF {
        doors.ready();
    }
    None
}

/// Who sent a request that the system is asked about (`Hub::for_the_person`, `Hub::asks_sender`), given
/// its body `body`, or the refusal of one for what only the person does or reads that does not come
/// from the person (`inbox/sender.rs`). A connection whose ends the listener does not know is one that
/// the system does not tell of, and so is one whose question panicked.
async fn sent_by<S>(
    hub: &Arc<Mutex<Hub<S>>>,
    owned: &Arc<Owned>,
    body: &[u8],
    accepted: Option<Accepted>,
) -> Result<Sender, Answer>
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    judged(hub, owned, body, move |harnesses, for_a_name| {
        whose_is(accepted.clone(), harnesses, for_a_name)
    })
    .await
}

/// What the system says of whose the connection `accepted` is, against these harnesses, and whether for a
/// name.
async fn whose_is(
    accepted: Option<Accepted>,
    harnesses: Vec<(hive_core::id::SessionId, super::watch::Held)>,
    for_a_name: bool,
) -> holder::Told {
    match accepted {
        Some(accepted) => {
            asked_till_told(move || holder::told(&accepted, harnesses.clone(), for_a_name)).await
        }
        None => holder::Whose::Untold(holder::Untold::Unanswered).into(),
    }
}

/// [`sent_by`], where `asks` is asked whose the connection is, against the harnesses that it is given, and
/// whether for a name.
async fn judged<S, F>(
    hub: &Arc<Mutex<Hub<S>>>,
    owned: &Arc<Owned>,
    body: &[u8],
    asks: impl Fn(Vec<(hive_core::id::SessionId, super::watch::Held)>, bool) -> F,
) -> Result<Sender, Answer>
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
    F: Future<Output = holder::Told>,
{
    let judge = |hub: &Hub<S>, asked: &Asked<'_>, given: &[u8], told: Option<holder::Told>| {
        let Some(told) = told else {
            return Ok(UNASKED.clone());
        };
        match hub.not_the_persons(asked, given, told.whose) {
            Some(refused) => Err(refused),
            None => Ok(hub.sender(asked, told)),
        }
    };
    judged_by(hub, owned, body, asks, judge).await.flatten()
}

/// What `judge` says of the request on the hub, given what `asks` said of its connection, or nothing where
/// the system is not asked about such a request. It is asked again where a hook named another harness
/// meanwhile, as what it said is then old.
async fn judged_by<S, F, T>(
    hub: &Arc<Mutex<Hub<S>>>,
    owned: &Arc<Owned>,
    body: &[u8],
    asks: impl Fn(Vec<(hive_core::id::SessionId, super::watch::Held)>, bool) -> F,
    judge: impl Fn(&Hub<S>, &Asked<'_>, &[u8], Option<holder::Told>) -> T + Clone + Send + 'static,
) -> Result<T, Answer>
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
    F: Future<Output = holder::Told>,
    T: Send + 'static,
{
    // The turn of steer off waits for nobody who has the projections (`Hub::harnesses`).
    let needs = owned.path != STEER_OFF;
    for _ in 0..ASKS_MOST {
        let (asking, given, of_nobody) = (Arc::clone(owned), body.to_vec(), judge.clone());
        let asked = on_the_hub_where(
            hub,
            move |_| needs,
            move |hub| {
                let headers = asking.headers();
                let asked = Asked {
                    method: &asking.method,
                    path: &asking.path,
                    headers: &headers,
                };
                match hub.asks_whose(&asked, &given) {
                    Some(harnesses) => Ok((harnesses, hub.asks_for_a_name(&asked))),
                    None => Err(of_nobody(hub, &asked, &given, None)),
                }
            },
        );
        let (harnesses, for_a_name) = match asked.await {
            Some(Ok(asked)) => asked,
            Some(Err(judged)) => return Ok(judged),
            None => return Err(server::refuse(ErrorCode::Internal)),
        };
        let against = harnesses.clone();
        let told = asks(harnesses, for_a_name).await;
        let (judging, given, judge) = (Arc::clone(owned), body.to_vec(), judge.clone());
        let judged = on_the_hub_where(
            hub,
            move |_| needs,
            move |hub| {
                let headers = judging.headers();
                let asked = Asked {
                    method: &judging.method,
                    path: &judging.path,
                    headers: &headers,
                };
                // A harness was named that the system was not asked about: what it said is old.
                (!hub.named_since(&asked, &against)).then(|| judge(hub, &asked, &given, Some(told)))
            },
        );
        match judged.await {
            Some(Some(judged)) => return Ok(judged),
            Some(None) => {}
            None => return Err(server::refuse(ErrorCode::Internal)),
        }
    }
    Err(server::refuse(ErrorCode::Busy))
}

/// How often the system is asked whose one request is, where a hook names another harness each time
/// between the question and the judgement. After that the request is refused as one of a busy daemon.
const ASKS_MOST: usize = 4;

/// What `asks` says of whose a connection is, asked a second time at once where the first answer says nobody
/// for certain and another may do so (`Told::asks_again`), so that a question that failed once refuses nobody. A
/// program that the first answer named, or that ended, sent the request all the same where the second names no
/// process.
async fn asked_till_told(asks: impl Fn() -> holder::Told + Send + Sync + 'static) -> holder::Told {
    use holder::{Below, Untold, Whose};

    let asks = Arc::new(asks);
    let first = Arc::clone(&asks);
    let told = asked_of_the_system(move || first()).await;
    if !told.asks_again() {
        return told;
    }
    // Of the processes that hide, any may hold the connection, so what stands above one says nothing of the rest.
    let ran_here = match told.whose {
        Whose::Untold(Untold::Hidden) => false,
        Whose::Untold(Untold::Ended) => true,
        _ => told.below != Below::NoHarness,
    };
    let again = asked_of_the_system(move || asks()).await;
    match again.whose {
        Whose::Untold(Untold::Gone | Untold::Hidden | Untold::Refused | Untold::Unanswered)
            if ran_here =>
        {
            told
        }
        _ => again,
    }
}

/// What `asks` says of whose a connection is, asked off the workers of the runtime: unanswered where
/// it panicked, so that a question that failed lets nobody through as the person.
async fn asked_of_the_system(asks: impl FnOnce() -> holder::Told + Send + 'static) -> holder::Told {
    tokio::task::spawn_blocking(asks)
        .await
        .unwrap_or(holder::Whose::Untold(holder::Untold::Unanswered).into())
}

/// The answer to one request ([`unproven`]), with the proof of its nonce under `proof` where the
/// request had one well-formed nonce (`hive_api::contract::proof`). Every answer of the handler
/// passes here, whatever it is: the refusal of the door, a whole answer, a file of the web UI, a
/// page of a list, the first answer of a stream, the answer to a stop, and the `500` that stands
/// for an answer that the transport cannot write. So no answer goes without its proof, and none
/// carries two.
async fn answer<S>(
    hub: &Arc<Mutex<Hub<S>>>,
    proof: &ProofKey,
    stop: &Stop,
    before: &Before,
    ruled: Ruling,
    request: axum::extract::Request,
) -> Response
where
    S: OwnReader + Send + 'static,
    S::Reader: Reader + Send + Sync + 'static,
{
    // The headers as the door and the hub read them (`Owned`): one that is no text is none.
    let headers: Vec<(&str, &str)> = request
        .headers()
        .iter()
        .filter_map(|(name, value)| Some((name.as_str(), value.to_str().ok()?)))
        .collect();
    let proven = proven_by(proof, &headers);
    let mut answered = unproven(hub, stop, before, ruled, request).await;
    answered.headers_mut().extend(proven);
    answered
}

/// The header that proves the answer to a request with `headers` under `proof`, where the request
/// had one well-formed nonce.
fn proven_by(proof: &ProofKey, headers: &[(&str, &str)]) -> Option<(HeaderName, HeaderValue)> {
    let (name, value) = proof_header(proof, headers)?;
    Some((
        HeaderName::from_bytes(name.as_bytes()).ok()?,
        HeaderValue::from_str(&value).ok()?,
    ))
}

/// The body of a request with `headers`, or `most` bytes and one where it is longer or does not come
/// whole: a body whose length says so is not read.
async fn read_body(headers: &HeaderMap, body: Body, most: usize) -> Vec<u8> {
    let declared = headers
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|text| text.parse::<u64>().ok());
    let over = || vec![0; most + 1];
    if declared.is_some_and(|length| length > most as u64) {
        return over();
    }
    axum::body::to_bytes(body, most)
        .await
        .map_or_else(|_| over(), |read| read.to_vec())
}

/// What the door says of a request that it lets pass.
#[derive(Clone, Copy, Default)]
struct Admitted {
    /// Whether its connection is closed after its answer.
    closes: bool,
    /// Whether the system is asked whose it is: it is for what only the person does or reads
    /// (`Hub::for_the_person`), or its answer depends on who sent it (`Hub::asks_sender`).
    asks_whose: bool,
    /// Whether it is served by no less than every hook that the spool holds
    /// (`Hub::comes_after_the_spool`).
    needs_every_hook: bool,
}

/// The answer to one request without its proof, which [`answer`] adds: the refusal of the door, or
/// the answer of the hub to the request with its body, once the jobs of the hooks of the spool that
/// `before` hands ahead of it ended where the request is a hook that ends a turn or a session (the
/// module doc, The serving).
async fn unproven<S>(
    hub: &Arc<Mutex<Hub<S>>>,
    stop: &Stop,
    before: &Before,
    ruled: Ruling,
    request: axum::extract::Request,
) -> Response
where
    S: OwnReader + Send + 'static,
    S::Reader: Reader + Send + Sync + 'static,
{
    // The time of an answer of the rules counts from here: the door, the body and the wait for the
    // lock of the hub are in it, as they are in the wait of the shim.
    let since = Since {
        at: ruled.clock.now(),
        most: ruled.most,
    };
    let pace = request
        .extensions()
        .get::<ConnectInfo<Pace>>()
        .map_or_else(Pace::default, |ConnectInfo(pace)| pace.clone());
    let accepted = connection(&request);
    // The head came whole, so its deadline ends here, before the door waits for the hub.
    pace.begin(Phase::Door);
    let (head, body) = request.into_parts();
    let owned = Arc::new(Owned {
        method: head.method.as_str().to_owned(),
        path: head.uri.path().to_owned(),
        query: head.uri.query().unwrap_or("").to_owned(),
        headers: head
            .headers
            .iter()
            .filter_map(|(name, value)| {
                Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned()))
            })
            .collect(),
    });
    let own = Own::of(&owned.path);
    // A page passes on to the hub where a page is served after the door's refusal
    // (`ui::served_after`), and the hub judges it again.
    let page = matches!(own, Some(Own::Page { .. }));
    let most = body_most(own.as_ref());
    // A stop with the token of `api.json` passes the door of the stop and is answered there,
    // without the lock of the hub, which a call under way may hold for minutes (the module doc,
    // The stop). Any other request on its path is asked of the hub, as every other request is.
    let stopped = stop
        .door
        .as_ref()
        .filter(|_| matches!(own, Some(Own::Stop)))
        .and_then(|door| {
            let headers = owned.headers();
            door.serve(&Request {
                method: &owned.method,
                path: &owned.path,
                query: &owned.query,
                headers: &headers,
                body: &[],
            })
        });
    // A hook with a key of the hooks passes a door of its own and is served by a task of its own (the
    // module doc, The serving). Nothing was awaited before it, so the task stands before the end of
    // the client can end this request.
    let by_key = stop.hooks.as_ref().filter(|door| {
        door.admits(&Asked {
            method: &owned.method,
            path: &owned.path,
            headers: &owned.headers(),
        })
    });
    if let Some(door) = by_key {
        let parts = (head.headers, body);
        return hook_of_the_key(hub, (door, &stop.places), pace, (owned, ruled), parts).await;
    }
    let (asked, asking) = (Arc::clone(&owned), Arc::clone(&owned));
    // The door asks for the projections only for a hook with the previous key of the hooks, and for a command on an
    // item of the inbox.
    let needs = move |hub: &Hub<S>| {
        hub.door_needs_projections(&Asked {
            method: &asking.method,
            path: &asking.path,
            headers: &asking.headers(),
        })
    };
    let door = on_the_hub_where(hub, needs, move |hub| {
        let headers = asked.headers();
        let asked = Asked {
            method: &asked.method,
            path: &asked.path,
            headers: &headers,
        };
        // The route that takes a code passed the door with no credential, and keeps its connection
        // no more than a refusal does (the module doc, The serving). A hook that the key of the
        // hooks admits after the door keeps it, as one with a credential (`hook_key.rs`).
        let kept = Admitted::default();
        match admit(hub.door(), &asked) {
            Ok(passed) => {
                let asks_whose = hub.for_the_person(&passed) || hub.asks_its_sender(&passed);
                let needs_every_hook = hub.comes_after_the_spool(&passed);
                Ok(Admitted {
                    closes: matches!(passed.reach(), Reached::Code { .. }),
                    asks_whose,
                    needs_every_hook,
                })
            }
            Err(ErrorCode::TokenRefused)
                if hub
                    .admits_by_key(asked.method, asked.path, asked.headers)
                    .is_some() =>
            {
                Ok(kept)
            }
            Err(code) if page && ui::served_after(code, &asked) => Ok(kept),
            Err(code) => Err(code),
        }
    });
    // The door of the stop passed it as the door of the hub passes a stop: it keeps its connection
    // until its answer, which closes it.
    let admitted = if stopped.is_some() {
        Some(Ok(Admitted::default()))
    } else {
        door.await
    };
    let Admitted {
        closes,
        asks_whose,
        needs_every_hook,
    } = match admitted {
        Some(Ok(admitted)) => admitted,
        Some(Err(code)) => {
            pace.begin(Phase::Answer);
            return response(server::refuse(code), true);
        }
        None => {
            pace.begin(Phase::Answer);
            return response(server::refuse(ErrorCode::Internal), true);
        }
    };
    pace.begin(Phase::Body);
    let body = read_body(&head.headers, body, most).await;
    let answering = pace.begin(Phase::Answer);
    // A read of the API comes after every hook that the spool holds, and so do a command that starts a
    // session or sets a budget, a confirmation of the standing rules, the turn of steer on and a request to a route that asks who
    // sent it, which are served by no less. The drain hands the hooks to the hub ahead of them within the budget
    // of a read (the module doc, The serving). The handing runs as a task of its own, which the request awaits,
    // as the handing ahead of a hook does.
    if let Some(before) = before
        .as_ref()
        .filter(|_| needs_every_hook || reads(own.as_ref(), &owned.method))
    {
        let within = (Deadline::after(READ_BUDGET), Deadline::after(READ_BUDGET));
        let handing = tokio::runtime::Handle::current().spawn(after_every_hook(
            Arc::clone(hub),
            Arc::clone(before),
            within,
        ));
        let holds_all = handing.await.unwrap_or(false);
        if needs_every_hook && !holds_all {
            let says = "The daemon did not take every hook yet that waits in its spool, so it does not know every session that runs, and one of those may have sent this. Nothing was done. Ask again in a moment. Where it says so each time, it cannot read the folder spool of Hive's home: the log of the daemon says why.";
            let problem = Problem::new(ErrorCode::Busy, says);
            return response(server::problem(&problem, &[]), closes);
        }
    }
    // What only the person does or reads is never for the processes of a session, which the system is
    // asked of outside the lock of the hub (`inbox/sender.rs`), and a route may ask who sent it. The
    // door told both by the route.
    let mut sender = UNASKED.clone();
    if asks_whose {
        sender = match sent_by(hub, &owned, &body, accepted.clone()).await {
            Ok(sender) => sender,
            Err(refused) => return response(refused, closes),
        };
    }
    // A hook that ends a turn or a session, or takes one up again, comes after the hooks of the
    // spool of its session from before it, which the drain hands to the hub ahead of it within the
    // budget of the hook (the module doc, The serving).
    let ending = before
        .as_ref()
        .zip(ends(own.as_ref(), &owned.headers(), &body))
        .map(|(before, end)| (Arc::clone(before), end));
    let hands = ending.is_some();
    let serving = served(
        Arc::clone(hub),
        Arc::clone(&owned),
        body,
        ending,
        (ruled, since),
        (sender, accepted),
    );
    // The handing ahead of such a hook and its serving run as a task of their own, which the
    // request awaits: a client that goes ends the request and not the task, so what was handed
    // ahead of it is answered, settled and taken out of flight once, whenever the client went.
    let handed = if let Some(stopped) = stopped {
        Some(Handed::Served(Box::new(stopped)))
    } else if hands {
        tokio::runtime::Handle::current()
            .spawn(serving)
            .await
            .ok()
            .flatten()
    } else {
        serving.await
    };
    let answered = match handed {
        Some(Handed::Answering(task)) => match task.await {
            Ok(Some(answer)) => response(answer, closes),
            Ok(None) | Err(_) => response(server::refuse(ErrorCode::Internal), true),
        },
        Some(Handed::Served(served)) => match *served {
            Served::Whole(answer) => response(answer, closes),
            Served::Stop(answer) => {
                // The stop begins once the answer is handed on: the grace of the stop lets it be
                // written (the module doc, The stop).
                if (200..300).contains(&answer.status) {
                    stop.asked.notify_one();
                }
                response(answer, true)
            }
            Served::Asset(asset) => from_binary(asset),
            Served::List(listing) => match listed(hub, listing).await {
                Some(answer) => response(answer, closes),
                None => response(server::refuse(ErrorCode::Internal), true),
            },
            // The work of a served resource runs with no lock held, and a stream that it gives takes
            // a place of its own, or is busy (`live.rs`, Beside the lock).
            Served::Aside(aside, room) => match room.run(aside).await {
                Ran::Gave(Beside::Stream(frames)) => match room.view(frames) {
                    Some(relay) => return live::response(relay),
                    None => response(server::refuse(ErrorCode::Busy), closes),
                },
                ran => beside(ran, closes),
            },
            Served::Reading(reading, room) => {
                beside(read_in_steps(hub, reading, &room).await, closes)
            }
            Served::Stream(stream) => {
                // A stream takes a place of its own, or is busy, and then a reader of its own
                // (the module doc of `live.rs`). It is no whole answer, and its connection does
                // not go idle while it runs. The place and the watch are taken under the lock of
                // the hub, and the reader is waited for outside it, as the job of a hook is.
                let taken = match on_the_hub(hub, |hub| {
                    let place = hub.place()?;
                    Some((place, hub.watch(), hub.open_reader()))
                })
                .await
                {
                    Some(Some((place, watch, opening))) => {
                        let reader = match opening {
                            Ok(opening) => opening.opened().await,
                            Err(not) => Err(not),
                        };
                        Some(Some((place, watch, reader)))
                    }
                    Some(None) => Some(None),
                    None => None,
                };
                return match taken {
                    Some(Some((place, watch, Ok(reader)))) => {
                        let feed = Arc::new(Feeding::new(Arc::clone(hub), reader));
                        live::response(Live::new(stream, feed, watch, place))
                    }
                    Some(Some((place, _, Err(not)))) => {
                        // A reader that does not open gives its place back before the answer.
                        drop(place);
                        let code = match not {
                            NotWritten::Busy(_) => ErrorCode::Busy,
                            NotWritten::Store(_) | NotWritten::Lost => ErrorCode::Internal,
                        };
                        response(server::refuse(code), closes)
                    }
                    Some(None) => response(server::refuse(ErrorCode::Busy), closes),
                    None => response(server::refuse(ErrorCode::Internal), true),
                };
            }
            // The call on the hub turns every job that it hands over into the task that waits for
            // it, so none comes back here.
            Served::Waits(_) | Served::Telemetry(_) | Served::Working(_) | Served::Behind(..) => {
                response(server::refuse(ErrorCode::Internal), true)
            }
        },
        // A call on the hub that panicked gave nothing.
        None => response(server::refuse(ErrorCode::Internal), true),
    };
    // A whole answer leaves its connection idle, under the bound of an idle connection (the module
    // doc, The serving).
    pace.idle_after(answering);
    answered
}

/// The answer to a request whose work found no place, or whose time did not come soon. Nothing of it was done.
fn too_much() -> Answer {
    let says = "The daemon takes no more work of this kind now. Ask again in a moment.";
    server::problem(&Problem::new(ErrorCode::Busy, says), &[])
}

/// The answer to a command that found no place behind the same command, or waited its time for it. It says
/// nothing of what the first does, which may stand once its work ends.
fn still_under_way() -> Answer {
    let says = "The same command is still under way, and what it does may stand yet. Send it again with the same id for its answer.";
    server::problem(&Problem::new(ErrorCode::Busy, says), &[])
}

/// The answer to a request whose work beside the lock gives no stream.
fn beside(ran: Ran, closes: bool) -> Response {
    match ran {
        Ran::Gave(Beside::Whole(answer)) => response(answer, closes),
        Ran::Busy => response(too_much(), closes),
        Ran::Gave(Beside::Stream(_)) | Ran::Panicked => {
            response(server::refuse(ErrorCode::Internal), true)
        }
    }
}

/// Has the writer of the store read the bodies that `reading` needs, step by step, each waited for
/// outside the lock of the hub (`served.rs`, A read of bodies), and then makes the answer: what became
/// of it, or the answer of a read of which a step was not taken. It holds one place in `room` from
/// before its first step on, and takes a turn there for each. Dropped between two steps, it hands no
/// further one, and dropped in a step it keeps the turn until the writer is done with that one.
async fn read_in_steps<S>(
    hub: &Arc<Mutex<Hub<S>>>,
    mut reading: Box<dyn Reading>,
    room: &live::Room,
) -> Ran
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let Some(place) = room.work_place() else {
        return Ran::Busy;
    };
    loop {
        let Some(turn) = room.turn().await else {
            return Ran::Busy;
        };
        let hub = Arc::clone(hub);
        let step = tokio::spawn(async move {
            let _turn = turn;
            let handed = on_the_hub_alone(&hub, move |hub| hub.read_on(reading)).await;
            match handed.unwrap_or(Err(NotWritten::Lost)) {
                Ok(waiting) => waiting.kept().await.read(),
                Err(not) => Err(not),
            }
        });
        let more;
        (reading, more) = match step.await.unwrap_or(Err(NotWritten::Lost)) {
            Ok(read) => read,
            Err(not) => return Ran::Gave(Beside::Whole(not_written(&not))),
        };
        if !more {
            let answer = Aside::new(move || Beside::Whole(reading.answer()));
            return room.run_in(place, answer).await;
        }
    }
}

/// The answer to a hook that passed the door of the hooks of the key (the module doc, The serving).
/// Its body is read, its place taken and its job handed over by a task of its own, which this awaits:
/// a client that goes ends this and not the task. A body that does not come whole ends it with
/// nothing taken.
async fn hook_of_the_key<S>(
    hub: &Arc<Mutex<Hub<S>>>,
    (door, places): (&DoorOfHooks, &Places),
    pace: Pace,
    (owned, ruled): (Arc<Owned>, Ruling),
    (headers, body): (HeaderMap, Body),
) -> Response
where
    S: OwnReader + Send + 'static,
    S::Reader: Reader + Send + Sync + 'static,
{
    pace.begin(Phase::Body);
    let most = ruled.most;
    let (hub, door, places, pacing) = (Arc::clone(hub), door.clone(), places.clone(), pace.clone());
    let under_way = Arc::clone(&places.tasks).try_read_owned();
    let task = tokio::runtime::Handle::current().spawn(async move {
        let _under_way = under_way;
        let body = whole_body(&headers, body, HOOK_MOST).await;
        let answering = pacing.begin(Phase::Answer);
        let Some(body) = body else {
            return (answering, None);
        };
        let Some(mut place) = places.take(body.len(), || door.now()) else {
            let busy = Served::Whole(server::refuse(ErrorCode::Busy));
            return (answering, Some(Handed::Served(Box::new(busy))));
        };
        place.comes().await;
        let since = Since {
            at: place.came,
            most,
        };
        (
            answering,
            served(
                hub,
                owned,
                body,
                None,
                (ruled, since),
                (UNASKED.clone(), None),
            )
            .await,
        )
    });
    let Ok((answering, handed)) = task.await else {
        return response(server::refuse(ErrorCode::Internal), true);
    };
    let answer = match handed {
        Some(Handed::Answering(task)) => task.await.ok().flatten(),
        Some(Handed::Served(served)) => match *served {
            Served::Whole(answer) => Some(answer),
            _ => None,
        },
        None => None,
    };
    // The hub judges the key again, and a refusal closes the connection, as one at the door does.
    let answered = match answer {
        Some(answer) => {
            let closes = answer.status == 401;
            response(answer, closes)
        }
        None => response(server::refuse(ErrorCode::Internal), true),
    };
    pace.idle_after(answering);
    answered
}

/// The body of a hook as [`read_body`] reads it, or `None` where its length was named and it did not
/// come whole: its client went, or its deadline passed.
async fn whole_body(headers: &HeaderMap, body: Body, most: usize) -> Option<Vec<u8>> {
    let read = read_body(headers, body, most).await;
    let named = headers
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok()?.parse::<u64>().ok());
    // A body of a length within the bound that reads as one past it broke off.
    let broke = named.is_some_and(|length| length <= most as u64) && read.len() > most;
    (!broke).then_some(read)
}

/// The answer that sends a file of the web UI from the binary, without a copy of its bytes.
/// [`answer`] adds the proof.
fn from_binary(asset: &'static ui::Asset) -> Response {
    let mut built = Response::builder().status(StatusCode::OK);
    for (name, value) in ui::headers_of(asset) {
        built = built.header(name, value);
    }
    built.body(Body::from(asset.bytes)).unwrap_or_else(|_| {
        let mut failed = Response::new(Body::empty());
        *failed.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
        failed
    })
}

/// The listener of the daemon: every connection that it takes sends without delay, is paced
/// ([`Paced`]), and is counted against [`CONNECTIONS_MOST`].
struct Listening {
    /// The listener, there until the drop takes it.
    listener: Option<tokio::net::TcpListener>,
    /// The one that listens on it next, to which the drop sends the listener.
    next: Option<Next>,
    bounds: Bounds,
    connections: Arc<Connections>,
}

impl Listener for Listening {
    type Io = Paced;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Paced, SocketAddr) {
        loop {
            let Some(listener) = &mut self.listener else {
                return core::future::pending().await;
            };
            let accepted = <tokio::net::TcpListener as Listener>::accept(listener);
            let (stream, address) = match &mut self.next {
                None => accepted.await,
                Some(next) => tokio::select! {
                    biased;
                    _ = &mut next.rests => return core::future::pending().await,
                    accepted = accepted => accepted,
                },
            };
            // It sends without delay, or with it where the system refuses that (the module doc,
            // The serving).
            let _ = stream.set_nodelay(true);
            // A connection for which no room is made is closed at once, unread.
            if let Some(slot) = self.connections.take() {
                // Its two ends, which tell which process holds it (the module doc, The serving).
                if let Ok(daemon) = stream.local_addr() {
                    let _ = slot.connection.set(Connection {
                        daemon,
                        client: address,
                    });
                }
                return (
                    Paced::new(stream, self.bounds, Arc::clone(&self.connections), slot),
                    address,
                );
            }
        }
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener
            .as_ref()
            .ok_or_else(|| io::Error::other("the listener is gone"))?
            .local_addr()
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        if let (Some(next), Some(listener)) = (self.next.take(), self.listener.take()) {
            let _ = next.back.send(listener);
        }
    }
}

/// The connections that the daemon serves, at most [`CONNECTIONS_MOST`] (the module doc, The
/// serving).
#[derive(Default)]
struct Connections {
    /// A slot for each connection that is served.
    held: Mutex<Vec<Weak<Slot>>>,
    /// The last order in which a connection went idle.
    order: AtomicU64,
    /// Whether the serving stops: a connection that idles is then closed at once ([`Paced`]).
    stops: AtomicBool,
}

impl Connections {
    /// The slot of a new connection. Past [`CONNECTIONS_MOST`] the connection that went idle first
    /// of those that idle is closed to make room, and where none idles there is no room: `None`.
    fn take(&self) -> Option<Arc<Slot>> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let served = |slot: &Weak<Slot>| slot.upgrade().is_some_and(|slot| !slot.is_closed());
        held.retain(served);
        if held.len() >= CONNECTIONS_MOST {
            let idlest = held
                .iter()
                .filter_map(Weak::upgrade)
                .filter_map(|slot| Some((slot.idle_since()?, slot)))
                .min_by_key(|(since, _)| *since)?;
            idlest.1.close();
            held.retain(served);
        }
        let slot = Arc::new(Slot::default());
        held.push(Arc::downgrade(&slot));
        Some(slot)
    }

    /// Whether a connection stands on which no request came yet: no phase was begun on it.
    fn awaits_a_first(&self) -> bool {
        self.held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter_map(Weak::upgrade)
            .any(|slot| !slot.is_closed() && slot.pace.load(Ordering::SeqCst) == 0)
    }

    /// Begins the stop of the serving. The transport, told next, ends each connection on which no
    /// byte of a request came since its last answer, and [`Paced::closes_at_once`] closes it. The
    /// transport judges that, and not this call, so no request that it read goes unanswered.
    fn stop(&self) {
        self.stops.store(true, Ordering::SeqCst);
    }

    /// The order of a connection that goes idle now: later than every order given before.
    fn next(&self) -> u64 {
        self.order.fetch_add(1, Ordering::SeqCst).wrapping_add(1)
    }
}

/// What the listener and the handler know of one connection: its phase, whether it idles, and
/// since when in the order of going idle, and whether it was closed to make room.
#[derive(Default, Debug)]
struct Slot {
    /// The count of the phases begun on it, times eight, and the phase ([`Pace`]).
    pace: AtomicU64,
    /// The order in which it went idle, or 0 while it is not idle.
    idle: AtomicU64,
    /// Whether it was closed to make room.
    closed: AtomicBool,
    /// The waker of its last read, which a close and the beginning of the idle phase wake.
    waker: Mutex<Option<Waker>>,
    /// Its two ends, which the listener sets as it takes it, and none where the system did not name
    /// the daemon's.
    connection: OnceLock<Connection>,
    /// The socket of the daemon's end while the connection is open, which [`Accepted::stands`]
    /// looks at under this lock, and which the drop of the connection takes away under it before
    /// it closes the socket (the module doc, The serving).
    socket: Mutex<Option<Raw>>,
    /// How often whose it is was asked of the system, each time with one look at the daemon's own end.
    #[cfg(test)]
    looks: AtomicU64,
}

/// The socket of a connection, as the system names it.
#[cfg(unix)]
type Raw = std::os::fd::RawFd;

/// The socket of a connection, as the system names it.
#[cfg(windows)]
type Raw = std::os::windows::io::RawSocket;

/// The socket of `stream`, as the system names it.
fn raw(stream: &tokio::net::TcpStream) -> Raw {
    #[cfg(unix)]
    let raw = std::os::fd::AsRawFd::as_raw_fd(stream);
    #[cfg(windows)]
    let raw = std::os::windows::io::AsRawSocket::as_raw_socket(stream);
    raw
}

impl Slot {
    /// The order in which it went idle, where it idles.
    fn idle_since(&self) -> Option<u64> {
        Some(self.idle.load(Ordering::SeqCst)).filter(|since| *since != 0)
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Closes it: its next read ends the connection.
    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.wake();
    }

    /// Wakes its last read, so that the reader looks at the connection again.
    fn wake(&self) {
        let waker = self
            .waker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    /// Keeps the waker of a read, which [`Slot::wake`] wakes.
    fn wake_on_close(&self, cx: &Context<'_>) {
        let mut waker = self.waker.lock().unwrap_or_else(PoisonError::into_inner);
        if !waker
            .as_ref()
            .is_some_and(|kept| kept.will_wake(cx.waker()))
        {
            *waker = Some(cx.waker().clone());
        }
    }
}

/// What a connection waits for, and so which deadline runs (the module doc, The serving).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    /// The head of a request, within [`Bounds::head`].
    Head,
    /// The door, which judges a head that came whole and may wait for the lock of the hub, under no
    /// deadline: the client has sent what it was to send, and the wait is the daemon's.
    Door,
    /// The body of a request whose head passed the door, within [`Bounds::body`].
    Body,
    /// The answer, under no deadline but that of each write ([`Bounds::write`]), up to the first
    /// byte of the next request.
    Answer,
    /// A whole answer was given: the connection idles within [`Bounds::idle`] until the first byte
    /// of the next request.
    Idle,
}

/// The phase of one connection, which the handler of its requests begins and its reader follows:
/// the count of the phases begun on it, times eight, and the phase. A deadline runs anew from each
/// beginning, of the phase that was among them. It is kept in the slot of the connection.
#[derive(Clone, Default, Debug)]
struct Pace(Arc<Slot>);

/// The value of a [`Pace`] that follows `was` with the beginning of `phase`.
fn next_pace(was: u64, phase: Phase) -> u64 {
    let code = match phase {
        Phase::Head => 0,
        Phase::Body => 1,
        Phase::Answer => 2,
        Phase::Idle => 3,
        Phase::Door => 4,
    };
    ((was >> 3).wrapping_add(1) << 3) | code
}

impl Pace {
    /// Begins `phase`, and gives the value of the pace that it set.
    fn begin(&self, phase: Phase) -> u64 {
        let mut was = self.0.pace.load(Ordering::SeqCst);
        loop {
            let next = next_pace(was, phase);
            match self
                .0
                .pace
                .compare_exchange_weak(was, next, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => return next,
                Err(now) => was = now,
            }
        }
    }

    /// Begins the idle phase where the phase is still the answer that `answering` began, and no
    /// byte of a next request came meanwhile. The read of the connection, which may wait under no
    /// deadline since the answer began, is woken to set the deadline of the idle phase.
    fn idle_after(&self, answering: u64) {
        let idle = self.0.pace.compare_exchange(
            answering,
            next_pace(answering, Phase::Idle),
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
        if idle.is_ok() {
            self.0.wake();
        }
    }

    /// The phase begun last, with the count of phases begun.
    fn now(&self) -> u64 {
        self.0.pace.load(Ordering::SeqCst)
    }

    /// The connection as the handler finds it, where the listener set its two ends.
    fn accepted(&self) -> Option<Accepted> {
        Some(Accepted {
            connection: *self.0.connection.get()?,
            slot: Arc::clone(&self.0),
        })
    }
}

/// A connection that the listener of the daemon took, as the handler of a request on it finds it
/// ([`connection`]): its two ends, and a look at the daemon's own end (the module doc, The
/// serving).
#[derive(Clone, Debug)]
pub struct Accepted {
    connection: Connection,
    slot: Arc<Slot>,
}

impl OwnEnd for Accepted {
    fn connection(&self) -> Connection {
        self.connection
    }

    /// Whether the socket of the daemon's end is open and stands, connected to the client's end
    /// that the listener took (`holder::stands`).
    #[allow(
        unsafe_code,
        reason = "the socket of the connection is looked at where the connection owns it, which the standard library does not give"
    )]
    fn stands(&self) -> bool {
        #[cfg(test)]
        self.slot.looks.fetch_add(1, Ordering::SeqCst);
        let socket = self
            .slot
            .socket
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(raw) = *socket else {
            return false;
        };
        // SAFETY: the socket is the connection's, and open while this lock is held: the drop of
        // the connection takes it away under the lock before it closes it. The stream that names
        // it here is never dropped, so it closes nothing, and its one call reads the other end.
        #[cfg(unix)]
        let stream = core::mem::ManuallyDrop::new(unsafe {
            <std::net::TcpStream as std::os::fd::FromRawFd>::from_raw_fd(raw)
        });
        // SAFETY: as on the systems of the family of Unix.
        #[cfg(windows)]
        let stream = core::mem::ManuallyDrop::new(unsafe {
            <std::net::TcpStream as std::os::windows::io::FromRawSocket>::from_raw_socket(raw)
        });
        let stands = holder::stands(&stream, self.connection.client);
        drop(socket);
        stands
    }
}

/// The connection on which `request` came, where the listener of the daemon took it and the
/// system named both of its ends: what `holder::whose` reads to tell whose the request is (the
/// module doc, The serving).
pub fn connection(request: &axum::extract::Request) -> Option<Accepted> {
    request
        .extensions()
        .get::<ConnectInfo<Pace>>()
        .and_then(|ConnectInfo(pace)| pace.accepted())
}

/// The phase of a value of [`Pace::now`].
fn phase(now: u64) -> Phase {
    match now & 7 {
        0 => Phase::Head,
        1 => Phase::Body,
        2 => Phase::Answer,
        3 => Phase::Idle,
        _ => Phase::Door,
    }
}

impl Connected<IncomingStream<'_, Listening>> for Pace {
    fn connect_info(stream: IncomingStream<'_, Listening>) -> Self {
        stream.io().pace.clone()
    }
}

/// One connection of the daemon: read under the deadline of its phase, written under the deadline
/// of a write, and closed in stages (the module doc, The serving).
struct Paced {
    stream: tokio::net::TcpStream,
    pace: Pace,
    bounds: Bounds,
    /// The connections of the daemon, among which the slot of this one is held.
    connections: Arc<Connections>,
    /// The value of [`Pace::now`] for which `deadline` was set.
    set_for: u64,
    /// The deadline of a head, of a body or of an idle connection, and none while an answer is
    /// under way.
    deadline: Option<Deadline>,
    /// The deadline of a write that waits for its client to take bytes, from the moment it began to
    /// wait.
    writing: Option<Deadline>,
    /// Whether a deadline passed. The connection is then neither read nor written, and its drop
    /// closes it unanswered.
    passed: bool,
    /// The close in stages, once it began: the bytes that it dropped, and its deadline.
    closing: Option<(usize, Deadline)>,
    /// The end of what the client sends, or the error of its read, which is told at the next read.
    ended: Option<io::Result<()>>,
}

impl Paced {
    /// A connection that the listener took: its first head begins at once.
    fn new(
        stream: tokio::net::TcpStream,
        bounds: Bounds,
        connections: Arc<Connections>,
        slot: Arc<Slot>,
    ) -> Self {
        *slot.socket.lock().unwrap_or_else(PoisonError::into_inner) = Some(raw(&stream));
        let pace = Pace(slot);
        Self {
            stream,
            set_for: pace.now(),
            pace,
            bounds,
            connections,
            deadline: Some(Deadline::after(bounds.head)),
            writing: None,
            passed: false,
            closing: None,
            ended: None,
        }
    }

    /// Whether the deadline of the phase has passed. A phase that began since the last look sets
    /// its deadline first, and its place among the idle connections. Until the deadline passes, the
    /// waker of `cx` is woken when it does.
    fn overdue(&mut self, cx: &mut Context<'_>) -> bool {
        let now = self.pace.now();
        if now != self.set_for {
            self.set_for = now;
            let idle = phase(now) == Phase::Idle;
            self.deadline = match phase(now) {
                Phase::Head => Some(Deadline::after(self.bounds.head)),
                Phase::Body => Some(Deadline::after(self.bounds.body)),
                Phase::Door | Phase::Answer => None,
                Phase::Idle => Some(Deadline::after(self.bounds.idle)),
            };
            let since = if idle { self.connections.next() } else { 0 };
            self.pace.0.idle.store(since, Ordering::SeqCst);
        }
        if let Some(deadline) = &mut self.deadline {
            self.passed |= deadline.passed(cx);
        }
        self.passed
    }

    /// A write that the stream polled, under the deadline of a write ([`Bounds::write`]): one that
    /// waits runs it from the moment it began to wait, and one that moves ends it.
    fn written<T>(
        &mut self,
        cx: &mut Context<'_>,
        polled: Poll<io::Result<T>>,
    ) -> Poll<io::Result<T>> {
        if polled.is_ready() {
            self.writing = None;
            return polled;
        }
        let bound = self.bounds.write;
        if self
            .writing
            .get_or_insert_with(|| Deadline::after(bound))
            .passed(cx)
        {
            self.passed = true;
            return Poll::Ready(Err(overdue()));
        }
        Poll::Pending
    }

    /// Whether the connection is neither read nor written any more: a deadline passed, or it was
    /// closed to make room.
    fn ended(&self) -> bool {
        self.passed || self.pace.0.is_closed()
    }

    /// Whether a close of the connection leaves the stages out: it [`Paced::ended`], or it idles as
    /// the serving stops, so that no answer is on its way that a reset could lose.
    ///
    /// It goes by the place among the idle connections, which the read after an answer gives, and
    /// not by the phase. [`Phase::Idle`] also begins after a body past its bound, which is answered
    /// unread: its client may still send, and a reset would lose the answer. The transport reads
    /// no more on such a connection, so it never has that place, and is closed in stages.
    fn closes_at_once(&self) -> bool {
        self.ended()
            || (self.connections.stops.load(Ordering::SeqCst) && self.pace.0.idle_since().is_some())
    }

    /// Closes the connection in stages (RFC 9112, 9.6): it stops writing, then reads on and drops
    /// what comes until the client closes, [`DRAIN_MOST`] bytes came, or [`Bounds::drain`] passed.
    /// Its drop closes the connection then.
    fn close_in_stages(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if self.closing.is_none() {
            match Pin::new(&mut self.stream).poll_shutdown(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Err(_)) => return Poll::Ready(Ok(())),
                Poll::Ready(Ok(())) => {}
            }
            self.closing = Some((0, Deadline::after(self.bounds.drain)));
        }
        let Some((dropped, deadline)) = &mut self.closing else {
            return Poll::Ready(Ok(()));
        };
        let mut scratch = [0_u8; 4096];
        while *dropped < DRAIN_MOST && !deadline.passed(cx) {
            let mut read = ReadBuf::new(&mut scratch);
            match Pin::new(&mut self.stream).poll_read(cx, &mut read) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Ok(())) if !read.filled().is_empty() => {
                    *dropped += read.filled().len();
                }
                // The client closed, or the connection failed.
                Poll::Ready(_) => break,
            }
        }
        Poll::Ready(Ok(()))
    }
}

impl Drop for Paced {
    /// Takes the socket away from the slot, under the lock of a look at it, before the socket
    /// closes, so that no look outlives it (the module doc, The serving).
    fn drop(&mut self) {
        self.pace
            .0
            .socket
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }
}

/// The error of a read or a write on a connection whose deadline passed.
fn overdue() -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        "the request did not come within the deadline of the daemon",
    )
}

impl AsyncRead for Paced {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let paced = self.get_mut();
        // The waker is kept before the look, so that a close between the two wakes this read.
        paced.pace.0.wake_on_close(cx);
        if paced.pace.0.is_closed() {
            // A connection closed to make room ends as a client that closed ends.
            return Poll::Ready(Ok(()));
        }
        if paced.overdue(cx) {
            return Poll::Ready(Err(overdue()));
        }
        if let Some(ended) = paced.ended.take() {
            return Poll::Ready(ended);
        }
        let before = buf.filled().len();
        let read = Pin::new(&mut paced.stream).poll_read(cx, buf);
        // The transport reads on after the last byte of a request before it calls the handler, and
        // drops the request where it finds the end of the client. So that end is told a turn later,
        // when the handler was polled once and the task of a hook of the key stands.
        if let Poll::Ready(ended) = read {
            if ended.is_err() || (buf.filled().len() == before && buf.remaining() > 0) {
                paced.ended = Some(ended);
                cx.waker().wake_by_ref();
                return Poll::Pending;
            }
            if buf.filled().len() > before
                && matches!(phase(paced.pace.now()), Phase::Answer | Phase::Idle)
            {
                // The first byte after an answer begins the head of the next request.
                paced.pace.begin(Phase::Head);
                paced.overdue(cx);
            }
            return Poll::Ready(ended);
        }
        Poll::Pending
    }
}

impl AsyncWrite for Paced {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let paced = self.get_mut();
        if paced.ended() {
            return Poll::Ready(Err(overdue()));
        }
        let polled = Pin::new(&mut paced.stream).poll_write(cx, buf);
        paced.written(cx, polled)
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let paced = self.get_mut();
        if paced.ended() {
            return Poll::Ready(Err(overdue()));
        }
        let polled = Pin::new(&mut paced.stream).poll_write_vectored(cx, bufs);
        paced.written(cx, polled)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let paced = self.get_mut();
        let polled = Pin::new(&mut paced.stream).poll_flush(cx);
        paced.written(cx, polled)
    }

    /// Closes the connection in stages, or at once where a deadline passed, it was closed to make
    /// room, or it idles as the serving stops.
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let paced = self.get_mut();
        if paced.closes_at_once() {
            return Poll::Ready(Ok(()));
        }
        paced.close_in_stages(cx)
    }
}

/// An answer of the hub as a response of the transport, with `Connection: close` where it
/// `closes` its connection, which the transport then closes after it in stages. One that the
/// transport cannot write is a `500` with no body. [`answer`] adds the proof.
fn response(answer: Answer, closes: bool) -> Response {
    let mut built = Response::builder().status(answer.status);
    let close = closes.then(|| (CONNECTION.as_str(), "close".to_owned()));
    for (name, value) in answer.headers.iter().chain(&close) {
        built = built.header(*name, value);
    }
    built.body(Body::from(answer.body)).unwrap_or_else(|_| {
        let mut failed = Response::new(Body::empty());
        *failed.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
        failed
    })
}

/// Ends when the daemon is to stop (the module doc, The stop), and at the end of the session of the
/// user where `session_ended` tells it (`session.rs`). A way that cannot be listened for stops
/// nothing, and the others still do.
async fn stopped(until_stdin_ends: bool, session_ended: Option<oneshot::Receiver<()>>) {
    let input = async move {
        if until_stdin_ends {
            input_ended().await;
        } else {
            std::future::pending::<()>().await;
        }
    };
    // A window that went without an end of the session drops its sender, which stops nothing.
    let session = async move {
        let told = match session_ended {
            Some(ended) => ended.await.is_ok(),
            None => false,
        };
        if !told {
            std::future::pending::<()>().await;
        }
    };
    tokio::select! {
        Ok(()) = tokio::signal::ctrl_c() => {}
        () = ended_by_the_system() => {}
        () = input => {}
        () = session => {}
    }
}

/// Ends at the signal `TERM`, the usual end of a process, or `HUP`, which the close of its
/// terminal sends.
#[cfg(unix)]
async fn ended_by_the_system() {
    use tokio::signal::unix::{SignalKind, signal};
    let at = |kind: SignalKind| async move {
        match signal(kind) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    tokio::select! {
        () = at(SignalKind::terminate()) => {}
        () = at(SignalKind::hangup()) => {}
    }
}

/// Ends at Ctrl-Break, at the close of the daemon's console, at the logoff of its user and at the
/// shutdown of the system, as the console tells them. Without a listener of these the system ends
/// the process at once, and `api.json` stays behind. A daemon without a console, or one that loads
/// `user32.dll`, hears no logoff or shutdown here, and hears them through its window
/// (`session.rs`).
#[cfg(windows)]
async fn ended_by_the_system() {
    use tokio::signal::windows::{ctrl_break, ctrl_close, ctrl_logoff, ctrl_shutdown};
    // Each listener is a type of its own, with one method `recv` alike.
    macro_rules! at {
        ($listen:expr) => {
            async {
                match $listen {
                    Ok(mut listener) => {
                        listener.recv().await;
                    }
                    Err(_) => std::future::pending::<()>().await,
                }
            }
        };
    }
    tokio::select! {
        () = at!(ctrl_break()) => {}
        () = at!(ctrl_close()) => {}
        () = at!(ctrl_logoff()) => {}
        () = at!(ctrl_shutdown()) => {}
    }
}

/// Never ends: a system with neither signals nor the console of Windows.
#[cfg(not(any(unix, windows)))]
async fn ended_by_the_system() {
    std::future::pending::<()>().await;
}

/// Ends when the standard input of the daemon ends, which a thread of its own reads to its end
/// (the module doc, The stop). Where no thread starts, it never ends.
async fn input_ended() {
    let (ended, end) = oneshot::channel::<()>();
    let watching = std::thread::Builder::new()
        .name("stdin".to_owned())
        .spawn(move || {
            let mut input = io::stdin().lock();
            let mut taken = [0_u8; 1024];
            loop {
                match input.read(&mut taken) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            let _ = ended.send(());
        });
    if watching.is_ok() {
        let _ = end.await;
    } else {
        std::future::pending::<()>().await;
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs;
    use std::net::{Ipv4Addr, Shutdown, TcpStream};
    use std::num::NonZeroUsize;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use hive_adapter::{Adapter, Control, Cx, Declaration, Input, ObserveError, Observed, Tested};
    use hive_api::contract::live::STREAMS_MOST;
    use hive_api::contract::proof::{NONCE, Nonce, PROOF};
    use hive_api::server::stream::{Next, Stream};
    use hive_core::body::BodyRef;
    use hive_core::clock::{SeededEntropy, SimulatedClock};
    use hive_core::event::log::UnlikeIndex;
    use hive_core::id::{NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId, SessionId};
    use hive_core::name::RunName;
    use hive_core::needs::NeedsYouId;
    use hive_core::time::Timestamp;
    use hive_registry::kinds::accounts::Using;
    use hive_registry::kinds::sanitizer::InForce;
    use hive_rules::contract::{Answer as RuleAnswer, Point};
    use hive_store::blobs::clean::Says;
    use hive_store::contract::{
        Appended, BlobError, Blobs, Claim, Counts, Entry, MemoryReader, MemoryStore, Passed,
        Position, Scope, StoreId, Writer,
    };
    use hive_store::ingest::Home;
    use hive_testkit::golden::samples::Sample;
    use hive_testkit::runner::home::Home as TestHome;

    use super::*;
    use crate::cli::client::{Client, read_answer};
    use crate::daemon::diagnostics::QUEUE;
    use crate::daemon::holder::Holders;
    use crate::daemon::home::testing::let_others_write;
    use crate::daemon::hub::testing::{PORT, ReadsFail};
    use crate::daemon::hub::while_a_job_has_them;
    use crate::daemon::keep::Keeper;
    use crate::daemon::keep::testing::Holding;
    use crate::daemon::live::Feed;
    use crate::daemon::lock::LOCK_FILE;
    use crate::daemon::ruled::late::{self, Went};
    use crate::daemon::served::{Flight, Flying as HubJob};
    use crate::daemon::sources::Hand;
    use crate::daemon::stamp::{SEED_BYTES, Stamp};
    use crate::daemon::telemetry::{NotReceived, Received, Receiver, Signal};

    mod aside;
    mod came;
    mod closed_folder;
    mod confirmed;
    #[cfg(unix)]
    mod keyed;
    mod let_go;
    mod new_checkout;
    mod once;
    mod reads;
    mod reindexed;
    mod renewed;
    mod runs_on;
    mod scans;
    mod shut;
    mod steer_off;
    mod turned;
    mod unread;
    mod waited;

    /// The wait of each step of a request of a test, a socket timeout: far past what a step takes.
    const WAIT: Duration = Duration::from_secs(30);

    /// The doors of a hub over `sanitizer`, or of one that has none.
    fn doors(sanitizer: Option<&HomeSanitizer>) -> Doors {
        let says = crate::daemon::through::tests::says(&Diagnostics::new().0);
        Doors::new(
            sanitizer.cloned(),
            says,
            crate::daemon::ruled::LaunchesNow::default(),
        )
    }

    /// The first hook after a start waits until the values are known, and is not read without them.
    #[test]
    fn a_hook_is_read_once_the_values_are_known() {
        use crate::sanitizer::tests::{HANDLE, VALUE, guarding};
        let (sanitizer, ..) = guarding();
        let input = serde_json::json!({ "prompt": VALUE }).to_string();
        let (_, masked) = doors(Some(&sanitizer)).read(input.as_bytes()).into_parts();
        let masked = masked.expect("the value was found").text;
        let expected = serde_json::json!({ "prompt": HANDLE }).to_string();
        assert_eq!(&*masked, expected.as_bytes());
    }

    /// A hook is searched before the hub is asked, as it comes and out of the spool, so a long one holds the
    /// lock of the hub for no other. The doors of the test know a value that the hub does not: a hook that
    /// the hub searched itself would stand in the log as it came.
    #[test]
    fn a_hook_is_searched_before_the_hub_is_asked() {
        use crate::sanitizer::tests::{HANDLE, VALUE, guarding};
        let (sanitizer, ..) = guarding();
        let hook = |session: &str| {
            let input = serde_json::json!({
                "hook_event_name": "SessionStart",
                "session_id": session,
                "source": "startup",
                "cwd": format!("/srv/{VALUE}/{session}"),
            });
            input.to_string()
        };
        let home = TestHome::new("searched-before").expect("a home of the test");
        let started = started(&home);
        let folders = || {
            let hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
            hub.picture_and_waits()
        };
        let ruled = Ruling {
            doors: doors(Some(&sanitizer)).seeing(folders()),
            ..ruling()
        };
        let runtime = runtime_of_the_test();
        let posted = hook_of(&started, &stamp_at(1), hook("posted"));
        let (status, body) = ruled_answer(&runtime, &started, &None, ruled, posted)
            .recv_timeout(WAIT)
            .expect("the hook is answered");
        assert_eq!(status, StatusCode::OK, "{body}");
        spooled_at(&home, &stamp_at(2), &hook("spooled"));
        let drain = Arc::into_inner(drain_of(&home, &started));
        let mut drain = drain.expect("nobody else holds the drain");
        drain.doors = doors(Some(&sanitizer)).seeing(folders());
        drain.pass().expect("a pass of the drain");
        let events = events_of(&started);
        let folders: Vec<&str> = (events.iter())
            .filter_map(|event| event["data"]["folder"].as_str())
            .collect();
        let known = ["posted", "spooled"].map(|session| format!("/srv/[{HANDLE}]/{session}"));
        assert_eq!(folders, known);
    }

    /// A daemon masks by the values that the vault of its home guards, which it read before anything else.
    #[test]
    fn a_daemon_has_the_sanitizer_of_its_home() {
        use crate::sanitizer::tests::{HANDLE, VALUE, guards_the_value};
        let home = TestHome::new("daemon-guard").expect("a home of the test");
        let started = started(&home);
        let guard = (started.hub.lock().unwrap_or_else(PoisonError::into_inner)).guard();
        let guard = guard.expect("the sanitizer of the home");
        assert_eq!(guard.closed(), None);
        guards_the_value(home.folder());
        guard.ready();
        assert_eq!(guard.input(VALUE.as_bytes()), Some(HANDLE.into()));
    }

    /// The first request after a start that can bring a text finds the values known, and so does the one that asks whether the
    /// sanitizer is closed. Any other that only reads does not wait for them, nor does the turn of steer off.
    #[test]
    fn a_request_that_can_bring_a_text_waits_for_the_values() {
        use crate::sanitizer::tests::{VALUE, guarding};
        let asked = |method: &str, path: &str| {
            let (sanitizer, ..) = guarding();
            let asking = Owned {
                method: method.to_owned(),
                path: path.to_owned(),
                query: String::new(),
                headers: Vec::new(),
            };
            let input = serde_json::json!({ "prompt": VALUE }).to_string();
            let read = before_the_lock(&doors(Some(&sanitizer)), &asking, input.as_bytes());
            (read.is_some(), sanitizer.closed().is_none())
        };
        assert_eq!(asked("POST", "/hooks/claude-code"), (true, true));
        assert_eq!(asked("POST", "/statusline/claude-code"), (true, true));
        assert_eq!(asked("POST", "/api/v1/runs"), (false, true));
        assert_eq!(asked("GET", "/v1/installation"), (false, true));
        assert_eq!(asked("GET", "/v1/runs"), (false, false));
        assert_eq!(asked("POST", STEER_OFF), (false, false));
    }

    /// A daemon started in a home of a test, on a simulated clock and seeded randomness. What it
    /// says is dropped and counted, as no thread writes it.
    fn started(home: &TestHome) -> Started {
        started_saying(home, Diagnostics::new().0)
    }

    /// A daemon started as [`started`] starts one, which says what it says to `diagnostics`.
    fn started_saying(home: &TestHome, diagnostics: Diagnostics) -> Started {
        started_by(home, diagnostics, 7)
    }

    /// A daemon started as [`started_saying`] starts one, with randomness of the seed `seed`.
    fn started_by(home: &TestHome, diagnostics: Diagnostics, seed: u64) -> Started {
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        started_at(home, diagnostics, seed, Arc::new(SimulatedClock::new(at)))
    }

    /// A daemon started as [`started_by`] starts one, on the clock `clock`.
    fn started_at(
        home: &TestHome,
        diagnostics: Diagnostics,
        seed: u64,
        clock: Arc<SimulatedClock>,
    ) -> Started {
        let at = clock.now();
        kept::keep_a_port_of_the_system(home.folder(), at).expect("a port is kept");
        start(
            &Config {
                home: home.folder().to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            clock,
            Arc::new(SeededEntropy::new(seed)),
            diagnostics,
        )
        .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"))
    }

    /// The status and the body of the answer of the hub of a started daemon to `method target`,
    /// with the host of the daemon and the token of its `api.json`, as a client asks over its
    /// socket, and then the pass of shadow mode that the answer asked for, as the task of the
    /// serving runs it (`decide_on_notice`). The folder of a hook is read first, as the serving
    /// has it read.
    fn asked(started: &Started, method: &str, target: &str, body: &[u8]) -> (u16, Vec<u8>) {
        let host = format!("127.0.0.1:{}", started.port);
        let bearer = format!("Bearer {}", started.token.as_str());
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
        hub.doors().looks(body);
        let answer = hub.handle(&Request {
            method,
            path,
            query,
            headers: &[("Host", &host), ("Authorization", &bearer)],
            body,
        });
        passed(&mut hub);
        (answer.status, answer.body)
    }

    /// Runs the pass of shadow mode that the hub asks for, where it asks for one, as the task of
    /// the serving runs it (`decide_on_notice`).
    fn passed(hub: &mut Hub<SqliteStore>) {
        if hub.shadow_due()
            && let Some(waiting) = hub.decide_shadow()
        {
            hub.shadow_decided(waiting.kept_now());
        }
    }

    /// What a client reads of a home: the installation, the projects and the log.
    fn read_of(started: &Started) -> Vec<(u16, String)> {
        ["/v1/installation", "/v1/projects", "/v1/events?limit=1000"]
            .into_iter()
            .map(|target| {
                let (status, body) = asked(started, "GET", target, b"");
                (status, String::from_utf8_lossy(&body).into_owned())
            })
            .collect()
    }

    /// A restart keeps the node, the person and the project for unfiled work that the first start
    /// of the home drew (`ids.rs`), and the log under the id of its store: a second start whose
    /// randomness would draw other ids answers what the first answered.
    #[test]
    fn a_restart_keeps_the_ids_of_the_home_and_its_log() {
        let home = TestHome::new("restart").expect("a home of the test");
        let started = started_by(&home, Diagnostics::new().0, 7);
        let hook = br#"{"hook_event_name":"SessionStart","session_id":"kept","cwd":"/work/shop","source":"startup"}"#;
        assert_eq!(
            asked(&started, "POST", "/hooks/claude-code", hook).0,
            200,
            "the hook is taken"
        );
        let first = read_of(&started);
        stop(started).expect("the daemon stops");
        let started = started_by(&home, Diagnostics::new().0, 8);
        let again = read_of(&started);
        stop(started).expect("the daemon stops");
        assert!(
            first.iter().all(|(status, _)| *status == 200),
            "the first start answers: {first:?}"
        );
        assert!(
            first[2].1.contains("\"items\":[{"),
            "the log holds the events of the hook: {}",
            first[2].1
        );
        assert_eq!(
            again, first,
            "a restart answers with the ids of the home and the log of its store"
        );
    }

    /// The answer of the hub of a started daemon to the input of a hook of Claude Code posted with
    /// its stamp, as the shim and the drain post it, and then the pass of shadow mode that the
    /// answer asked for ([`passed`]).
    fn stamped(started: &Started, stamp: &Stamp, hook: &str) -> u16 {
        let host = format!("127.0.0.1:{}", started.port);
        let bearer = format!("Bearer {}", started.token.as_str());
        let text = stamp.text();
        let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
        hub.doors().looks(hook.as_bytes());
        let status = hub
            .handle(&Request {
                method: "POST",
                path: "/hooks/claude-code",
                query: "",
                headers: &[("Host", &host), ("Authorization", &bearer), (STAMP, &text)],
                body: hook.as_bytes(),
            })
            .status;
        passed(&mut hub);
        status
    }

    /// What the store of a started daemon counted of the texts that came to it.
    fn counted(started: &Started) -> Counts {
        started
            .hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .reader_apart()
            .counts()
            .expect("the store counts")
    }

    /// The inputs of four hooks of one session of Claude Code, in their order: its start, the start
    /// and the stop of a worker, and its end.
    fn session_hooks() -> [String; 4] {
        let worker = |point: &str| {
            format!(
                r#"{{"hook_event_name":"{point}","session_id":"s1","agent_id":"a1","agent_type":"Explore"}}"#
            )
        };
        [
            r#"{"hook_event_name":"SessionStart","session_id":"s1","cwd":"/work/shop","source":"startup"}"#.to_owned(),
            worker("SubagentStart"),
            worker("SubagentStop"),
            r#"{"hook_event_name":"SessionEnd","session_id":"s1","cwd":"/work/shop","reason":"prompt_input_exit"}"#.to_owned(),
        ]
    }

    /// The stamp of the `n`-th of [`session_hooks`], as its shim drew it.
    fn session_stamp(n: u8) -> Stamp {
        Stamp {
            at: Timestamp::from_unix_millis(1_893_456_000_000 + i64::from(n) * 100)
                .expect("a time"),
            seed: [n; SEED_BYTES],
        }
    }

    /// The hooks that a daemon took before a restart, and that come to the next start again under
    /// their stamps, as the files of the spool that a daemon took and did not remove before it
    /// ended, are not taken again (`taken.rs`): the log is as it was, and the store is given
    /// nothing, where a take again would give it each event a second time, which it keeps out.
    #[test]
    fn a_hook_taken_before_a_restart_is_not_taken_again_after_it() {
        let home = TestHome::new("taken-again").expect("a home of the test");
        let (hooks, stamp) = (session_hooks(), session_stamp);
        let started = started_by(&home, Diagnostics::new().0, 7);
        for (n, hook) in (1_u8..).zip(&hooks) {
            assert_eq!(stamped(&started, &stamp(n), hook), 200, "{hook}");
        }
        let (first, counts) = (read_of(&started), counted(&started));
        stop(started).expect("the daemon stops");
        let started = started_by(&home, Diagnostics::new().0, 7);
        for (n, hook) in (1_u8..).zip(&hooks) {
            assert_eq!(stamped(&started, &stamp(n), hook), 200, "{hook}");
        }
        let (again, counted_again) = (read_of(&started), counted(&started));
        stop(started).expect("the daemon stops");
        assert!(
            first[2].1.contains(r#""kind":"agent.finished""#),
            "the hooks are taken: {}",
            first[2].1
        );
        assert_eq!(
            again, first,
            "a hook taken before the restart is not taken again after it"
        );
        assert_eq!(
            counted_again, counts,
            "the store is given nothing of the hooks taken before the restart"
        );
    }

    /// A start that follows a stop at once reads every stamp of the record, also where a call of
    /// the hub that the stop did not wait for still holds the hub, as a call under way on a thread
    /// of the runtime that may block does: the stop closes the file of the record once the writer
    /// of the store has ended and before it lets go of the lock of the home (`taken.rs`). On
    /// Windows a file still open is one that the start cannot read, and every take that it names
    /// would be taken again.
    #[test]
    fn a_start_at_once_after_a_stop_reads_every_take_while_a_call_holds_the_hub() {
        let home = TestHome::new("taken-held").expect("a home of the test");
        let hooks = session_hooks();
        let started = started_by(&home, Diagnostics::new().0, 7);
        for (n, hook) in (1_u8..).zip(&hooks) {
            assert_eq!(stamped(&started, &session_stamp(n), hook), 200, "{hook}");
        }
        let counts = counted(&started);
        let call = Arc::clone(&started.hub);
        let (stopping, end) = serving(started);
        stop_serving(stopping, &end);
        let (diagnostics, said) = Diagnostics::new();
        let started = started_by(&home, diagnostics, 7);
        let lines = said.taken();
        for (n, hook) in (1_u8..).zip(&hooks) {
            assert_eq!(stamped(&started, &session_stamp(n), hook), 200, "{hook}");
        }
        let counted_again = counted(&started);
        stop(started).expect("the daemon stops");
        drop(call);
        assert!(
            !lines.contains("hooks taken"),
            "the start reads the record: {lines}"
        );
        assert_eq!(
            counted_again, counts,
            "the store is given nothing of the hooks taken before the stop"
        );
    }

    /// Copies the files of a store from the folder `from` into the folder `to`, in place of those
    /// that `to` holds: the database, and its journals where they are there, as the store of a
    /// stopped daemon is copied and put back (`hive db`).
    fn copied(from: &Path, to: &Path) {
        fs::create_dir_all(to).expect("the folder of the copy");
        for suffix in ["", "-wal", "-shm"] {
            let name = format!("{}{suffix}", hive_store::sqlite::FILE);
            let _ = fs::remove_file(to.join(&name));
            if from.join(&name).exists() {
                fs::copy(from.join(&name), to.join(&name)).expect("a file of the store is copied");
            }
        }
    }

    /// A store put back from a copy while the daemon was stopped no longer holds the takes after
    /// the copy, and the next start passes their stamps over (`taken.rs`, Across a restart): the
    /// hooks taken after the copy are taken again where they come again, and the log holds what it
    /// held before the copy was put back, while the hooks taken before the copy give the store
    /// nothing.
    #[test]
    fn a_store_put_back_from_a_copy_takes_again_the_hooks_after_the_copy() {
        let home = TestHome::new("taken-restore").expect("a home of the test");
        let hooks = session_hooks();
        let aside = home.folder().join("copy");
        let started = started_by(&home, Diagnostics::new().0, 7);
        for (n, hook) in (1_u8..).zip(&hooks[..2]) {
            assert_eq!(stamped(&started, &session_stamp(n), hook), 200, "{hook}");
        }
        stop(started).expect("the daemon stops");
        copied(home.folder(), &aside);
        let started = started_by(&home, Diagnostics::new().0, 7);
        for (n, hook) in (3_u8..).zip(&hooks[2..]) {
            assert_eq!(stamped(&started, &session_stamp(n), hook), 200, "{hook}");
        }
        let whole = read_of(&started);
        stop(started).expect("the daemon stops");
        copied(&aside, home.folder());
        let (diagnostics, said) = Diagnostics::new();
        let started = started_by(&home, diagnostics, 7);
        let lines = said.taken();
        let put_back = counted(&started);
        for (n, hook) in (1_u8..).zip(&hooks[..2]) {
            assert_eq!(stamped(&started, &session_stamp(n), hook), 200, "{hook}");
        }
        let before_the_copy = counted(&started);
        for (n, hook) in (3_u8..).zip(&hooks[2..]) {
            assert_eq!(stamped(&started, &session_stamp(n), hook), 200, "{hook}");
        }
        let again = read_of(&started);
        stop(started).expect("the daemon stops");
        assert!(
            lines.contains("2 takes that the record of the hooks taken"),
            "the start says what it passed over: {lines}"
        );
        assert_eq!(
            before_the_copy, put_back,
            "the hooks taken before the copy give the store nothing"
        );
        assert!(
            whole[2].1.contains(r#""kind":"agent.finished""#),
            "the hooks are taken: {}",
            whole[2].1
        );
        assert_eq!(
            again, whole,
            "the hooks taken after the copy are taken again, and the log is whole"
        );
    }

    /// A store in memory whose readers for a stream do not open, as a store on SQLite whose file
    /// does not open again: the rest it does as the store in memory.
    struct Unreadable(MemoryStore);

    impl Writer for Unreadable {
        fn store(&self) -> StoreId {
            Writer::store(&self.0)
        }

        fn append(&mut self, batch: Vec<String>) -> Result<Vec<Appended>, StoreError> {
            self.0.append(batch)
        }

        fn claim(
            &mut self,
            project: ProjectId,
            name: &RunName,
            run: RunId,
        ) -> Result<Claim, StoreError> {
            self.0.claim(project, name, run)
        }
    }

    impl Blobs for Unreadable {
        fn put(&mut self, body: Passed) -> Result<BodyRef, BlobError> {
            self.0.put(body)
        }

        fn get(&self, body: &BodyRef) -> Result<Vec<u8>, BlobError> {
            self.0.get(body)
        }
    }

    impl Store for Unreadable {
        type Reader = MemoryReader;

        fn reader(&self) -> MemoryReader {
            self.0.reader()
        }
    }

    impl OwnReader for Unreadable {
        fn own_reader(&self) -> Result<MemoryReader, StoreError> {
            Err(StoreError::new("the store of the test opens no reader"))
        }
    }

    /// The hub of a test over the store that `store` makes, behind its lock, and the token of its
    /// `api.json`.
    fn hub_over<S: Store>(store: impl FnOnce(StoreId) -> S) -> (Arc<Mutex<Hub<S>>>, Token)
    where
        S::Reader: Send + Sync,
    {
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        hub_on(store, Arc::new(SimulatedClock::new(at)))
    }

    /// The hub of a test as [`hub_over`] makes it, on the clock `clock`.
    fn hub_on<S: Store>(
        store: impl FnOnce(StoreId) -> S,
        clock: Arc<dyn Clock>,
    ) -> (Arc<Mutex<Hub<S>>>, Token)
    where
        S::Reader: Send + Sync,
    {
        let entropy: Arc<dyn Entropy> = Arc::new(SeededEntropy::new(7));
        let made = || draw(clock.as_ref(), entropy.as_ref()).expect("seeded entropy draws");
        let home = Home {
            node: made().id(NodeId::new),
            person: made().id(PersonId::new),
            unfiled: made().id(ProjectId::new),
        };
        let token = Token::from_bytes([7; 32]);
        let person = Actor::Person {
            person: home.person,
        };
        let parts = Parts {
            store: store(StoreId::new(made())),
            ingest: Ingest::new(home),
            adapters: Vec::new(),
            door: Door::new(PORT, token.clone(), person, Vec::new()),
            installation: InstallationFacts {
                node: home.node,
                person: home.person,
                zone: "UTC".to_owned(),
            },
            clock,
            entropy,
            diagnostics: Diagnostics::new().0,
        };
        let given = Given {
            token: Some(token.clone()),
            world: hive_api::server::read::World::default(),
            prices: None,
            declarations: None,
            policies: None,
            dev: None,
            stand_in: None,
            hook_keys: None,
            home: None,
            sanitizer: None,
            guard: None,
            guards: None,
            starting: None,
            log: None,
            rules: None,
            launches: None,
            standing: Arc::default(),
            using: Using::default(),
        };
        (Arc::new(Mutex::new(Hub::with(parts, given))), token)
    }

    /// A clock that stands still, and tells the test once it is read after the test asked it to
    /// ([`Telling::tell`]).
    #[derive(Default)]
    struct Telling(Mutex<Option<mpsc::Sender<()>>>);

    impl Telling {
        /// Tells `tell` at the next reading of the clock.
        fn tell(&self, tell: mpsc::Sender<()>) {
            *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(tell);
        }
    }

    impl Clock for Telling {
        fn now(&self) -> Timestamp {
            if let Some(tell) = self.0.lock().unwrap_or_else(PoisonError::into_inner).take() {
                let _ = tell.send(());
            }
            Timestamp::from_unix_millis(1_893_456_000_000).expect("a time")
        }
    }

    /// The tick forgets the inputs of the ends of turns off the lock of the hub ([`forget_apart`]):
    /// while another thread holds their record, as the job of a hook holds it across its writes, a
    /// call on the hub made once the hub read its clock to forget is answered before that thread
    /// lets go. A tick that waited for the record and removed the files of the ends under the lock
    /// of the hub held every hook for that long, 19.5 s after a long load on one machine.
    #[test]
    fn a_call_on_the_hub_is_answered_while_the_tick_waits_for_the_record_of_the_ends() {
        let clock = Arc::new(Telling::default());
        let (hub, _) = hub_on(MemoryStore::new, Arc::clone(&clock) as Arc<dyn Clock>);
        let ends = hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .ends_record();
        let let_go = Arc::new(AtomicBool::new(false));
        let (held, holding) = mpsc::channel::<()>();
        let (release, released) = mpsc::channel::<()>();
        let holder = {
            let let_go = Arc::clone(&let_go);
            thread::spawn(move || {
                let record = ends.lock().unwrap_or_else(PoisonError::into_inner);
                let _ = held.send(());
                let _ = released.recv_timeout(WAIT);
                let_go.store(true, Ordering::SeqCst);
                drop(record);
            })
        };
        holding
            .recv_timeout(WAIT)
            .expect("the other thread holds the record");
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let (tell, told) = mpsc::channel();
        clock.tell(tell);
        let forgets = runtime.spawn({
            let hub = Arc::clone(&hub);
            async move { forget_apart(&hub).await }
        });
        told.recv_timeout(WAIT)
            .expect("the hub reads its clock to forget");
        let (answer, answers) = mpsc::channel();
        runtime.spawn({
            let hub = Arc::clone(&hub);
            async move {
                let _ = answer.send(on_the_hub(&hub, |_| ()).await);
            }
        });
        answers
            .recv_timeout(WAIT)
            .expect("a call on the hub is answered")
            .expect("the call ran");
        assert!(
            !let_go.load(Ordering::SeqCst),
            "the call is answered while the other thread still holds the record"
        );
        drop(release);
        holder.join().expect("the other thread lets go");
        runtime
            .block_on(forgets)
            .expect("the forget of the ends ends");
    }

    /// The tick writes the count of the asks that no rule answered off the lock of the hub
    /// ([`write_late_apart`]): while a write of it waits, a call on the hub is answered.
    #[test]
    fn a_call_on_the_hub_is_answered_while_the_tick_writes_the_count_of_the_asks() {
        let home = TestHome::new("late-apart").expect("a home of the test");
        let clock = Arc::new(Telling::default());
        let (hub, _) = hub_on(MemoryStore::new, Arc::clone(&clock) as Arc<dyn Clock>);
        let late = {
            let mut hub = hub.lock().unwrap_or_else(PoisonError::into_inner);
            hub.count_in(home.folder())
        };
        late.count(Point::ToolAboutToRun, Went::On, clock.now());
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let (tell, told) = mpsc::channel();
        let writing = late.hold_writes();
        clock.tell(tell);
        let writes = runtime.spawn({
            let hub = Arc::clone(&hub);
            async move { write_late_apart(&hub).await }
        });
        told.recv_timeout(WAIT)
            .expect("the write reads the clock of the hub");
        let (answer, answers) = mpsc::channel();
        runtime.spawn({
            let hub = Arc::clone(&hub);
            async move {
                let _ = answer.send(on_the_hub(&hub, |_| ()).await);
            }
        });
        answers
            .recv_timeout(WAIT)
            .expect("a call on the hub is answered while the write waits")
            .expect("the call ran");
        assert!(late.waits(), "the write waits still");
        drop(writing);
        runtime.block_on(writes).expect("the write ends");
        let days = late::read(home.folder()).expect("the count reads");
        assert_eq!(days.len(), 1);
    }

    /// A tick of the ends writes the count of the asks that no rule answered, and the stop writes
    /// what came after the last tick, so that a daemon that no hook reaches any more loses none.
    #[test]
    fn a_tick_and_the_stop_write_the_count_of_the_asks_that_no_rule_answered() {
        let home = TestHome::new("late-written").expect("a home of the test");
        let started = started(&home);
        let hub = Arc::clone(&started.hub);
        let late = (hub.lock().unwrap_or_else(PoisonError::into_inner)).count_in(home.folder());
        let held = || {
            let days = late::read(home.folder()).expect("the count reads");
            let mut held = late::Asks::default();
            for asks in days.values().flat_map(|points| points.values()) {
                held.add(*asks);
            }
            (held.passed, held.refused)
        };
        let now = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        late.count(Point::ToolAboutToRun, Went::On, now);
        tokio::runtime::Runtime::new()
            .expect("a runtime of the test")
            .block_on(tick_of_the_ends(&hub));
        assert_eq!(held(), (1, 0), "the tick wrote it");
        drop(hub);
        let (stop, served) = serving_within(started, Bounds::DAEMON);
        late.count(Point::ToolAboutToRun, Went::Refused, now);
        assert_eq!(held(), (1, 0), "no hook and no tick came");
        stop_serving(stop, &served);
        assert_eq!(held(), (1, 1), "the stop wrote the rest");
    }

    /// The credential of a page of `hub` as a header gives it, which a code opened that was made with `token`
    /// at the port `port`. A test that asks over no connection reads with it what only the person reads: the
    /// token alone is refused there, since the system names nobody who sent it.
    fn page_of<S: Store>(hub: &Arc<Mutex<Hub<S>>>, token: &Token, port: u16) -> String
    where
        S::Reader: Reader + Send + Sync,
    {
        let (host, bearer) = (
            format!("127.0.0.1:{port}"),
            format!("Bearer {}", token.as_str()),
        );
        let mut hub = hub.lock().unwrap_or_else(PoisonError::into_inner);
        let mut opens = |path, headers: &[(&str, &str)], body: &[u8]| {
            let answer = hub.handle(&Request {
                method: "POST",
                path,
                query: "",
                headers,
                body,
            });
            serde_json::from_slice::<serde_json::Value>(&answer.body).expect("an answer in JSON")
        };
        let asking = [("Host", host.as_str()), ("Authorization", bearer.as_str())];
        let made = opens("/v1/codes", &asking, b"");
        let handed = serde_json::json!({ "code": made["code"] }).to_string();
        let page = opens("/v1/open", &asking[..1], handed.as_bytes());
        format!("Bearer {}", page["token"].as_str().expect("a page opens"))
    }

    /// The answer to a request of the live stream of `hub` by a page, as the socket hands it on.
    fn live_of<S>(
        runtime: &tokio::runtime::Runtime,
        hub: &Arc<Mutex<Hub<S>>>,
        token: &Token,
    ) -> Response
    where
        S: OwnReader + Send + 'static,
        S::Reader: Reader + Send + Sync + 'static,
    {
        let request = axum::http::Request::builder()
            .method("GET")
            .uri("/v1/events/live")
            .header("Host", format!("127.0.0.1:{PORT}"))
            .header("Authorization", page_of(hub, token, PORT))
            .body(Body::empty())
            .expect("a request");
        let proof = ProofKey::from_bytes([3; 32]);
        runtime.block_on(answer(
            hub,
            &proof,
            &Stop::default(),
            &None,
            ruling(),
            request,
        ))
    }

    /// The places of the streams of `hub` that are free now.
    fn free<S: Store>(hub: &Arc<Mutex<Hub<S>>>) -> usize
    where
        S::Reader: Send + Sync,
    {
        let hub = hub.lock().unwrap_or_else(PoisonError::into_inner);
        let taken: Vec<_> = (0..STREAMS_MOST).filter_map(|_| hub.place()).collect();
        taken.len()
    }

    /// A stream reads on a reader of its own, which the daemon opens where the stream takes its
    /// place (`live.rs`, The reader). A reader that does not open is answered `500`, and its place
    /// comes back at once; a stream whose reader opens holds its place while its body lives.
    #[test]
    fn a_stream_whose_reader_does_not_open_is_answered_500_and_gives_its_place_back() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let (hub, token) = hub_over(MemoryStore::new);
        let served = live_of(&runtime, &hub, &token);
        assert_eq!(
            served.status(),
            200,
            "a reader that opens serves its stream"
        );
        assert_eq!(
            free(&hub),
            STREAMS_MOST - 1,
            "the stream holds its place while its body lives"
        );
        drop(served);
        let (hub, token) = hub_over(|id| Unreadable(MemoryStore::new(id)));
        let refused = live_of(&runtime, &hub, &token);
        assert_eq!(
            refused.status(),
            500,
            "a stream whose reader does not open is answered 500"
        );
        assert_eq!(
            free(&hub),
            STREAMS_MOST,
            "the place of a stream whose reader did not open comes back before its answer is read"
        );
        drop(refused);
    }

    /// A job of the keeper of a test.
    type Gated = Box<dyn FnOnce(&mut MemoryStore) + Send>;

    /// A keeper of a test whose thread runs no job before its gate opens, as the writer of the
    /// store on SQLite runs none while it commits a long group, and says when a job is handed to
    /// it.
    #[derive(Clone)]
    struct Busy {
        jobs: mpsc::SyncSender<Gated>,
        handed: mpsc::SyncSender<()>,
    }

    impl crate::daemon::keep::Keeper for Busy {
        type Writer = MemoryStore;

        fn try_run<R, J, D>(&self, job: J, done: D) -> Result<(), crate::daemon::keep::Busy>
        where
            R: Send + 'static,
            J: FnOnce(&mut MemoryStore) -> Result<R, StoreError> + Send + 'static,
            D: FnOnce(Result<R, StoreError>) + Send + 'static,
        {
            self.jobs
                .try_send(Box::new(move |store| done(job(store))))
                .map_err(|_| crate::daemon::keep::Busy::Full)?;
            let _ = self.handed.try_send(());
            Ok(())
        }

        fn own_view(writer: &MemoryStore, read: &mut dyn FnMut(&dyn Reader)) {
            read(&writer.reader());
        }
    }

    /// A stream opens its reader outside the lock of the hub: it takes its place and its watch
    /// under the lock, hands the opening of its reader to the keeper, and waits for it with the
    /// lock free, so that every other request is served while the writer of the store is busy. A
    /// stream that waited for its reader under the lock held every request of the daemon behind the
    /// writer.
    #[test]
    fn a_stream_waits_for_its_reader_outside_the_lock_of_the_hub() {
        let (hub, token) = hub_over(MemoryStore::new);
        let (jobs, queue) = mpsc::sync_channel::<Gated>(QUEUE_OF_JOBS.get());
        let (handed, handing) = mpsc::sync_channel(1);
        let (gate, gated) = mpsc::channel::<()>();
        let ran = Arc::new(AtomicBool::new(false));
        let running = Arc::clone(&ran);
        let keeper = hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .hand_over(move |mut store| {
                let thread = thread::spawn(move || {
                    // The writer is busy until the test opens the gate, or for the bound of the
                    // wait where the lock of the hub never came free.
                    let _ = gated.recv_timeout(WAIT);
                    running.store(true, Ordering::SeqCst);
                    while let Ok(job) = queue.recv() {
                        job(&mut store);
                    }
                });
                Ok((Busy { jobs, handed }, thread))
            })
            .expect("the hub hands its store over");
        let asking = {
            let hub = Arc::clone(&hub);
            thread::spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("a runtime");
                live_of(&runtime, &hub, &token).status()
            })
        };
        handing
            .recv_timeout(WAIT)
            .expect("the stream hands the opening of its reader to the keeper");
        drop(hub.lock().unwrap_or_else(PoisonError::into_inner));
        assert!(
            !ran.load(Ordering::SeqCst),
            "the lock of the hub is free while the stream waits for its reader"
        );
        assert_eq!(
            free(&hub),
            STREAMS_MOST - 1,
            "the stream holds its place while it waits"
        );
        gate.send(()).expect("the keeper waits at its gate");
        assert_eq!(
            asking.join().expect("the request does not panic"),
            200,
            "the stream is served once its reader opens"
        );
        assert_eq!(
            free(&hub),
            STREAMS_MOST,
            "its place comes back with its body"
        );
        drop(hub);
        keeper.join().expect("the keeper ends with its last sender");
    }

    /// The reader apart of a hub of a test, which counts its reads, and those made while the lock
    /// of the hub was held.
    struct Watching {
        reader: Arc<dyn Reader + Send + Sync>,
        hub: std::sync::Weak<Mutex<Hub<MemoryStore>>>,
        reads: Arc<std::sync::atomic::AtomicUsize>,
        held: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl Watching {
        /// Watches the reads apart of `hub` from now on, and gives the count of the reads and of
        /// those made under its lock.
        fn reads_apart_of(
            hub: &Arc<Mutex<Hub<MemoryStore>>>,
        ) -> (
            Arc<std::sync::atomic::AtomicUsize>,
            Arc<std::sync::atomic::AtomicUsize>,
        ) {
            let (reads, held) = (Arc::default(), Arc::default());
            let mut locked = hub.lock().unwrap_or_else(PoisonError::into_inner);
            let watching = Self {
                reader: locked.reader_apart(),
                hub: Arc::downgrade(hub),
                reads: Arc::clone(&reads),
                held: Arc::clone(&held),
            };
            locked.read_apart_on(Arc::new(watching));
            (reads, held)
        }
    }

    impl Reader for Watching {
        fn store(&self) -> StoreId {
            self.reader.store()
        }

        fn read(
            &self,
            scope: &hive_store::contract::Scope,
            after: Option<&hive_store::contract::Position>,
            limit: std::num::NonZeroUsize,
        ) -> Result<hive_store::contract::Page, hive_store::contract::ReadError> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            if let Some(hub) = self.hub.upgrade()
                && matches!(hub.try_lock(), Err(std::sync::TryLockError::WouldBlock))
            {
                self.held.fetch_add(1, Ordering::SeqCst);
            }
            self.reader.read(scope, after, limit)
        }

        fn get(&self, id: uuid::Uuid) -> Result<Option<hive_store::contract::Stored>, StoreError> {
            self.reader.get(id)
        }

        fn counts(&self) -> Result<hive_store::contract::Counts, StoreError> {
            self.reader.counts()
        }

        fn difference(
            &self,
            id: uuid::Uuid,
        ) -> Result<Option<hive_store::contract::Difference>, StoreError> {
            self.reader.difference(id)
        }

        fn run_named(
            &self,
            project: ProjectId,
            name: &RunName,
        ) -> Result<Option<RunId>, StoreError> {
            self.reader.run_named(project, name)
        }
    }

    /// A reader of the log ahead of the lock of the hub that waits, at each read, until the test lets
    /// it go: a disk that is busy.
    struct BusyDisk {
        reader: Arc<dyn Reader + Send + Sync>,
        began: Mutex<mpsc::Sender<()>>,
        go: Mutex<mpsc::Receiver<()>>,
    }

    impl Reader for BusyDisk {
        fn store(&self) -> StoreId {
            self.reader.store()
        }

        fn read(
            &self,
            scope: &hive_store::contract::Scope,
            after: Option<&hive_store::contract::Position>,
            limit: std::num::NonZeroUsize,
        ) -> Result<hive_store::contract::Page, hive_store::contract::ReadError> {
            let _ = (self.began.lock().unwrap_or_else(PoisonError::into_inner)).send(());
            let _ = (self.go.lock().unwrap_or_else(PoisonError::into_inner)).recv_timeout(WAIT);
            self.reader.read(scope, after, limit)
        }

        fn get(&self, id: uuid::Uuid) -> Result<Option<hive_store::contract::Stored>, StoreError> {
            self.reader.get(id)
        }

        fn counts(&self) -> Result<hive_store::contract::Counts, StoreError> {
            self.reader.counts()
        }

        fn difference(
            &self,
            id: uuid::Uuid,
        ) -> Result<Option<hive_store::contract::Difference>, StoreError> {
            self.reader.difference(id)
        }

        fn run_named(
            &self,
            project: ProjectId,
            name: &RunName,
        ) -> Result<Option<RunId>, StoreError> {
            self.reader.run_named(project, name)
        }
    }

    /// The texts of the golden log `cache` of the kit.
    fn texts_of_cache() -> Vec<String> {
        hive_testkit::mock_api::golden::GoldenLog::read(&hive_testkit::golden::logs().join("cache"))
            .unwrap_or_else(|why| panic!("{why}"))
            .texts
    }

    /// While the read of the log after a hook waits for the disk, the daemon answers a request that
    /// needs no such read: the read runs with no lock of the hub held (`ahead.rs`). The hook, which
    /// the token or the key of the hooks admits, is answered once the read ended, and the projections
    /// hold it then. The log holds events before it, as nothing is read ahead for the first job of a
    /// fresh home.
    #[test]
    fn a_read_of_the_log_that_waits_for_the_disk_holds_no_other_request() {
        for by_key in [false, true] {
            let home = TestHome::new("read-waits").expect("a home of the test");
            let started = started(&home);
            let (port, token) = (started.port, started.token.clone());
            let bearer = if by_key {
                key_of_the_hooks(&started)
            } else {
                token
            };
            let hub = Arc::clone(&started.hub);
            let reached = || hub.lock().unwrap_or_else(PoisonError::into_inner).reached();
            let (began, beginning) = mpsc::channel();
            let (go, going) = mpsc::channel();
            {
                let mut hub = hub.lock().unwrap_or_else(PoisonError::into_inner);
                hub.grow(texts_of_cache())
                    .unwrap_or_else(|_| panic!("the store of the hub takes the log"));
                let reader = hub.reader_apart();
                hub.read_ahead_on(Box::new(BusyDisk {
                    reader,
                    began: Mutex::new(began),
                    go: Mutex::new(going),
                }));
            }
            let before = reached();
            assert!(
                before.is_some(),
                "the projections hold the log before the hook"
            );
            let (stop, served) = serving(started);
            let body = session_start("waits");
            let hook = asking_with(port, &bearer, ("POST", "/hooks/claude-code", &body), "");
            (beginning.recv_timeout(WAIT)).expect("the log is read ahead once the hook is kept");
            // The first read is that of the hook, and not that of the pass of shadow mode, which
            // follows the answer of a hook: the projections do not hold the hook, by which it is
            // answered.
            assert_eq!(
                reached(),
                before,
                "the hook is followed while the read of the log waits (by the key: {by_key})"
            );
            hook.set_nonblocking(true).expect("the socket takes it");
            let early = hook.peek(&mut [0]);
            assert!(
                early.is_err_and(|why| why.kind() == io::ErrorKind::WouldBlock),
                "the hook is answered while the read of the log waits (by the key: {by_key})"
            );
            hook.set_nonblocking(false).expect("the socket takes it");
            // The reader waits until the test lets it go, and this request is answered meanwhile.
            taken(&home);
            assert_eq!(reached(), before, "the read still waits");
            go.send(()).expect("the reader waits");
            drop(go);
            let rest = rest_of(&hook);
            assert!(
                matches!(&rest, Ok(rest) if rest.starts_with(b"HTTP/1.1 200")),
                "the hook is answered once the log was read: {rest:?}"
            );
            assert_ne!(
                reached(),
                before,
                "the projections hold the hook once it is answered"
            );
            stop_serving(stop, &served);
        }
    }

    /// The rows of the folded groups on a disk that is busy: every read says that it began, and waits
    /// until the test drops its end of `held`, which lets all reads of a page go at once. A read has no
    /// wait of its own that could run out: a page whose reads the test does not let go is never answered.
    struct BusyRows {
        rows: Arc<dyn hive_store::log::fold::FoldedRead + Send + Sync>,
        held: Arc<Mutex<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
    }

    impl BusyRows {
        /// The rows, once the test let the reads of this page go.
        fn read(&self) -> &dyn hive_store::log::fold::FoldedRead {
            let held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = held.0.send(());
            // Nothing is ever sent here: the wait ends when the test drops its end.
            let _ = held.1.recv();
            self.rows.as_ref()
        }
    }

    impl hive_store::log::fold::FoldedRead for BusyRows {
        fn page(
            &self,
            mark: &hive_store::log::fold::Mark,
            family: &str,
            order: hive_store::log::fold::Order,
            after: Option<hive_store::log::fold::Place>,
            narrow: &hive_store::log::fold::Narrow,
            limit: std::num::NonZeroUsize,
        ) -> Result<Vec<hive_store::log::fold::Row>, StoreError> {
            (self.read()).page(mark, family, order, after, narrow, limit)
        }

        fn row(
            &self,
            mark: &hive_store::log::fold::Mark,
            family: &str,
            key: &str,
        ) -> Result<Option<hive_store::log::fold::Row>, StoreError> {
            self.read().row(mark, family, key)
        }

        fn found(
            &self,
            key: &hive_store::log::fold::Key,
        ) -> Result<Vec<hive_store::log::fold::FoldedAt>, StoreError> {
            self.read().found(key)
        }

        fn group(&self, run: RunId) -> Result<Option<hive_store::log::fold::Group>, StoreError> {
            self.read().group(run)
        }

        fn group_under(
            &self,
            mark: &hive_store::log::fold::Mark,
            run: RunId,
        ) -> Result<Option<hive_store::log::fold::Group>, StoreError> {
            self.read().group_under(mark, run)
        }

        fn folded(&self) -> Result<Vec<hive_store::log::fold::FoldedAt>, StoreError> {
            self.read().folded()
        }
    }

    /// While the rows of the folded groups that a page reads wait for the disk, the daemon answers
    /// a request that reads none, and the page is answered once they were read: the socket reads
    /// them with no lock of the hub held (`hub/fold/ready.rs`).
    #[test]
    fn rows_that_wait_for_the_disk_hold_no_other_request() {
        let on = OverHttp::started("rows-wait");
        // The ends of the daemon, and those of the test: that a read began, and what lets them go.
        let page_held = || {
            let ((began, beginning), (go, going)) = (mpsc::channel(), mpsc::channel::<()>());
            ((began, going), beginning, go)
        };
        let held = Arc::new(Mutex::new(page_held().0));
        {
            let mut hub = on.hub.lock().unwrap_or_else(PoisonError::into_inner);
            hub.grow(texts_of_cache())
                .unwrap_or_else(|_| panic!("the store of the hub takes the log"));
            let rows = hub
                .rows_read_before()
                .expect("the daemon reads the rows before its calls");
            hub.read_rows_before_on(Arc::new(BusyRows {
                rows,
                held: Arc::clone(&held),
            }));
        }
        for path in ["/v1/cost", "/v1/accounts", "/v1/sessions"] {
            let (ends, beginning, go) = page_held();
            *held.lock().unwrap_or_else(PoisonError::into_inner) = ends;
            let page = asking_with(on.port, &on.token, ("GET", path, ""), "");
            (beginning.recv_timeout(WAIT))
                .unwrap_or_else(|why| panic!("{path} reads its rows before the call: {why}"));
            // A tick of the daemon may hold the hub for a moment.
            assert!(
                comes(|| on.hub.try_lock().is_ok()),
                "{path}: the hub is free while the rows are read"
            );
            let other = asking_with(on.port, &on.token, ("GET", "/v1/actor", ""), "");
            let rest = rest_of(&other);
            assert!(
                matches!(&rest, Ok(rest) if rest.starts_with(b"HTTP/1.1 200")),
                "a request that reads no rows is answered while {path} waits: {rest:?}"
            );
            page.set_nonblocking(true).expect("the socket takes it");
            let early = page.peek(&mut [0]);
            assert!(
                early.is_err_and(|why| why.kind() == io::ErrorKind::WouldBlock),
                "{path} is answered while its rows wait"
            );
            page.set_nonblocking(false).expect("the socket takes it");
            drop(go);
            let rest = rest_of(&page);
            let rest = rest.unwrap_or_else(|why| panic!("{path} is answered: {why}"));
            assert!(rest.starts_with(b"HTTP/1.1 200"), "{path}: {rest:?}");
        }
        stop_serving(on.stop, &on.served);
    }

    /// A daemon started as [`started`] starts one, that took the start of a session: the first job
    /// over a fresh home waits for the turn at the projections itself, and no later one does.
    fn started_with_a_session(home: &TestHome) -> Started {
        let started = started(home);
        let start = session_start("first");
        let (status, said) = asked(&started, "POST", "/hooks/claude-code", start.as_bytes());
        assert_eq!(status, 200, "{said:?}");
        started
    }

    /// While a job of the writer has the projections, a hook at the socket is handed to the writer:
    /// neither its door nor its serving asks for the turn at them. Its answer needs them, and waits
    /// with the hub free (`hub/turn.rs`).
    #[test]
    fn a_hook_at_the_socket_is_handed_while_a_job_has_the_projections() {
        let home = TestHome::new("hook-no-turn").expect("a home of the test");
        let started = started_with_a_session(&home);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let flight = started
            .hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .flight();
        let answers = while_a_job_has_them(&started.hub, |waiting| {
            let mut aloft = flight.watch();
            aloft.borrow_and_update();
            let hook = hook_of(&started, &stamp_at(1), session_start("s"));
            let answers = ruled_answer(&runtime, &started, &None, ruling(), hook);
            assert!(
                comes(|| aloft.has_changed().unwrap_or(false)),
                "the hook is handed to the writer"
            );
            assert!(
                comes(|| waiting.count() == 1),
                "the answer waits for the projections"
            );
            assert!(started.hub.try_lock().is_ok(), "the hub is free meanwhile");
            assert!(answers.try_recv().is_err(), "the hook is not answered yet");
            answers
        });
        let (status, said) = answers.recv_timeout(WAIT).expect("the hook is answered");
        assert_eq!(status, StatusCode::OK, "{said}");
    }

    /// A call of the daemon that needs the projections: whether it gave what it is made for.
    type Needs = Box<dyn FnOnce() -> bool + Send>;

    /// A call that needs the projections waits for the job that has them with the hub free: a
    /// request that reads, the views that a list and a stream borrow for each judgement, the write
    /// of a part, what its control observed, and a hook of the spool that a pass took (`hub/turn.rs`).
    #[test]
    fn whoever_waits_for_the_projections_leaves_the_hub_free() {
        let home = TestHome::new("turn-hub-free").expect("a home of the test");
        let started = started_with_a_session(&home);
        spooled_at(&home, &stamp_at(1), &session_start("s"));
        let drain = drain_of(&home, &started);
        let (hub, proof, reads) = (
            Arc::clone(&started.hub),
            started.proof.clone(),
            axum::extract::Request::builder()
                .method("GET")
                .uri("/v1/runs")
                .header("Host", format!("127.0.0.1:{}", started.port))
                .header(
                    "Authorization",
                    format!("Bearer {}", started.token.as_str()),
                )
                .body(Body::empty())
                .expect("a request of the test"),
        );
        let lending = Arc::clone(&started.hub);
        let (writes, takes) = (
            Through(Arc::clone(&started.hub)),
            Through(Arc::clone(&started.hub)),
        );
        let calls: [(&str, Needs); 5] = [
            (
                "a request that reads",
                Box::new(move || {
                    let runtime = tokio::runtime::Runtime::new().expect("a runtime of the test");
                    let stop = Stop::default();
                    let answered = answer(&hub, &proof, &stop, &None, ruling(), reads);
                    runtime.block_on(answered).status() == StatusCode::OK
                }),
            ),
            (
                "the views of a list and of a stream",
                Box::new(move || {
                    let mut lent = false;
                    lend(&lending, &mut |_| lent = true);
                    lent
                }),
            ),
            (
                "the write of a part",
                Box::new(move || {
                    let job = |_: &mut dyn crate::daemon::served::Writing| Ok(());
                    writes.write(Box::new(job)).is_ok()
                }),
            ),
            (
                "what the control of a part observed",
                Box::new(move || {
                    let harness = "claude-code".parse().expect("the name of a harness");
                    let observed = hive_adapter::observe::Observed::default();
                    takes.take(&harness, observed, None).is_ok()
                }),
            ),
            (
                "a hook of the spool",
                Box::new(move || drain.pass().is_ok_and(|passed| passed.taken == 1)),
            ),
        ];
        for (who, call) in calls {
            let (ended, ends) = mpsc::channel();
            while_a_job_has_them(&started.hub, |waiting| {
                thread::spawn(move || {
                    let _ = ended.send(call());
                });
                assert!(comes(|| waiting.count() == 1), "{who} waits for the turn");
                assert!(started.hub.try_lock().is_ok(), "{who} leaves the hub free");
                assert!(ends.try_recv().is_err(), "{who} waits");
            });
            let served = ends.recv_timeout(WAIT);
            assert_eq!(served, Ok(true), "{who} goes on once the job ended");
        }
    }

    /// No job of a daemon has the projections catch up under the lock of the hub, or read the log
    /// where it was read ahead: neither a hook, which the token or the key of the hooks admits, nor a
    /// body of telemetry, an input that a part hands, the write of a part, a hook of the spool or a
    /// tick of the ends. The readers of the hub are those of an empty store here, so a read of one
    /// would leave the projections without the log.
    #[test]
    fn no_job_of_the_daemon_has_the_hub_read_the_log_itself() {
        let on = OverHttp::started("reads-none");
        let elsewhere = TestHome::new("reads-none-elsewhere").expect("a home of the test");
        let empty = SqliteStore::open(
            elsewhere.folder(),
            draw(on.clock.as_ref(), &SeededEntropy::new(9)).expect("an id"),
            &Roots::of_this_process(),
            crate::cli::db::pause(),
        )
        .expect("the store of the other home opens")
        .store;
        let mut texts = texts_of_cache();
        let last = texts.split_off(texts.len() - 1);
        let (mut before, under) = {
            let mut hub = on.hub.lock().unwrap_or_else(PoisonError::into_inner);
            hub.grow(texts)
                .unwrap_or_else(|_| panic!("the store of the hub takes the log"));
            hub.read_itself_on(|| empty.reader());
            let before = hub.reached().expect("the projections hold the log");
            (before, hub.caught_up_under_the_lock())
        };
        // The projections go on from where they stood, by at least the changes that the job wrote.
        let mut follows = |what: &str, wrote: u64| {
            let hub = on.hub.lock().unwrap_or_else(PoisonError::into_inner);
            assert!(hub.unfolded().is_none(), "{what}: {:?}", hub.unfolded());
            let reached = hub.reached().map(|at| at.change().get());
            assert!(
                reached.is_some_and(|reached| reached >= before.change().get() + wrote),
                "after {what} the hub read the log itself: it stands at {reached:?}, and stood at {before:?}"
            );
            before = hub.reached().expect("a position");
            let now = hub.caught_up_under_the_lock();
            assert_eq!(now, under, "{what}: with_the_log_followed");
        };
        let through = Through(Arc::clone(&on.hub));
        let handing = crate::daemon::served::Handing {
            harness: "claude-code".to_owned(),
            source: hive_core::event::Source::TranscriptImport,
            bytes: Vec::new(),
            file: None,
            resume: None,
            adding: Box::new(|_| Ok(Vec::new())),
        };
        assert!(through.hand(handing).is_ok(), "the input is kept");
        follows("an input that a part hands", 0);
        let harness = "claude-code".parse().expect("the name of a harness");
        let taken = through.take(&harness, hive_adapter::observe::Observed::default(), None);
        assert!(taken.is_ok(), "the observation is kept");
        follows("what the control of a part observed", 0);
        let write = through.write(Box::new(
            move |writing: &mut dyn crate::daemon::served::Writing| {
                writing.writer().append(last).map(|_| ())
            },
        ));
        assert!(write.is_ok(), "the write is kept");
        follows("the write of a part", 1);
        let answered = |stream: &TcpStream, what: &str| {
            let rest = rest_of(stream);
            assert!(
                matches!(&rest, Ok(rest) if rest.starts_with(b"HTTP/1.1 200")),
                "{what}: {rest:?}"
            );
        };
        let logs = (
            "POST",
            "/telemetry/claude-code/v1/logs",
            r#"{"resourceLogs":[]}"#,
        );
        answered(&asking_with(on.port, &on.token, logs, ""), "telemetry");
        follows("a body of telemetry", 0);
        answered(&on.hook(&on.token, &session_start("token"), ""), "the hook");
        follows("a hook with the token", 1);
        answered(&on.hook(&on.key, &session_start("key"), ""), "the hook");
        follows("a hook with the key of the hooks", 1);
        on.clock
            .advance(hive_core::time::Duration::from_millis(3 * 86_400_000).expect("a time"));
        let runtime = tokio::runtime::Runtime::new().expect("a runtime of the test");
        let _ = runtime.block_on(tick_of_the_ends(&on.hub));
        follows("a tick of the ends", 0);
        stop_serving(on.stop, &on.served);
        empty.close().expect("the store of the other home closes");
    }

    /// The hub of a test over the store in memory that holds the golden log `cache`.
    fn hub_of_cache() -> (Arc<Mutex<Hub<MemoryStore>>>, Token) {
        let log = hive_testkit::mock_api::golden::GoldenLog::read(
            &hive_testkit::golden::logs().join("cache"),
        )
        .unwrap_or_else(|why| panic!("{why}"));
        let (hub, token) = hub_over(MemoryStore::new);
        hub.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .grow(log.texts)
            .unwrap_or_else(|_| panic!("the store of the hub takes the log"));
        (hub, token)
    }

    /// The status and the body of the answer of `hub` to `GET target` in place, under its lock,
    /// as a test without a socket reads it.
    fn handled(hub: &Arc<Mutex<Hub<MemoryStore>>>, token: &Token, target: &str) -> (u16, Vec<u8>) {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let host = format!("127.0.0.1:{PORT}");
        let bearer = format!("Bearer {}", token.as_str());
        let answer = hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .handle(&Request {
                method: "GET",
                path,
                query,
                headers: &[("Host", &host), ("Authorization", &bearer)],
                body: b"",
            });
        (answer.status, answer.body)
    }

    /// What a scan defined puts the standing rules of the inbox of its snapshot, and the rules for using the
    /// accounts, in force in the hub.
    #[test]
    fn the_standing_rules_that_a_scan_gives_are_in_force() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let (hub, _) = hub_of_cache();
        let asks = "[[rule]]\nname = \"never-quietly\"\nask = {}\n";
        let standing = crate::daemon::inbox::confirmed::Declares::of_files(Some(asks), &[]);
        runtime.block_on(take_defined(
            &hub,
            Defined {
                world: hive_api::server::read::World::default(),
                prices: Some(hive_testkit::runner::bench::prices(Timestamp::MIN)),
                declarations: Arc::new(hive_store::ingest::attribute::NoDeclarations),
                policies: Arc::new(crate::daemon::router::NoPolicies),
                rules: Ok(Definitions::default()),
                standing: Arc::new(standing),
                sanitizer: InForce::default(),
                using: taking_work_until_half(),
            },
        ));
        let hub = hub
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let held = hub.standing();
        assert_eq!(held.names(), ["never-quietly"], "the rules of the scan");
        assert_eq!(hub.using(), &taking_work_until_half());
    }

    /// Rules for using the accounts that are not those of a file without any.
    fn taking_work_until_half() -> Using {
        Using {
            new_sessions_until: hive_core::account::Share::at_most_whole(500_000),
            ..Using::default()
        }
    }

    /// What a scan gives of `sanitizer.toml` is what the sanitizer goes by from then on.
    #[test]
    fn what_a_scan_gives_of_the_file_of_the_sanitizer_is_in_force() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let (hub, _) = hub_of_cache();
        let (sanitizer, ..) = crate::sanitizer::tests::guarding();
        let guards = Arc::new(HomeGuards::new(sanitizer.clone()));
        (hub.lock().unwrap_or_else(PoisonError::into_inner)).guarded_by(sanitizer.clone(), guards);
        for unread in [Some(7), None] {
            runtime.block_on(take_defined(
                &hub,
                Defined {
                    world: hive_api::server::read::World::default(),
                    prices: Some(hive_testkit::runner::bench::prices(Timestamp::MIN)),
                    declarations: Arc::new(hive_store::ingest::attribute::NoDeclarations),
                    policies: Arc::new(crate::daemon::router::NoPolicies),
                    rules: Ok(Definitions::default()),
                    standing: Arc::default(),
                    sanitizer: InForce {
                        unread,
                        ..InForce::default()
                    },
                    using: Using::default(),
                },
            ));
            assert_eq!(sanitizer.unread(), unread);
        }
    }

    /// Looks, as the standing rules are compared, whether anybody holds the lock of the hub. It stands in a
    /// static of its test, since the double of the sanitizer takes a function that holds nothing ([`Says`]).
    struct LooksAtTheLock {
        hub: Mutex<std::sync::Weak<Mutex<Hub<MemoryStore>>>>,
        asked: std::sync::atomic::AtomicUsize,
        held: std::sync::atomic::AtomicUsize,
    }

    impl LooksAtTheLock {
        const fn new() -> Self {
            Self {
                hub: Mutex::new(std::sync::Weak::new()),
                asked: std::sync::atomic::AtomicUsize::new(0),
                held: std::sync::atomic::AtomicUsize::new(0),
            }
        }

        /// Looks at the lock of `hub` from now on.
        fn watches(&self, hub: &Arc<Mutex<Hub<MemoryStore>>>) {
            *self.hub.lock().unwrap_or_else(PoisonError::into_inner) = Arc::downgrade(hub);
        }

        /// One question of the comparison, which finds everything clean.
        fn looks(&self) -> hive_store::contract::Checked {
            let hub = self.hub.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(hub) = hub.upgrade() {
                self.asked.fetch_add(1, Ordering::SeqCst);
                let is_held = hub.try_lock().is_err();
                self.held.fetch_add(usize::from(is_held), Ordering::SeqCst);
            }
            hive_store::contract::Checked::Clean
        }
    }

    /// The hub of a test that serves, over a keeper of its store, whose standing rules ask `sanitizer` as they are
    /// compared.
    fn hub_that_compares(sanitizer: Says) -> Arc<Mutex<Hub<MemoryStore>>> {
        let (hub, _) = hub_over(MemoryStore::new);
        {
            let mut locked = hub.lock().unwrap_or_else(PoisonError::into_inner);
            locked.compare_with(Arc::new(sanitizer));
            let keeper = |store| crate::daemon::keep::InMemory::start(store, QUEUE_OF_JOBS);
            drop(locked.hand_over(keeper).expect("a keeper"));
        }
        hub
    }

    /// A scan that finds the entry of a yes gone has the log say so at once, and not at the next tick of the ends, so that a
    /// daemon that stops before it does not forget the end.
    #[test]
    fn a_scan_that_ends_a_yes_writes_the_end_at_once() {
        use hive_core::id::RANDOM_BYTES;
        use hive_registry::kinds::sanitizer::AllowedText;

        use crate::sanitizer::consent::{self, Spent, Yes};

        let at = Timestamp::MIN;
        let entry = AllowedText {
            pattern: "shop".parse().expect("a name"),
            print: "0".repeat(64).parse().expect("a print"),
            at,
            note: "a test".to_owned(),
            line: 5,
        };
        let yes = Yes::now(&entry, &Spent::default());
        let by = Actor::Person {
            person: PersonId::new(at, [8; RANDOM_BYTES]),
        };
        let given = consent::given((&entry, yes), (by, at), NodeId::new(at, [7; RANDOM_BYTES]));
        let given = serde_json::to_string(&given.expect("an event")).expect("it is JSON");
        let (hub, token) = hub_over(|id| {
            let mut store = MemoryStore::new(id);
            (store.append(vec![given])).expect("the store takes the yes");
            store
        });
        let (sanitizer, ..) = crate::sanitizer::tests::guarding();
        {
            let mut locked = hub.lock().unwrap_or_else(PoisonError::into_inner);
            let guards = Arc::new(HomeGuards::new(sanitizer.clone()));
            locked.guarded_by(sanitizer, guards);
            let keeper = |store| crate::daemon::keep::InMemory::start(store, QUEUE_OF_JOBS);
            drop(locked.hand_over(keeper).expect("a keeper"));
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let mut file = InForce::default();
        file.adds.allowed = vec![entry];
        for (sanitizer, ends) in [(file, 0), (InForce::default(), 1)] {
            runtime.block_on(take_defined(
                &hub,
                Defined {
                    world: hive_api::server::read::World::default(),
                    prices: None,
                    declarations: Arc::new(hive_store::ingest::attribute::NoDeclarations),
                    policies: Arc::new(crate::daemon::router::NoPolicies),
                    rules: Ok(Definitions::default()),
                    standing: Arc::default(),
                    sanitizer,
                    using: Using::default(),
                },
            ));
            let (status, page) = handled(&hub, &token, "/v1/events?kind=secret.allowance_ended");
            assert_eq!(status, 200);
            let page: serde_json::Value = serde_json::from_slice(&page).expect("a page");
            assert_eq!(page["items"].as_array().map(Vec::len), Some(ends), "{page}");
        }
    }

    /// The standing rules of a scan are compared with the confirmed ones with no lock of the hub held. A comparison
    /// under it held every hook for as long as the project files of a session are long.
    #[test]
    fn the_standing_rules_of_a_scan_are_compared_with_no_lock_of_the_hub_held() {
        static LOOKS: LooksAtTheLock = LooksAtTheLock::new();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let hub = hub_that_compares(Says(|_| LOOKS.looks()));
        LOOKS.watches(&hub);
        let asks = "[[rule]]\nname = \"never-quietly\"\nask = {}\n";
        let standing = crate::daemon::inbox::confirmed::Declares::of_files(Some(asks), &[]);
        runtime.block_on(take_defined(
            &hub,
            Defined {
                world: hive_api::server::read::World::default(),
                prices: None,
                declarations: Arc::new(hive_store::ingest::attribute::NoDeclarations),
                policies: Arc::new(crate::daemon::router::NoPolicies),
                rules: Ok(Definitions::default()),
                standing: Arc::new(standing),
                sanitizer: InForce::default(),
                using: Using::default(),
            },
        ));
        let names = |hub: &Arc<Mutex<Hub<MemoryStore>>>| {
            let standing = hub
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .standing();
            standing.names().len()
        };
        assert_eq!(names(&hub), 1, "the rules of the scan");
        assert!(LOOKS.asked.load(Ordering::SeqCst) > 0, "the premise");
        assert_eq!(LOOKS.held.load(Ordering::SeqCst), 0, "asked under the lock");
    }

    /// A question of the inbox waits for the comparison that is due, so that nobody reads or confirms what a
    /// confirmation or a scan changed before. Every other request goes on.
    #[test]
    fn a_question_of_the_inbox_waits_for_the_comparison_and_no_other_request_does() {
        static LOOKS: LooksAtTheLock = LooksAtTheLock::new();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let hub = hub_that_compares(Says(|_| LOOKS.looks()));
        LOOKS.watches(&hub);
        let asks = "[[rule]]\nname = \"never-quietly\"\nask = {}\n";
        let standing = crate::daemon::inbox::confirmed::Declares::of_files(Some(asks), &[]);
        (hub.lock().unwrap_or_else(PoisonError::into_inner)).define_standing(Arc::new(standing));
        let asks_for = |path: &str| {
            let owned = Owned {
                method: "GET".to_owned(),
                path: path.to_owned(),
                query: String::new(),
                headers: Vec::new(),
            };
            let ruled = ruling();
            let since = Since {
                at: ruled.clock.now(),
                most: ruled.most,
            };
            let serving = served(
                Arc::clone(&hub),
                Arc::new(owned),
                Vec::new(),
                None,
                (ruled, since),
                (UNASKED.clone(), None),
            );
            assert!(runtime.block_on(serving).is_some(), "{path} is answered");
            hub.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .rules_are_due()
        };
        assert!(asks_for("/v1/sessions"));
        assert!(asks_for("/v1/inboxes"));
        assert_eq!(LOOKS.asked.load(Ordering::SeqCst), 0, "nobody compares yet");
        assert!(!asks_for("/v1/inbox/rules/declared"));
        assert!(LOOKS.asked.load(Ordering::SeqCst) > 0, "it is compared");
        assert_eq!(LOOKS.held.load(Ordering::SeqCst), 0, "asked under the lock");
    }

    /// Whoever comes while the rules are compared waits for that comparison, and none of them starts one more or
    /// holds a thread. A flood of hooks would otherwise take every thread on which the hub answers.
    #[test]
    fn one_comparison_is_made_at_a_time_and_whoever_waits_for_it_holds_no_thread() {
        // Two threads that may block: one is the comparison's, and the other answers.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .max_blocking_threads(2)
            .enable_all()
            .build()
            .expect("a runtime");
        let hub = hub_that_compares(Says(|_| hive_store::contract::Checked::Clean));
        let asks = "[[rule]]\nname = \"never-quietly\"\nask = {}\n";
        let standing = crate::daemon::inbox::confirmed::Declares::of_files(Some(asks), &[]);
        let locked = || hub.lock().unwrap_or_else(PoisonError::into_inner);
        locked().define_standing(Arc::new(standing));
        assert!(locked().rules_are_left());
        runtime.block_on(async {
            let turn = locked().turn_to_compare();
            let turn = turn.lock_owned().await;
            assert!(!locked().rules_are_left(), "somebody compares");
            let waits = |_| {
                tokio::spawn({
                    let hub = Arc::clone(&hub);
                    async move { compare_rules(&hub).await }
                })
            };
            // Whoever came for the turn holds it by a count, so all eight are there once that is up by eight.
            let turns = locked().turn_to_compare();
            let nobody = Arc::strong_count(&turns);
            let waiting: Vec<_> = (0..8).map(waits).collect();
            let answers = async {
                while Arc::strong_count(&turns) < nobody + waiting.len() {
                    tokio::task::yield_now().await;
                }
                // Each answer lets them go on, so whoever would hold a thread does so before the last one.
                for _ in 0..8 {
                    let due = on_the_hub_alone(&hub, |hub| hub.rules_are_due()).await;
                    assert_eq!(due, Some(true), "nothing is compared");
                }
            };
            tokio::select! {
                () = answers => {}
                () = Deadline::after(WAIT) => panic!("whoever waits holds a thread"),
            }
            drop(turn);
            for one in waiting {
                one.await.expect("the comparison ends");
            }
        });
        assert!(!locked().rules_are_due() && !locked().rules_are_left());
    }

    /// A scan that changes the price table has the projections rebuilt from the log on the reader
    /// apart of the hub with no lock of the hub held, and then swapped in, so that no request waits
    /// for a read of the whole log. A rebuild under the lock held every request of the daemon for
    /// as long as the log is long.
    #[test]
    fn a_new_price_table_rebuilds_the_projections_with_no_lock_of_the_hub_held() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let (hub, token) = hub_of_cache();
        let (reads, held) = Watching::reads_apart_of(&hub);
        let before = handled(&hub, &token, "/v1/sessions");
        runtime.block_on(take_defined(
            &hub,
            Defined {
                world: hive_api::server::read::World::default(),
                prices: Some(hive_testkit::runner::bench::prices(Timestamp::MIN)),
                declarations: Arc::new(hive_store::ingest::attribute::NoDeclarations),
                policies: Arc::new(crate::daemon::router::NoPolicies),
                rules: Ok(Definitions::default()),
                standing: Arc::default(),
                sanitizer: InForce::default(),
                using: Using::default(),
            },
        ));
        let after = handled(&hub, &token, "/v1/sessions");
        assert!(
            reads.load(Ordering::SeqCst) > 0,
            "the projections were rebuilt on the reader apart"
        );
        assert_eq!(
            held.load(Ordering::SeqCst),
            0,
            "no read of the rebuild under the lock of the hub"
        );
        assert_eq!((before.0, after.0), (200, 200));
        assert_ne!(
            before.1, after.1,
            "the rebuilt projections price the sessions"
        );
    }

    /// A list of the events reads its page on the reader apart of the hub with no lock of the hub
    /// held, and takes the lock only for what the views say of what it read: its answer is the
    /// answer of the hub in place. A list read under the lock held every request of the daemon
    /// while it passed the log.
    #[test]
    fn a_list_of_the_events_reads_its_page_with_no_lock_of_the_hub_held() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let (hub, token) = hub_of_cache();
        let page = page_of(&hub, &token, PORT);
        let (reads, held) = Watching::reads_apart_of(&hub);
        let targets = ["/v1/events?kind=later.none", "/v1/events?limit=50"];
        let mut through = Vec::new();
        for target in targets {
            let request = axum::http::Request::builder()
                .method("GET")
                .uri(target)
                .header("Host", format!("127.0.0.1:{PORT}"))
                .header("Authorization", page.as_str())
                .body(Body::empty())
                .expect("a request");
            let proof = ProofKey::from_bytes([3; 32]);
            let (status, body) = runtime.block_on(async {
                let served = answer(&hub, &proof, &Stop::default(), &None, ruling(), request).await;
                let status = served.status().as_u16();
                let body = axum::body::to_bytes(served.into_body(), usize::MAX)
                    .await
                    .expect("the body of the answer");
                (status, body.to_vec())
            });
            through.push((status, body));
        }
        assert!(
            reads.load(Ordering::SeqCst) >= targets.len(),
            "each page was read on the reader apart"
        );
        assert_eq!(
            held.load(Ordering::SeqCst),
            0,
            "no read of a list under the lock of the hub"
        );
        for (target, answered) in targets.into_iter().zip(through) {
            assert_eq!(
                answered,
                handled(&hub, &token, target),
                "{target}: the answer of the hub in place"
            );
        }
    }

    /// A daemon of a test that serves on a thread until the sender is dropped or sends, and the
    /// channel on which the thread says how its serving ended.
    fn serving(started: Started) -> (oneshot::Sender<()>, mpsc::Receiver<io::Result<()>>) {
        serving_within(started, Bounds::DAEMON)
    }

    /// A daemon of a test that serves within `bounds`, as [`serving`] does.
    fn serving_within(
        started: Started,
        bounds: Bounds,
    ) -> (oneshot::Sender<()>, mpsc::Receiver<io::Result<()>>) {
        let (stop, stops) = oneshot::channel::<()>();
        let (ended, end) = mpsc::channel();
        thread::spawn(move || {
            let served = serve_within(
                started,
                async move {
                    let _ = stops.await;
                },
                bounds,
            );
            let _ = ended.send(served);
        });
        (stop, end)
    }

    /// A bound that no test reaches: an hour.
    const NEVER: Duration = Duration::from_secs(3600);

    /// A bound that a test waits for: a fraction of a second, far below [`WAIT`].
    const SHORT: Duration = Duration::from_millis(200);

    /// Stops a daemon of a test, and waits within [`WAIT`], a channel timeout, until its serving
    /// ended well.
    fn stop_serving(stop: oneshot::Sender<()>, end: &mpsc::Receiver<io::Result<()>>) {
        let _ = stop.send(());
        end.recv_timeout(WAIT)
            .unwrap_or_else(|why| {
                panic!("the serving did not end within {WAIT:?} of the stop: {why}")
            })
            .unwrap_or_else(|why| panic!("the serving ended badly: {why}"));
    }

    /// A tick of a wait for a condition, a channel timeout.
    const TICK: Duration = Duration::from_millis(20);

    /// A connection that holds the daemon: it sends the first lines of a head with no token, and
    /// never ends the head.
    fn holding(port: u16) -> TcpStream {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .unwrap_or_else(|why| panic!("no connection to the daemon of the test: {why}"));
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream
            .write_all(
                format!("POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n")
                    .as_bytes(),
            )
            .unwrap_or_else(|why| panic!("the head is not written: {why}"));
        stream
    }

    /// Waits until the daemon of `home` has taken every connection made before this call: it
    /// answers one more request, which the system queued behind them.
    fn taken(home: &TestHome) {
        let answered = Client::find(home.folder())
            .and_then(|client| client.ask("GET", "/v1/installation", b"", WAIT))
            .unwrap_or_else(|why| panic!("the daemon does not answer: {why}"));
        assert_eq!(answered.status, 200, "the request that follows is answered");
    }

    #[test]
    fn api_json_goes_first_at_a_stop() {
        let home = TestHome::new("first").expect("a home of the test");
        let started = started(&home);
        let port = started.port;
        // A grace that the test does not reach: the connection holds the stop until it closes.
        let (stop, served) = serving_within(
            started,
            Bounds {
                head: NEVER,
                grace: NEVER,
                ..Bounds::DAEMON
            },
        );
        let held = holding(port);
        taken(&home);
        let _ = stop.send(());
        let file = home.folder().join(API_FILE);
        let ticks = WAIT.as_millis() / TICK.as_millis();
        let mut gone = false;
        for _ in 0..ticks {
            match served.recv_timeout(TICK) {
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                ended => panic!(
                    "the serving ended while a connection held it, which the stop keeps through its grace: {ended:?}"
                ),
            }
            if !file.exists() {
                gone = true;
                break;
            }
        }
        assert!(
            gone,
            "api.json is still in the home {WAIT:?} after the stop, while a connection holds the daemon: its removal is the first act of every stop (the module doc, The stop)"
        );
        drop(held);
        served
            .recv_timeout(WAIT)
            .unwrap_or_else(|why| {
                panic!("the serving did not end within {WAIT:?} of the close of the last connection: {why}")
            })
            .unwrap_or_else(|why| panic!("the serving ended badly: {why}"));
    }

    /// A request written as it stands, and its whole answer as it came.
    fn raw_answer(port: u16, request: &str) -> Vec<u8> {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .unwrap_or_else(|why| panic!("no connection to the daemon of the test: {why}"));
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream.set_write_timeout(Some(WAIT)).expect("a timeout");
        stream
            .write_all(request.as_bytes())
            .unwrap_or_else(|why| panic!("the request is not written: {why}"));
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        answer
    }

    /// A request written as it stands, and the status and the body of its answer.
    fn raw(port: u16, request: &str) -> (u16, Vec<u8>) {
        let answer = raw_answer(port, request);
        let answered = read_answer(&answer).unwrap_or_else(|| {
            panic!(
                "the answer does not read: {}",
                String::from_utf8_lossy(&answer)
            )
        });
        (answered.status, answered.body)
    }

    #[test]
    fn every_answer_to_a_well_formed_nonce_carries_its_proof_and_no_other_does() {
        let home = TestHome::new("proof").expect("a home of the test");
        let started = started(&home);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let port = started.port;
        let (stop, served) = serving(started);
        let nonce = Nonce::from_bytes([5; 16]);
        let proof = file.proof.prove(&nonce);
        let token = format!("Authorization: Bearer {}\r\n", file.token.as_str());
        let ask = |target: &str, more: &str| {
            let answer = raw_answer(
                port,
                &format!(
                    "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{more}Connection: close\r\n\r\n"
                ),
            );
            let text = String::from_utf8_lossy(&answer).into_owned();
            let status = read_answer(&answer)
                .unwrap_or_else(|| panic!("the answer does not read: {text}"))
                .status;
            (status, proofs_in(&answer))
        };
        let well_formed = format!("{NONCE}: {}\r\n", nonce.text());
        for (case, target, more, status) in [
            (
                "a request that passes",
                "/v1/installation",
                format!("{token}{well_formed}"),
                200,
            ),
            (
                "a request that the door refuses",
                "/v1/installation",
                well_formed.clone(),
                401,
            ),
            (
                "a path of no route",
                "/v1/nothing",
                format!("{token}{well_formed}"),
                404,
            ),
            (
                "the nonce in upper case",
                "/v1/installation",
                format!("{token}{NONCE}: {}\r\n", nonce.text().to_uppercase()),
                200,
            ),
        ] {
            assert_eq!(
                ask(target, &more),
                (status, vec![proof.clone()]),
                "{case} is answered with the proof of its nonce under the key of api.json"
            );
        }
        for (case, more) in [
            ("no nonce", token.clone()),
            (
                "a nonce of 31 digits",
                format!("{token}{NONCE}: {}\r\n", &nonce.text()[..31]),
            ),
            (
                "a nonce that is no number",
                format!("{token}{NONCE}: nonce\r\n"),
            ),
            ("two nonces", format!("{token}{well_formed}{well_formed}")),
        ] {
            assert_eq!(
                ask("/v1/installation", &more),
                (200, Vec::new()),
                "{case}: no proof, and no refusal either"
            );
        }
        stop_serving(stop, &served);
    }

    /// The values of the headers of the proof in the head of an answer as it came.
    fn proofs_in(answer: &[u8]) -> Vec<String> {
        String::from_utf8_lossy(answer)
            .split("\r\n\r\n")
            .next()
            .unwrap_or_default()
            .split("\r\n")
            .filter_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case(PROOF)
                    .then(|| value.trim().to_owned())
            })
            .collect()
    }

    /// A request written as it stands, and its connection with the head of its answer, read up to
    /// the empty line that ends it: a stream sends no end of its body.
    fn head_answer(port: u16, request: &[u8]) -> (TcpStream, Vec<u8>) {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .unwrap_or_else(|why| panic!("no connection to the daemon of the test: {why}"));
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream.set_write_timeout(Some(WAIT)).expect("a timeout");
        stream
            .write_all(request)
            .unwrap_or_else(|why| panic!("the request is not written: {why}"));
        let mut head = Vec::new();
        let mut byte = [0; 1];
        while !head.ends_with(b"\r\n\r\n") {
            match stream.read(&mut byte) {
                Ok(1) => head.push(byte[0]),
                ended => panic!(
                    "the head of the answer ended early ({ended:?}): {}",
                    String::from_utf8_lossy(&head)
                ),
            }
        }
        (stream, head)
    }

    /// The status in the head of an answer.
    fn status_in(head: &[u8]) -> u16 {
        String::from_utf8_lossy(head)
            .split(' ')
            .nth(1)
            .and_then(|status| status.parse().ok())
            .unwrap_or_else(|| panic!("no status: {}", String::from_utf8_lossy(head)))
    }

    /// Every kind of answer that the daemon gives carries the proof of a request with one
    /// well-formed nonce, and no answer carries it to a request with none, with one that is not
    /// well formed, or with two: a whole answer, a refusal of the door, a refusal of the origin, a
    /// path of no route, a file of the web UI, a page that the build does not hold, a page asked
    /// with another method than `GET`, a page of a list, the first answer of a stream, a stream past
    /// the places, a hook, a body over its bound, and the stop.
    #[test]
    fn every_kind_of_answer_carries_the_proof_of_one_well_formed_nonce_and_no_other_does() {
        static ASSETS: &[ui::Asset] = &[
            ui::Asset {
                path: "assets/index-1a2b3c.js",
                bytes: b"export const one = 1;\n",
                content_type: "text/javascript; charset=utf-8",
            },
            ui::Asset {
                path: "index.html",
                bytes: b"<!doctype html><title>Hive</title>\n",
                content_type: "text/html; charset=utf-8",
            },
        ];
        let home = TestHome::new("proof-kinds").expect("a home of the test");
        let started = started(&home);
        started
            .hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .serving(ASSETS);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let port = started.port;
        let (stop, served) = serving(started);
        let nonce = Nonce::from_bytes([9; 16]);
        let proof = file.proof.prove(&nonce);
        let token = format!("Authorization: Bearer {}\r\n", file.token.as_str());
        let well_formed = format!("{NONCE}: {}\r\n", nonce.text());
        // The nonces of a request, and whether its answer carries the proof.
        let nonces = [
            ("one well-formed nonce", well_formed.clone(), true),
            ("no nonce", String::new(), false),
            (
                "a nonce of 31 digits",
                format!("{NONCE}: {}\r\n", &nonce.text()[..31]),
                false,
            ),
            (
                "a nonce that is no number",
                format!("{NONCE}: nonce\r\n"),
                false,
            ),
            ("two nonces", format!("{well_formed}{well_formed}"), false),
        ];
        let input = r#"{"hook_event_name":"SessionStart","session_id":"proven","cwd":"/work/shop","source":"startup"}"#;
        let request = |method: &str, target: &str, more: &str, body: &str| {
            format!(
                "{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .into_bytes()
        };
        let over = |more: &str| {
            format!(
                "POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{more}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                HOOK_MOST + 1
            )
            .into_bytes()
        };
        let mut asked = 0;
        let mut ask = |kind: &str, status: u16, made: &dyn Fn(&str) -> Vec<u8>| {
            let mut held = Vec::new();
            for (case, more, proven) in &nonces {
                let (stream, head) = head_answer(port, &made(more));
                let text = String::from_utf8_lossy(&head).into_owned();
                assert_eq!(status_in(&head), status, "{kind}, {case}: {text}");
                let expected = if *proven {
                    vec![proof.clone()]
                } else {
                    Vec::new()
                };
                assert_eq!(
                    proofs_in(&head),
                    expected,
                    "{kind}, {case}: the proof of the nonce, where it is one and well formed: {text}"
                );
                asked += 1;
                held.push(stream);
            }
            held
        };
        let get = |target: &'static str, credential: bool| {
            let token = token.clone();
            move |more: &str| {
                let credential = if credential { token.as_str() } else { "" };
                request("GET", target, &format!("{credential}{more}"), "")
            }
        };
        ask("a whole answer", 200, &get("/v1/installation", true));
        ask(
            "a refusal of the door",
            401,
            &get("/v1/installation", false),
        );
        ask("a refusal of the origin", 403, &|more: &str| {
            request(
                "GET",
                "/v1/installation",
                &format!("{token}Origin: http://127.0.0.1:1\r\n{more}"),
                "",
            )
        });
        ask("a path of no route", 404, &get("/v1/nothing", true));
        ask("the page at its root", 200, &get("/", false));
        ask("a page asked with POST", 405, &|more: &str| {
            request("POST", "/", more, "")
        });
        ask("the page under /ui/", 200, &get("/ui/runs", false));
        ask(
            "a file under /assets/",
            200,
            &get("/assets/index-1a2b3c.js", false),
        );
        ask(
            "a file that the build does not hold",
            404,
            &get("/assets/missing.js", false),
        );
        ask("a page of a list", 200, &get("/v1/events?limit=10", true));
        ask("a hook", 200, &|more: &str| {
            request(
                "POST",
                "/hooks/claude-code",
                &format!("{token}{more}Content-Type: application/json\r\n"),
                input,
            )
        });
        ask("a hook over its bound", 413, &|more: &str| {
            over(&format!("{token}{more}"))
        });
        // The streams are held open, and as many more as fill the places, so that the next is
        // busy.
        let mut streams = ask(
            "the first answer of a stream",
            200,
            &get("/v1/events/live", true),
        );
        while streams.len() < STREAMS_MOST {
            let (stream, head) = head_answer(port, &get("/v1/events/live", true)(""));
            assert_eq!(
                status_in(&head),
                200,
                "a stream within the places is served"
            );
            streams.push(stream);
        }
        ask(
            "a stream past the places",
            503,
            &get("/v1/events/live", true),
        );
        drop(streams);
        // The stop ends the daemon, and is asked once, with the nonce.
        let (_, head) = head_answer(
            port,
            &request("POST", "/daemon/stop", &format!("{token}{well_formed}"), ""),
        );
        let text = String::from_utf8_lossy(&head).into_owned();
        assert!(
            (200..300).contains(&status_in(&head)),
            "the stop is taken: {text}"
        );
        assert_eq!(
            proofs_in(&head),
            vec![proof.clone()],
            "the stop carries the proof of its nonce: {text}"
        );
        assert_eq!(
            asked,
            14 * nonces.len(),
            "every kind was asked with every nonce"
        );
        stop_serving(stop, &served);
    }

    #[test]
    fn api_json_is_written_after_the_bind_and_removed_at_the_stop() {
        let home = TestHome::new("listen").expect("a home of the test");
        let started = started(&home);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        assert_eq!(file.port, started.port, "api.json names the bound port");
        // The port listens before anything serves: the system takes a connection to a bound
        // socket into its queue.
        drop(
            TcpStream::connect((Ipv4Addr::LOCALHOST, file.port))
                .expect("the port of api.json listens once the file is there"),
        );
        let port = started.port;
        let (stop, served) = serving(started);
        let answered = Client::find(home.folder())
            .and_then(|client| client.ask("GET", "/v1/installation", b"", WAIT))
            .unwrap_or_else(|why| panic!("the daemon does not answer: {why}"));
        assert_eq!(
            answered.status,
            200,
            "{}",
            String::from_utf8_lossy(&answered.body)
        );
        stop_serving(stop, &served);
        assert!(
            !home.folder().join(API_FILE).exists(),
            "api.json is removed at the stop"
        );
        assert!(
            TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), WAIT)
                .is_err(),
            "nothing listens at the port after the stop"
        );
    }

    #[test]
    fn a_hook_over_the_bound_is_refused_after_the_door() {
        let home = TestHome::new("bound").expect("a home of the test");
        let started = started(&home);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let port = started.port;
        let (stop, served) = serving(started);
        let over = HOOK_MOST + 1;
        let head = |authorization: &str| {
            format!(
                "POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{authorization}Content-Type: application/json\r\nContent-Length: {over}\r\nConnection: close\r\n\r\n"
            )
        };
        let token = format!("Authorization: Bearer {}\r\n", file.token.as_str());
        let (status, body) = raw(port, &head(&token));
        assert_eq!(
            status,
            413,
            "a hook over the bound is too large: {}",
            String::from_utf8_lossy(&body)
        );
        let (status, _) = raw(port, &head(""));
        assert_eq!(
            status, 401,
            "the door comes first: a hook over the bound without the token is not admitted"
        );
        stop_serving(stop, &served);
    }

    /// The bodies that reached an adapter or a receiver of a test, in their order.
    type Notes = Arc<Mutex<Vec<Vec<u8>>>>;

    /// A receiver of the telemetry of Claude Code that notes each body that reaches it and reads
    /// none, so that each is answered `400`.
    struct ReadsNone(Notes);

    impl Receiver for ReadsNone {
        fn harness(&self) -> &str {
            "claude-code"
        }

        fn takes(&self, _: Signal, _: &str) -> Result<(), NotReceived> {
            Ok(())
        }

        fn receive(&self, body: &[u8], _: &Cx<'_>) -> Result<Received, NotReceived> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(body.to_vec());
            Err(NotReceived::Body(
                "the receiver of the test reads no body".to_owned(),
            ))
        }
    }

    /// Lets the hub of `started` take telemetry of Claude Code through [`ReadsNone`], and gives
    /// what reaches it.
    fn receiving(started: &Started) -> Notes {
        let notes = Notes::default();
        started
            .hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .receiving(Arc::new(ReadsNone(Arc::clone(&notes))));
        notes
    }

    /// The adapter of Claude Code, which notes the bytes of each input that reaches it.
    struct Noting {
        adapter: ClaudeCode,
        notes: Notes,
    }

    impl Adapter for Noting {
        fn declaration(&self) -> &Declaration {
            self.adapter.declaration()
        }

        fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
            self.notes
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(input.bytes.to_vec());
            self.adapter.observe(input, cx)
        }

        fn reply(&self, point: Point, answer: &RuleAnswer, tested: Option<&Tested>) -> Vec<u8> {
            self.adapter.reply(point, answer, tested)
        }

        fn control(&self) -> Option<&dyn Control> {
            self.adapter.control()
        }
    }

    /// The body of a request is read up to the bound of its path and no further: a body in chunks
    /// that passes the bound by a byte and never ends is answered at once, where a route read up to
    /// the bound of a hook waited for megabytes that never came. The deadline of a body is never
    /// reached here, so only the bound answers.
    #[test]
    fn a_body_is_read_up_to_the_bound_of_its_path_and_answered_there() {
        let home = TestHome::new("bound-of-path").expect("a home of the test");
        let started = started(&home);
        receiving(&started);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let port = started.port;
        let (stop, served) = serving_within(
            started,
            Bounds {
                body: NEVER,
                ..Bounds::DAEMON
            },
        );
        let token = format!("Authorization: Bearer {}\r\n", file.token.as_str());
        for (method, path, credential, bound, refused) in [
            ("POST", "/v1/open", token.as_str(), BODY_MOST + 1, true),
            (
                "POST",
                "/hooks/claude-code",
                token.as_str(),
                HOOK_MOST,
                true,
            ),
            (
                "POST",
                "/statusline/claude-code",
                token.as_str(),
                HOOK_MOST,
                true,
            ),
            (
                "POST",
                "/telemetry/claude-code/v1/logs",
                token.as_str(),
                TELEMETRY_MOST,
                true,
            ),
            // A page takes no body and reads none past the bound of the API.
            ("GET", "/", "", BODY_MOST + 1, false),
        ] {
            let mut stream = connected(port);
            stream.set_write_timeout(Some(WAIT)).expect("a timeout");
            let over = bound + 1;
            stream
                .write_all(
                    format!(
                        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{credential}Content-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n{over:x}\r\n"
                    )
                    .as_bytes(),
                )
                .and_then(|()| stream.write_all(&vec![b' '; over]))
                .and_then(|()| stream.write_all(b"\r\n"))
                .unwrap_or_else(|why| panic!("{method} {path}: the body is not written: {why}"));
            let answer = next_answer(&stream);
            let status = read_answer(&answer).map(|answered| answered.status);
            if refused {
                assert_eq!(
                    status,
                    Some(413),
                    "{method} {path}: a body past the bound of its path is too large: {}",
                    String::from_utf8_lossy(&answer)
                );
            } else {
                assert!(
                    status.is_some_and(|status| status != 413),
                    "{method} {path}: a page is answered as a page: {}",
                    String::from_utf8_lossy(&answer)
                );
            }
        }
        stop_serving(stop, &served);
    }

    /// The bound of the API bounds no hook, status line or telemetry: each reads a body longer than
    /// it whole and is not refused as too large.
    #[test]
    fn a_hook_a_status_line_and_telemetry_take_a_body_past_the_bound_of_the_api() {
        let home = TestHome::new("past-the-api").expect("a home of the test");
        let given = Notes::default();
        let started = started_reading(
            &home,
            Arc::new(Noting {
                adapter: ClaudeCode::observing(),
                notes: Arc::clone(&given),
            }),
        );
        let received = receiving(&started);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let port = started.port;
        let (stop, served) = serving(started);
        let padded = |text: &str| {
            let mut body = text.to_owned();
            body.push_str(&" ".repeat(BODY_MOST + 2 - text.len()));
            body
        };
        let line = r#"{"session_id":"long","model":{"display_name":"a model"}}"#;
        for (path, body, notes) in [
            ("/hooks/claude-code", padded(&session_start("long")), &given),
            ("/statusline/claude-code", padded(line), &given),
            ("/telemetry/claude-code/v1/logs", padded("{}"), &received),
        ] {
            let (status, answer) = raw(
                port,
                &format!(
                    "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    file.token.as_str(),
                    body.len()
                ),
            );
            let said = String::from_utf8_lossy(&answer);
            assert_ne!(status, 413, "{path}: {said}");
            let reached = notes.lock().unwrap_or_else(PoisonError::into_inner).pop();
            assert!(
                reached.as_deref() == Some(body.as_bytes()),
                "{path}: the body of {} bytes reaches its reader whole ({status}: {said})",
                body.len()
            );
        }
        stop_serving(stop, &served);
    }

    /// The adapter of Claude Code, whose observation of each input says that it began and then
    /// waits until the test lets it go: the job of a hook holds the writer of the store meanwhile,
    /// as a slow commit does.
    struct Slow {
        adapter: ClaudeCode,
        began: Mutex<mpsc::Sender<()>>,
        released: Mutex<mpsc::Receiver<()>>,
    }

    impl Adapter for Slow {
        fn declaration(&self) -> &Declaration {
            self.adapter.declaration()
        }

        fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
            let _ = self
                .began
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .send(());
            let _ = self
                .released
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .recv_timeout(WAIT);
            self.adapter.observe(input, cx)
        }

        fn reply(&self, point: Point, answer: &RuleAnswer, tested: Option<&Tested>) -> Vec<u8> {
            self.adapter.reply(point, answer, tested)
        }

        fn control(&self) -> Option<&dyn Control> {
            self.adapter.control()
        }
    }

    /// A daemon of a test started as [`started`] starts one, its store on SQLite in the home and
    /// handed to its writer thread, and its `api.json` written, whose hub reads the hooks of
    /// Claude Code through `adapter` alone.
    fn started_reading(home: &TestHome, adapter: Arc<dyn Adapter>) -> Started {
        started_reading_queued(home, adapter, QUEUE_OF_JOBS)
    }

    /// A daemon of a test started as [`started_reading`] starts one, whose writer of the store
    /// takes at most `queue` jobs into its queue.
    fn started_reading_queued(
        home: &TestHome,
        adapter: Arc<dyn Adapter>,
        queue: NonZeroUsize,
    ) -> Started {
        started_reading_kept(home, adapter, |store| Log::start(store, queue))
    }

    /// A daemon of a test started as [`started_reading`] starts one, whose store `keep` hands to
    /// the keeper that it starts, with the writer thread of the store.
    fn started_reading_kept<K>(
        home: &TestHome,
        adapter: Arc<dyn Adapter>,
        keep: impl FnOnce(SqliteStore) -> io::Result<(K, Running)>,
    ) -> Started
    where
        K: Keeper<Writer = SqliteStore>,
    {
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let clock: Arc<dyn Clock> = Arc::new(SimulatedClock::new(at));
        let entropy: Arc<dyn Entropy> = Arc::new(SeededEntropy::new(7));
        let made = || draw(clock.as_ref(), entropy.as_ref()).expect("seeded entropy draws");
        let lock = HomeLock::take(home.folder()).expect("the lock of the home of the test");
        let ids = Home {
            node: made().id(NodeId::new),
            person: made().id(PersonId::new),
            unfiled: made().id(ProjectId::new),
        };
        let store = SqliteStore::open(
            home.folder(),
            made(),
            &Roots::of_this_process(),
            crate::cli::db::pause(),
        )
        .expect("the store of the test opens")
        .store;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port of the system");
        let port = listener.local_addr().expect("the bound address").port();
        let token = Token::from_bytes([7; 32]);
        let proof = ProofKey::from_bytes([3; 32]);
        let person = Actor::Person { person: ids.person };
        let mut hub = Hub::with(
            Parts {
                store,
                ingest: Ingest::new(ids),
                adapters: vec![adapter],
                door: Door::new(port, token.clone(), person, Vec::new()),
                installation: InstallationFacts {
                    node: ids.node,
                    person: ids.person,
                    zone: "UTC".to_owned(),
                },
                clock,
                entropy,
                diagnostics: Diagnostics::new().0,
            },
            Given {
                token: Some(token.clone()),
                ..Given::default()
            },
        );
        let running = hub.hand_over(keep).expect("the writer of the store starts");
        write_api_file(
            home.folder(),
            &ApiFile {
                api: MAJOR,
                port,
                token: token.clone(),
                proof: proof.clone(),
            },
        )
        .expect("api.json is written");
        Started {
            listener,
            hub: Arc::new(Mutex::new(hub)),
            running,
            home: home.folder().to_owned(),
            port,
            proof,
            lock,
            took: Took::Picked(port),
            diagnostics: Diagnostics::new().0,
            token,
            watching: None,
            places: Places::default(),
        }
    }

    /// A feed of a live stream that sends each newest position of the log that its stream was
    /// woken with, and has nothing to give: what the growth of the log tells a stream.
    struct Told(Mutex<mpsc::Sender<Option<Position>>>);

    impl Feed for Told {
        fn next(&self, _: &mut Stream, newest: Option<&Position>) -> Result<Next, StoreError> {
            let _ = self
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .send(newest.copied());
            Ok(Next::Wait)
        }
    }

    /// Whether `holds` comes to hold within [`WAIT`], looked at every [`TICK`], a channel
    /// timeout.
    fn comes(mut holds: impl FnMut() -> bool) -> bool {
        let (_ticking, ticks) = mpsc::channel::<()>();
        for _ in 0..WAIT.as_millis() / TICK.as_millis() {
            if holds() {
                return true;
            }
            let _ = ticks.recv_timeout(TICK);
        }
        holds()
    }

    /// A hook whose client goes while its job holds the writer of the store is kept all the same,
    /// and once it is, the views catch up with it and the live streams wake to it: neither depends
    /// on a client that is still there to read the answer.
    #[test]
    fn a_hook_whose_client_goes_during_a_slow_commit_still_moves_the_views_and_wakes_the_streams() {
        let home = TestHome::new("client-goes").expect("a home of the test");
        let (began, beginning) = mpsc::channel();
        let (release, released) = mpsc::channel();
        let slow = Slow {
            adapter: ClaudeCode::observing(),
            began: Mutex::new(began),
            released: Mutex::new(released),
        };
        let started = started_reading(&home, Arc::new(slow));
        let (hub, port, token) = (
            Arc::clone(&started.hub),
            started.port,
            started.token.clone(),
        );
        let host = format!("127.0.0.1:{port}");
        let bearer = format!("Bearer {}", token.as_str());
        // A live stream that waits for the log to grow, as one that a client holds open.
        let (stream, place, watch) = {
            let mut hub = hub.lock().unwrap_or_else(PoisonError::into_inner);
            let Served::Stream(stream) = hub.serve(&Request {
                method: "GET",
                path: "/v1/events/live",
                query: "",
                headers: &[("Host", &host), ("Authorization", &bearer)],
                body: b"",
            }) else {
                panic!("the live stream is a stream");
            };
            let place = hub.place().expect("a place for the stream");
            (stream, place, hub.watch())
        };
        let (told, telling) = mpsc::channel();
        let mut live = Live::new(stream, Arc::new(Told(Mutex::new(told))), watch, place);
        let streaming = thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("a runtime of the stream")
                .block_on(async move { while live.next_frame().await.is_some() {} });
        });
        let (stop, served) = serving(started);
        let input = r#"{"hook_event_name":"SessionStart","session_id":"gone","cwd":"/work/shop","source":"startup"}"#;
        let mut client = connected(port);
        client
            .write_all(
                format!(
                    "POST /hooks/claude-code HTTP/1.1\r\nHost: {host}\r\nAuthorization: {bearer}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{input}",
                    input.len()
                )
                .as_bytes(),
            )
            .unwrap_or_else(|why| panic!("the hook is not written: {why}"));
        beginning
            .recv_timeout(WAIT)
            .expect("the job of the hook runs on the writer of the store");
        // The client goes while its job holds the writer, as a shim whose time ran out does: the
        // daemon reads the end of the connection and drops the request.
        client
            .shutdown(Shutdown::Write)
            .unwrap_or_else(|why| panic!("the client does not go: {why}"));
        let rest = rest_of(&client).unwrap_or_else(|why| {
            panic!("the daemon holds the connection of a client that went: {why}")
        });
        assert!(
            rest.is_empty(),
            "a client that went is given no answer: {}",
            String::from_utf8_lossy(&rest)
        );
        drop(release);
        let reached = || hub.lock().unwrap_or_else(PoisonError::into_inner).reached();
        assert!(
            comes(|| reached().is_some()),
            "the views are still behind the log {WAIT:?} after the job of a hook whose client went was kept: the catch up after a job runs whether or not its client is still there"
        );
        let mut woken = false;
        for _ in 0..WAIT.as_millis() / TICK.as_millis() {
            match telling.recv_timeout(TICK) {
                Ok(Some(newest)) => {
                    assert_eq!(
                        Some(newest),
                        reached(),
                        "the stream wakes to what the views reflect"
                    );
                    woken = true;
                    break;
                }
                Ok(None) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        assert!(
            woken,
            "a live stream was not woken to the job of a hook whose client went"
        );
        stop_serving(stop, &served);
        streaming.join().expect("the stream ends at the stop");
    }

    /// A body that comes as the test sends it, in pieces over a channel, and ends when the test
    /// drops the sender.
    struct Pieces(tokio::sync::mpsc::Receiver<Vec<u8>>);

    impl futures_core::Stream for Pieces {
        type Item = Result<Vec<u8>, io::Error>;

        fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
            self.0.poll_recv(cx).map(|piece| piece.map(Ok))
        }
    }

    /// A hook whose request ends while the call on the hub that hands its job over to the writer
    /// still runs, as one does whose client goes at that moment, still has its job answered: the
    /// views catch up with it. The test holds the lock of the hub once the request passed the door,
    /// so that the call waits for it, ends the request there, and lets the call go on: the job is
    /// handed over when nothing that the request awaits is left to wait for it.
    #[test]
    fn a_hook_whose_request_ends_as_its_job_is_handed_over_still_moves_the_views() {
        let home = TestHome::new("handed-over").expect("a home of the test");
        let started = started_reading(&home, Arc::new(ClaudeCode::observing()));
        let hub = Arc::clone(&started.hub);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let input = session_start("handed-over");
        let (piece, pieces) = tokio::sync::mpsc::channel(1);
        let pace = Pace::default();
        let mut request = axum::extract::Request::builder()
            .method("POST")
            .uri("/hooks/claude-code")
            .header("Host", format!("127.0.0.1:{}", started.port))
            .header(
                "Authorization",
                format!("Bearer {}", started.token.as_str()),
            )
            .header("Content-Type", "application/json")
            .header("Content-Length", input.len())
            .body(Body::from_stream(Pieces(pieces)))
            .expect("a request of the test");
        request.extensions_mut().insert(ConnectInfo(pace.clone()));
        let asking = runtime.spawn({
            let (hub, proof) = (Arc::clone(&hub), started.proof.clone());
            async move { answer(&hub, &proof, &Stop::default(), &None, ruling(), request).await }
        });
        assert!(
            comes(|| phase(pace.now()) == Phase::Body),
            "the hook passes the door and waits for its body"
        );
        let held = hub.lock().unwrap_or_else(PoisonError::into_inner);
        piece
            .blocking_send(input.into_bytes())
            .expect("the body of the hook is sent");
        drop(piece);
        assert!(
            comes(|| phase(pace.now()) == Phase::Answer),
            "the hook reads its body and calls on the hub, which waits for the lock that the test holds"
        );
        asking.abort();
        let ended = runtime.block_on(asking);
        assert!(
            ended.is_err_and(|ended| ended.is_cancelled()),
            "the request ends while its call on the hub waits"
        );
        drop(held);
        let reached = || hub.lock().unwrap_or_else(PoisonError::into_inner).reached();
        assert!(
            comes(|| reached().is_some()),
            "the views are still behind the log {WAIT:?} after the job of a hook whose request ended as the job was handed over: the task that waits for the job and answers it is spawned with the hand over, not after it (the module doc, The serving)"
        );
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
    }

    /// The input of the start of the session `session` of Claude Code, as its hook gives it.
    fn session_start(session: &str) -> String {
        session_start_from(session, "startup")
    }

    /// The input of the start of the session `session` of Claude Code from the source `source`,
    /// as its hook gives it.
    fn session_start_from(session: &str, source: &str) -> String {
        format!(
            r#"{{"hook_event_name":"SessionStart","session_id":"{session}","cwd":"/work/shop","source":"{source}"}}"#
        )
    }

    /// The input of a hook of the worker `w1` of the session `session` of Claude Code at
    /// `point`, `SubagentStart` or `SubagentStop`.
    fn of_worker(point: &str, session: &str) -> String {
        format!(
            r#"{{"hook_event_name":"{point}","session_id":"{session}","agent_id":"w1","agent_type":"Explore"}}"#
        )
    }

    /// The input of the end of the session `session` of Claude Code, as its hook gives it.
    fn session_end(session: &str) -> String {
        format!(r#"{{"hook_event_name":"SessionEnd","session_id":"{session}","reason":"other"}}"#)
    }

    /// The kinds of the events on a page of the log that are among `kinds`, in the order of the
    /// log.
    fn in_order(page: &[u8], kinds: &[&str]) -> Vec<String> {
        let page: serde_json::Value =
            serde_json::from_slice(page).expect("the page of the log reads");
        page["items"]
            .as_array()
            .expect("the items of a page")
            .iter()
            .filter_map(|item| item["event"]["kind"].as_str())
            .filter(|kind| kinds.contains(kind))
            .map(str::to_owned)
            .collect()
    }

    /// The events of `kind` on a page of the log, as a client reads them.
    fn of_kind(page: &[u8], kind: &str) -> Vec<serde_json::Value> {
        let page: serde_json::Value =
            serde_json::from_slice(page).expect("the page of the log reads");
        page["items"]
            .as_array()
            .expect("the items of a page")
            .iter()
            .filter(|item| item["event"]["kind"] == kind)
            .map(|item| item["event"].clone())
            .collect()
    }

    /// A hook that the ingest refuses in a way that the same input always gives is answered `400`
    /// and not as a fault of the store, so the drain of the spool moves its file to `unread/` and
    /// takes the hooks behind it, which a `500` held behind it at every drain: here other runs of
    /// the project hold both names that its run would take.
    #[test]
    fn a_spooled_hook_that_the_ingest_always_refuses_moves_aside_and_the_hooks_behind_it_are_taken()
    {
        // The run that the session `crowded` opens, and the name that it takes, in a home whose
        // first start draws the ids that the home of the test draws.
        let scratch = TestHome::new("crowded-run").expect("a home of the test");
        let first = started(&scratch);
        let crowded = session_start("crowded");
        let (status, _) = asked(&first, "POST", "/hooks/claude-code", crowded.as_bytes());
        assert_eq!(
            status, 200,
            "the session opens its run where no name is held"
        );
        let (_, page) = asked(&first, "GET", "/v1/events?limit=1000", b"");
        stop(first).expect("the daemon stops");
        let opened = of_kind(&page, "run.started");
        let (Some(run), Some(name)) = (
            opened.first().and_then(|event| event["run"].as_str()),
            opened
                .first()
                .and_then(|event| event["data"]["name"].as_str()),
        ) else {
            panic!("the session opened one run: {opened:?}");
        };
        let own: String = run
            .chars()
            .filter(char::is_ascii_hexdigit)
            .take(8)
            .collect();
        // In the home of the test, another run holds both names that the run would take.
        let home = TestHome::new("crowded").expect("a home of the test");
        stop(started(&home)).expect("the daemon stops");
        let ids = ids::read_ids(home.folder())
            .expect("the ids of the home read")
            .expect("the first start keeps the ids of the home");
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let mut store = SqliteStore::open(
            home.folder(),
            draw(&SimulatedClock::new(at), &SeededEntropy::new(9)).expect("a draw"),
            &Roots::of_this_process(),
            crate::cli::db::pause(),
        )
        .expect("the store of the home opens")
        .store;
        let other = RunId::new(at, [0x77; hive_core::id::RANDOM_BYTES]);
        for held in [name.to_owned(), format!("{name}-{own}")] {
            let held: RunName = held.parse().expect("the name of a run");
            assert_eq!(
                store
                    .claim(ids.unfiled, &held, other)
                    .expect("the store claims"),
                Claim::Held
            );
        }
        store.close().expect("the store closes");
        // The spool holds the hook of `crowded` first, and a hook of another session behind it.
        for (n, input) in [(1_u8, crowded.clone()), (2, session_start("roomy"))] {
            let kept = spool::keep(
                home.folder(),
                "claude-code",
                &stamp_of(n),
                input.as_bytes(),
                &spool::BOUND,
            );
            assert!(matches!(kept, Ok(spool::Kept::File(_))), "{kept:?}");
        }
        let started = started(&home);
        let (port, token) = (started.port, started.token.clone());
        let (stop, served) = serving(started);
        assert!(
            comes(|| spool::waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty())),
            "the spool still holds hooks {WAIT:?} after the start: a hook that the ingest always refuses holds the hooks behind it where it is answered as a fault of the store"
        );
        let unread = home.folder().join(SPOOL).join("claude-code").join(UNREAD);
        assert_eq!(
            std::fs::read_dir(&unread).map(Iterator::count).ok(),
            Some(1),
            "the file of the refused hook lies in {UNREAD}/"
        );
        let log = Client::find(home.folder())
            .and_then(|client| client.ask("GET", "/v1/events?limit=1000", b"", WAIT))
            .unwrap_or_else(|why| panic!("the daemon does not answer: {why}"));
        assert_eq!(
            of_kind(&log.body, "run.started").len(),
            1,
            "the hook behind the refused one opened its run, and the refused one none"
        );
        let (status, body) = raw(
            port,
            &format!(
                "POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{crowded}",
                token.as_str(),
                crowded.len()
            ),
        );
        assert_eq!(
            status,
            400,
            "the hook posted again is refused for what it gives: {}",
            String::from_utf8_lossy(&body)
        );
        stop_serving(stop, &served);
    }

    /// The time of an answer of the rules in a test: a clock that stands, and a bound that no test
    /// reaches.
    fn ruling() -> Ruling {
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        Ruling {
            clock: Arc::new(SimulatedClock::new(at)),
            most: NEVER,
            steer: NEVER,
            doors: doors(None),
        }
    }

    /// Posts the input of a hook, and gives the channel on which its status and its answer come.
    type Post = Box<dyn Fn(Vec<u8>) -> mpsc::Receiver<(u16, String)>>;

    /// The serving of a daemon of a test, as [`serving`] gives it.
    type Serves = (oneshot::Sender<()>, mpsc::Receiver<io::Result<()>>);

    /// A daemon of a test that serves within `bounds` the hooks of the fake harness, whose store
    /// holds its syncs until the test lets them go, and whose rules refuse a call of `Bash` and add
    /// context to one of `Read`: what holds the syncs, a post of a hook, and the serving.
    fn deciding(home: &TestHome, bounds: Bounds) -> (Holding<Log>, Post, Serves) {
        use super::super::hub::asked::{WITHIN, no_bash_and_context_to_read};

        let mut held = None;
        let started = started_reading_kept(
            home,
            Arc::new(hive_testkit::fake::adapter::NativeAdapter::observing(
                hive_testkit::fake::adapter::kit_harness(),
            )),
            |store| {
                let (log, running) = Log::start(store, QUEUE_OF_JOBS)?;
                let holding = Holding::over(log);
                held = Some(holding.clone());
                Ok((holding, running))
            },
        );
        started
            .hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .ruled_by(no_bash_and_context_to_read(home), WITHIN);
        let (port, token) = (started.port, started.token.clone());
        let post: Post = Box::new(move |input: Vec<u8>| {
            let input = String::from_utf8(input).expect("an input of text");
            let request = format!(
                "POST /hooks/hive-fake HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{input}",
                token.as_str(),
                input.len()
            );
            let (answered, answer) = mpsc::channel();
            thread::spawn(move || {
                let (status, body) = raw(port, &request);
                let body = String::from_utf8(body).expect("an answer of text");
                let _ = answered.send((status, body));
            });
            answer
        });
        let holding = held.expect("the keeper of the test starts");
        (holding, post, serving_within(started, bounds))
    }

    /// An answer that holds a call back goes to the harness while the sync of its decision is held
    /// open, and asks for no wait (`hub.rs`, The rules): the harness runs a call whose refusal came
    /// too late. So does the answer to a call that no rule matched.
    #[test]
    fn an_answer_that_holds_a_call_back_waits_for_no_sync() {
        use super::super::hub::asked::{WHY, before_call};

        let home = TestHome::new("decided-refused").expect("a home of the test");
        let bounds = Bounds {
            ruled: NEVER,
            ..Bounds::DAEMON
        };
        let (holding, post, (stop, served)) = deciding(&home, bounds);
        let before = holding.waiting();
        for (ms, tool) in [(1_000, "Bash"), (2_000, "Glob")] {
            let (status, body) = post(before_call(ms, tool))
                .recv_timeout(WAIT)
                .expect("the hook is answered while the sync is held");
            assert_eq!(status, 200, "{body}");
            assert_eq!(body.contains(WHY), tool == "Bash", "{tool}: {body}");
        }
        assert_eq!(holding.waiting(), before, "nothing waits for a sync");
        stop_serving(stop, &served);
    }

    /// An answer by which a rule lets a call go on waits for the sync of its decision, and ends its
    /// wait where the sync fails, and where its bound passes while the sync is held open.
    #[test]
    fn an_answer_that_lets_a_call_go_on_waits_for_the_sync_within_its_bound() {
        use super::super::hub::asked::{ADDED, before_call};

        let home = TestHome::new("decided-synced").expect("a home of the test");
        let bounds = Bounds {
            ruled: NEVER,
            ..Bounds::DAEMON
        };
        let (holding, post, (stop, served)) = deciding(&home, bounds);
        for (ms, synced) in [(1_000, true), (2_000, false)] {
            let before = holding.waiting();
            let answer = post(before_call(ms, "Read"));
            assert!(
                comes(|| holding.waiting() > before),
                "the decision waits for a sync of the store"
            );
            assert!(
                matches!(answer.try_recv(), Err(mpsc::TryRecvError::Empty)),
                "the answer waits for the sync"
            );
            if synced {
                holding.sync();
            } else {
                holding.fail();
            }
            let (status, body) = answer.recv_timeout(WAIT).expect("the hook is answered");
            assert_eq!(status, 200, "{body}");
            assert!(body.contains(ADDED), "the context of the rule: {body}");
        }
        stop_serving(stop, &served);

        let home = TestHome::new("decided-bound").expect("a home of the test");
        let bounds = Bounds {
            ruled: Duration::from_secs(2),
            ..Bounds::DAEMON
        };
        let (holding, post, (stop, served)) = deciding(&home, bounds);
        let (status, body) = post(before_call(1_000, "Read"))
            .recv_timeout(WAIT)
            .expect("the hook is answered while the sync is held");
        assert_eq!(status, 200, "{body}");
        assert!(body.contains(ADDED), "the context of the rule: {body}");
        assert!(holding.waiting() > 0, "the sync is held open");
        stop_serving(stop, &served);
    }

    /// An input that comes again waits for the sync of its decision as at its first take, whose sync
    /// may be under way.
    #[test]
    fn an_input_taken_again_waits_for_the_sync_as_the_first_did() {
        use super::super::hub::asked::{ADDED, WITHIN, before_call, no_bash_and_context_to_read};
        use hive_testkit::fake::adapter::{NativeAdapter, kit_harness};

        let home = TestHome::new("decided-again").expect("a home of the test");
        let (started, holding) =
            started_holding(&home, Arc::new(NativeAdapter::observing(kit_harness())));
        lock(&started.hub).ruled_by(no_bash_and_context_to_read(&home), WITHIN);
        let runtime = runtime_of_the_test();
        for take in ["the first take", "the second take"] {
            let before = holding.waiting();
            let mut request = hook_of(
                &started,
                &stamp_at(1),
                String::from_utf8(before_call(1_000, "Read")).expect("an input of text"),
            );
            *request.uri_mut() = "/hooks/hive-fake".parse().expect("a path");
            let answer = ruled_answer(&runtime, &started, &None, ruling(), request);
            assert!(comes(|| holding.waiting() > before), "{take} waits");
            assert!(
                matches!(answer.try_recv(), Err(mpsc::TryRecvError::Empty)),
                "{take} is answered after the sync"
            );
            holding.sync();
            let (status, body) = answer.recv_timeout(WAIT).expect("the hook is answered");
            assert_eq!(status, StatusCode::OK, "{take}: {body}");
            assert!(body.contains(ADDED), "{take}: {body}");
        }
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
    }

    /// The time of an answer counts from the moment at which its request came, and holds the handing
    /// ahead, the ask and the wait for the sync together: where the ask took it all, the answer
    /// waits for no sync, and where the handing took it, no rule answers and the hook is answered
    /// `503`.
    #[test]
    fn the_time_of_an_answer_counts_from_the_moment_that_its_request_came() {
        use super::super::hub::asked::{ADDED, Launched, Moves, WITHIN, no_bash};
        use crate::cli::hook::{HARNESS_VERSION, WAITED_ANSWER_WAIT};

        let past_the_line = hive_core::time::Duration::from_millis(
            u64::try_from(WAITED_ANSWER_WAIT.as_millis()).expect("a wait") * 7 / 10,
        )
        .expect("a duration");
        let (tested, _) = hive_claude::versions::TESTED[0];
        for in_the_ask in [true, false] {
            let home = TestHome::new("decided-since").expect("a home of the test");
            let (started, holding) = started_holding(&home, Arc::new(ClaudeCode::observing()));
            let base = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
            let clock = Arc::new(SimulatedClock::new(base));
            // The hub's own clock stands: the job finds the time of the socket's clock in it.
            if !in_the_ask {
                clock.set(
                    Timestamp::from_unix_millis(
                        base.unix_millis()
                            - i64::try_from(past_the_line.as_millis()).expect("a time"),
                    )
                    .expect("a time"),
                );
            }
            let rules = no_bash(&home);
            rules.asker().replace(Moves::list(
                in_the_ask.then(|| (Arc::clone(&clock), past_the_line)),
            ));
            {
                let mut hub = lock(&started.hub);
                hub.ruled_by(rules, WITHIN);
                hub.launched_by(Launched::with("s", tested));
            }
            let before: Before = (!in_the_ask).then(|| {
                let clock = Arc::clone(&clock);
                Arc::new(move |_: &End, _: &mut Deadline| {
                    clock.advance(past_the_line);
                    None
                }) as HandAhead
            });
            let mut end = hook_of(&started, &stamp_at(2), turn_end("s"));
            end.headers_mut().insert(
                HARNESS_VERSION,
                HeaderValue::from_str(tested).expect("a version"),
            );
            let runtime = runtime_of_the_test();
            let ruled = Ruling {
                clock,
                most: NEVER,
                steer: NEVER,
                doors: lock(&started.hub).doors(),
            };
            let (status, body) = ruled_answer(&runtime, &started, &before, ruled, end)
                .recv_timeout(WAIT)
                .expect("the end is answered while the sync is held");
            if in_the_ask {
                assert_eq!(status, StatusCode::OK, "{body}");
                assert!(body.contains(ADDED), "the context of the rule: {body}");
            } else {
                assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
                assert_eq!(holding.waiting(), 0, "nothing was decided");
            }
            drop(runtime);
            closed(started.running).expect("the store of the test closes");
        }
    }

    /// The value behind a lock of a test.
    fn lock<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The runtime of a test that answers through the handler.
    fn runtime_of_the_test() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test")
    }

    /// A daemon of a test that reads through `adapter`, whose store holds its syncs, and what holds
    /// them.
    fn started_holding(home: &TestHome, adapter: Arc<dyn Adapter>) -> (Started, Holding<Log>) {
        let mut held = None;
        let started = started_reading_kept(home, adapter, |store| {
            let (log, running) = Log::start(store, QUEUE_OF_JOBS)?;
            let holding = Holding::over(log);
            held = Some(holding.clone());
            Ok((holding, running))
        });
        (started, held.expect("the keeper of the test starts"))
    }

    /// Answers `request` through the handler by the time of `ruled`, as a task of its own: the
    /// channel on which its status and its text come.
    fn ruled_answer(
        runtime: &tokio::runtime::Runtime,
        started: &Started,
        before: &Before,
        ruled: Ruling,
        request: axum::extract::Request,
    ) -> mpsc::Receiver<(StatusCode, String)> {
        let (hub, proof) = (Arc::clone(&started.hub), started.proof.clone());
        let before = before.clone();
        let (answered, answers) = mpsc::channel();
        runtime.spawn(async move {
            let response = answer(&hub, &proof, &Stop::default(), &before, ruled, request).await;
            let status = response.status();
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .expect("the answer is read");
            let _ = answered.send((status, String::from_utf8_lossy(&body).into_owned()));
        });
        answers
    }

    /// The daemon answers a hook that a rule decided before its shim gives up. The ask ends within
    /// the bound that it shares with the queue before it and the wait after it, and what the
    /// daemon answers without an ask goes out before the line at two thirds of the shim's wait.
    /// Each leaves room for what follows it: the ask for a tick of the timer of Windows, which may
    /// run that much late, and the line for the commit and the way back, which took
    /// [`WAY_BACK`] at the most for 99 of 100 hooks beside eight others.
    #[test]
    fn the_bounds_of_an_answer_of_the_rules_end_before_the_shim_gives_up() {
        use crate::cli::hook::ANSWER_WAIT;
        use hive_rules::list::asker::ASK_MOST;

        const TICK_OF_WINDOWS: Duration = Duration::from_millis(16);
        for bound in [ASK_MOST, Bounds::DAEMON.ruled] {
            assert!(bound + TICK_OF_WINDOWS < ANSWER_WAIT, "{bound:?}");
        }
        assert!(ASK_MOST <= Bounds::DAEMON.ruled, "one budget holds the ask");

        const WAY_BACK: Duration = Duration::from_millis(7);
        let at = |ms: Duration| {
            Timestamp::from_unix_millis(i64::try_from(ms.as_millis()).expect("a time"))
                .expect("a time")
        };
        let since = Since {
            at: at(Duration::ZERO),
            most: Bounds::DAEMON.ruled,
        };
        let point = (Point::ToolAboutToRun, false);
        let due = super::super::ruled::Due::of(since, HARNESS, point, false);
        assert!(
            due.left(at(Bounds::DAEMON.ruled)).is_zero(),
            "no ask begins"
        );
        assert!(
            due.is_late(at(ANSWER_WAIT - WAY_BACK)),
            "nothing is decided where the way back does not fit"
        );
    }

    /// What a rule decided of the end of a turn, a refusal or a context that it adds, is answered to
    /// the harness also where a hook ahead of the end stays for a pass, which answers any other end
    /// `503`: the log says that it was applied.
    #[test]
    fn an_end_that_a_rule_decides_is_answered_so_while_a_hook_ahead_of_it_stays() {
        use hive_rules::list::defined::Act;

        let why = super::super::hub::asked::WHY.to_owned();
        for (label, act) in [
            (
                "ahead-refused",
                Act::Deny {
                    reason: why.clone(),
                },
            ),
            ("ahead-context", Act::AddContext { text: why }),
        ] {
            an_end_decided_with_a_hook_ahead(label, act);
        }
    }

    /// Holds that the end of a turn on which the only rule of the home `label` does `act` is
    /// answered with it while a hook ahead of the end stays.
    fn an_end_decided_with_a_hook_ahead(label: &str, act: hive_rules::list::defined::Act) {
        use super::super::hub::asked::{Launched, WHY, WITHIN, one_rule};
        use crate::cli::hook::HARNESS_VERSION;

        let home = TestHome::new(label).expect("a home of the test");
        let started = started_reading(&home, Arc::new(Failing(ClaudeCode::observing())));
        let rules = one_rule(&home, "not-done", Point::AgentSaysDone, None, act);
        let (tested, _) = hive_claude::versions::TESTED[0];
        {
            let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
            hub.ruled_by(rules, WITHIN);
            hub.launched_by(Launched::with("s", tested));
        }
        let input = of_worker_named("SubagentStart", "s", "w-fails");
        spooled_at(&home, &stamp_at(1), &input);
        let drain = drain_of(&home, &started);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let mut end = hook_of(&started, &stamp_at(2), turn_end("s"));
        end.headers_mut().insert(
            HARNESS_VERSION,
            HeaderValue::from_str(tested).expect("a version"),
        );
        let (hub, proof) = (Arc::clone(&started.hub), started.proof.clone());
        let before = before_of(&drain, &Hand::default());
        let ruled = Ruling {
            doors: lock(&hub).doors(),
            ..ruling()
        };
        let (status, body) = runtime.block_on(async move {
            let response = answer(&hub, &proof, &Stop::default(), &before, ruled, end).await;
            let status = response.status();
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .expect("the answer is read");
            (status, String::from_utf8_lossy(&body).into_owned())
        });
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body.contains(WHY), "what the rule decided: {body}");
        assert!(
            comes(|| in_flight(&drain) == 0),
            "the hook ahead is settled"
        );
        assert_eq!(
            spool::waiting(home.folder()).map(|hooks| hooks.len()).ok(),
            Some(1),
            "the hook whose job was lost stays for a pass"
        );
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
    }

    /// A hook of the spool that a pass takes, two that are handed ahead of the end of a turn, and that
    /// end have the projections catch up with the hub free (`hub/follow.rs`).
    #[test]
    fn no_hook_of_the_spool_has_the_projections_catch_up_under_the_lock() {
        let home = TestHome::new("spool-hub-free").expect("a home of the test");
        let started = started(&home);
        let drain = drain_of(&home, &started);
        let under = || {
            (started.hub.lock().unwrap_or_else(PoisonError::into_inner)).caught_up_under_the_lock()
        };
        let before_them = under();
        spooled_at(&home, &stamp_at(1), &session_start("s"));
        assert!(
            drain.pass().is_ok_and(|passed| passed.taken == 1),
            "the pass takes the hook"
        );
        for (at, worker) in [(2, "w"), (3, "v")] {
            let input = of_worker_named("SubagentStart", "s", worker);
            spooled_at(&home, &stamp_at(at), &input);
        }
        let runtime = tokio::runtime::Runtime::new().expect("a runtime of the test");
        let end = hook_of(&started, &stamp_at(4), turn_end("s"));
        let (hub, proof) = (Arc::clone(&started.hub), started.proof.clone());
        let before = before_of(&drain, &Hand::default());
        let status = runtime.block_on(async move {
            let stop = Stop::default();
            (answer(&hub, &proof, &stop, &before, ruling(), end).await).status()
        });
        assert_eq!(status, StatusCode::OK);
        assert!(
            comes(|| in_flight(&drain) == 0),
            "the hooks ahead are settled"
        );
        assert_eq!(under(), before_them, "with_the_log_followed");
        let kinds = logged(&started);
        let agents = (kinds.iter()).filter(|kind| kind.starts_with("agent.started"));
        assert_eq!(agents.count(), 3, "that of the run and both: {kinds:?}");
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
    }

    /// The drain asks no rule of a hook of the spool, whose shim answered the harness (`hub.rs`,
    /// The rules): the log holds the call and no decision.
    #[test]
    fn the_drain_asks_no_rule_of_a_hook_of_the_spool() {
        use super::super::hub::asked::{Launched, WITHIN, no_bash};

        let home = TestHome::new("spool-asks-none").expect("a home of the test");
        let started = started_reading(&home, Arc::new(ClaudeCode::observing()));
        let (tested, _) = hive_claude::versions::TESTED[0];
        {
            let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
            hub.ruled_by(no_bash(&home), WITHIN);
            hub.launched_by(Launched::with("s", tested));
        }
        let note = spool::Note {
            stated: Some(tested.to_owned()),
            ..spool::Note::default()
        };
        let input = r#"{"hook_event_name":"PreToolUse","session_id":"s","prompt_id":"p1","tool_name":"Bash","tool_use_id":"toolu_1","tool_input":{"command":"just test"}}"#;
        spool::keep_noted(
            home.folder(),
            "claude-code",
            &stamp_at(1),
            &note,
            input.as_bytes(),
            &spool::BOUND,
        )
        .expect("the hook is kept");
        let drain = drain_of(&home, &started);
        assert!(drain.pass().is_ok(), "the drain passes");
        let kinds = logged(&started);
        assert!(kinds.iter().any(|kind| kind == "tool.called"), "{kinds:?}");
        assert!(
            !kinds.iter().any(|kind| kind == "rule.decided"),
            "{kinds:?}"
        );
        closed(started.running).expect("the store of the test closes");
    }

    /// The file of a hook of the spool whose job took it goes only once the store is synced through
    /// that job, since the hook was answered before the sync (`hub.rs`): the drain waits until the
    /// store syncs and then leaves what became of each hook as it was, and where the sync fails
    /// each take becomes an error that leaves its file for a later pass, while a hook refused for
    /// what it holds is still moved aside. Where no job took a hook, nothing waits for a sync.
    #[test]
    fn a_file_of_the_spool_whose_hook_was_taken_goes_once_the_store_is_synced() {
        let (hub, _) = hub_over(MemoryStore::new);
        let (holding, running) = hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .hand_over(|store| {
                let (holding, running) = Holding::start(store)?;
                Ok((holding.clone(), (holding, running)))
            })
            .expect("the keeper of the test starts");
        let refused = || Err(io::Error::from(io::ErrorKind::InvalidData));
        let kinds = |taken: [io::Result<()>; 2]| taken.map(|taken| taken.map_err(|why| why.kind()));
        let mut none = [refused(), Err(io::Error::other("the hub answered 503"))];
        once_synced(&hub, &mut none);
        assert_eq!(
            (holding.waiting(), kinds(none)),
            (
                0,
                [Err(io::ErrorKind::InvalidData), Err(io::ErrorKind::Other)]
            ),
            "where no job took a hook, nothing waits for a sync"
        );
        for synced in [true, false] {
            let waiting = {
                let hub = Arc::clone(&hub);
                thread::spawn(move || {
                    let mut taken = [Ok(()), refused()];
                    once_synced(&hub, &mut taken);
                    kinds(taken)
                })
            };
            assert!(
                comes(|| holding.waiting() == 1),
                "the drain waits for the sync of the store"
            );
            assert!(
                !waiting.is_finished(),
                "no file goes before the store is synced"
            );
            if synced {
                holding.sync();
            } else {
                holding.fail();
            }
            let taken = waiting.join().expect("the wait ends with the sync");
            let expected = if synced {
                [Ok(()), Err(io::ErrorKind::InvalidData)]
            } else {
                [Err(io::ErrorKind::Other), Err(io::ErrorKind::InvalidData)]
            };
            assert_eq!(taken, expected, "synced: {synced}");
        }
        running.stop().expect("the keeper stops");
    }

    /// Whether the spool of a test holds the hook of `stamp`, in a segment or in a file.
    fn spooled(home: &TestHome, stamp: &Stamp) -> bool {
        spool::waiting(home.folder())
            .is_ok_and(|hooks| hooks.iter().any(|hook| hook.stamp == *stamp))
    }

    /// Over the store on SQLite, whose syncs the test holds: a hook that a pass of the drain took,
    /// and one handed ahead of an end, stay in the spool while the sync of the store is held, go
    /// once it is synced, and stay where the sync fails, for a later pass or start (the module doc,
    /// The serving). The end is answered meanwhile.
    #[test]
    fn the_drain_settles_a_hook_that_it_took_only_once_the_store_is_synced() {
        let home = TestHome::new("held-syncs").expect("a home of the test");
        let mut held = None;
        let started = started_reading_kept(&home, Arc::new(ClaudeCode::observing()), |store| {
            let (log, running) = Log::start(store, QUEUE_OF_JOBS)?;
            let holding = Holding::over(log);
            held = Some(holding.clone());
            Ok((holding, running))
        });
        let holding = held.expect("the keeper of the test started");
        let drain = drain_of(&home, &started);
        // A pass, synced and then failed.
        for (n, synced) in [(1, true), (2, false)] {
            let session = format!("passed{n}");
            let stamp = stamp_at(n);
            spooled_at(&home, &stamp, &session_start(&session));
            let pass = {
                let drain = Arc::clone(&drain);
                thread::spawn(move || drain.pass())
            };
            assert!(
                comes(|| holding.waiting() == 1),
                "the pass waits for the sync of the store"
            );
            assert!(
                spooled(&home, &stamp) && !pass.is_finished(),
                "the hook stays while the sync is held"
            );
            if synced {
                holding.sync();
            } else {
                holding.fail();
            }
            let passed = pass.join().expect("the pass ends");
            if synced {
                assert!(
                    passed.as_ref().is_ok_and(|passed| passed.taken == 1),
                    "{passed:?}"
                );
                assert!(
                    !spooled(&home, &stamp),
                    "the hook goes once the store is synced"
                );
            } else {
                assert!(
                    passed.as_ref().is_err_and(|cut| cut.drained.taken == 0),
                    "{passed:?}"
                );
                assert!(
                    spooled(&home, &stamp),
                    "the hook stays where the sync failed"
                );
            }
        }
        // An end, with one hook of its session handed ahead of it, synced and then failed.
        let before = before_of(&drain, &Hand::default());
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        for (n, synced) in [(3, true), (5, false)] {
            let worker = format!("w{n}");
            let stamp = stamp_at(n);
            spooled_at(
                &home,
                &stamp,
                &of_worker_named("SubagentStart", "ended", &worker),
            );
            let end = hook_of(&started, &stamp_at(n + 1), turn_end("ended"));
            let status = answering(&runtime, &started, &before, end)
                .recv_timeout(WAIT)
                .expect("the end is answered while the sync is held");
            assert_eq!(status, StatusCode::OK, "the end");
            assert!(
                comes(|| holding.waiting() == 1),
                "the settling of the hook handed ahead waits for the sync of the store"
            );
            assert!(
                spooled(&home, &stamp) && in_flight(&drain) == 1,
                "the hook stays in flight while the sync is held"
            );
            if synced {
                holding.sync();
            } else {
                holding.fail();
            }
            assert!(
                comes(|| in_flight(&drain) == 0),
                "the hook is settled once the sync ends"
            );
            assert_eq!(spooled(&home, &stamp), !synced, "synced: {synced}");
        }
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
    }

    /// The stamp of the `n`th hook that a test keeps in the spool.
    fn stamp_of(n: u8) -> Stamp {
        Stamp {
            at: Timestamp::from_unix_millis(1_893_456_000_000 + i64::from(n) * 1000)
                .expect("a time"),
            seed: [n; SEED_BYTES],
        }
    }

    /// A take that fails as the `503` of a keeper that is busy ends that pass of the drain and no
    /// more: its file stays, a later tick drains the spool again and takes it, and a keeper that
    /// stays busy for two passes is said once.
    #[test]
    fn a_busy_keeper_ends_one_pass_of_the_drain_and_a_later_tick_takes_its_hook() {
        let home = TestHome::new("ticks").expect("a home of the test");
        let input = session_start("ticked");
        let kept = spool::keep(
            home.folder(),
            "claude-code",
            &stamp_of(1),
            input.as_bytes(),
            &spool::BOUND,
        );
        assert!(matches!(kept, Ok(spool::Kept::File(_))), "{kept:?}");
        // The keeper is busy for the first two takes, and takes the third.
        let (taking, takes) = mpsc::channel::<usize>();
        let (saying, said) = mpsc::channel::<String>();
        // No tick waits: a send ends once the thread of the drain waits for it, after its pass.
        let (tick, ticks) = mpsc::sync_channel::<()>(0);
        let stopping = Arc::new(AtomicBool::new(false));
        let draining = {
            let (folder, stopping) = (home.folder().to_path_buf(), Arc::clone(&stopping));
            thread::spawn(move || {
                let mut count = 0;
                passes(
                    &folder,
                    &ticks,
                    &stopping,
                    &Mutex::default(),
                    || Ok(Back::default()),
                    || {
                        spool::drain(&folder, |_, _| {
                            count += 1;
                            let _ = taking.send(count);
                            if count < 3 {
                                Err(io::Error::other("the hub answered 503"))
                            } else {
                                Ok(())
                            }
                        })
                    },
                    |line| {
                        let _ = saying.send(line);
                    },
                );
            })
        };
        // A pass ends before the thread takes the next tick, and a pass that a busy keeper ended
        // leaves the file, so the second pass, which runs while the test looks, cannot take it.
        tick.send(())
            .expect("the drain waits for a tick after its first pass");
        assert_eq!(
            spool::waiting(home.folder()).map(|hooks| hooks.len()).ok(),
            Some(1),
            "the hook stays in the spool after the first pass, whose keeper was busy"
        );
        for pass in 2..=3 {
            tick.send(())
                .unwrap_or_else(|why| panic!("the drain ended at pass {pass}: {why}"));
        }
        stopping.store(true, Ordering::SeqCst);
        drop(tick);
        draining.join().expect("the drain ends at the stop");
        assert_eq!(
            takes.try_iter().collect::<Vec<_>>(),
            [1, 2, 3],
            "each pass took the hook once"
        );
        assert!(
            spool::waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty()),
            "the third pass took the hook"
        );
        let said: Vec<String> = said.try_iter().collect();
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(
            said[0].contains("drained in part") && said[0].contains("503"),
            "the first busy pass is said: {said:?}"
        );
        assert!(
            said[1].contains("took 1 hooks"),
            "the pass that took the hook is said: {said:?}"
        );
    }

    /// A hook that its shim keeps in the spool while the daemon serves, as one whose time ran out
    /// or that found the keeper busy, is taken at a tick of the drain within [`Bounds::spool`], and
    /// not at the next start.
    #[test]
    fn a_hook_spooled_while_the_daemon_serves_is_taken_at_a_tick_of_the_drain() {
        let home = TestHome::new("spooled-late").expect("a home of the test");
        let spooled = |n: u8, session: &str| {
            let kept = spool::keep(
                home.folder(),
                "claude-code",
                &stamp_of(n),
                session_start(session).as_bytes(),
                &spool::BOUND,
            );
            assert!(matches!(kept, Ok(spool::Kept::File(_))), "{kept:?}");
        };
        let empty = || spool::waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty());
        // A hook spooled before the start shows when the first pass ran: a pass lists the spool
        // once, before it takes the first file.
        spooled(1, "early");
        let started = started(&home);
        let (stop, served) = serving_within(
            started,
            Bounds {
                spool: TICK,
                ..Bounds::DAEMON
            },
        );
        assert!(comes(empty), "the first pass did not drain the spool");
        spooled(2, "late");
        assert!(
            comes(empty),
            "the hook kept in the spool while the daemon serves is still there {WAIT:?} later"
        );
        let log = Client::find(home.folder())
            .and_then(|client| client.ask("GET", "/v1/events?limit=1000", b"", WAIT))
            .unwrap_or_else(|why| panic!("the daemon does not answer: {why}"));
        assert_eq!(
            of_kind(&log.body, "run.started").len(),
            2,
            "each hook taken from the spool opened its run"
        );
        stop_serving(stop, &served);
    }

    /// Keeps a hook in the spool of `home`, as its shim does.
    fn kept_in(home: &TestHome, n: u8, session: &str) {
        let kept = spool::keep(
            home.folder(),
            "claude-code",
            &stamp_of(n),
            session_start(session).as_bytes(),
            &spool::BOUND,
        );
        assert!(matches!(kept, Ok(spool::Kept::File(_))), "{kept:?}");
    }

    /// How many hooks wait in the spool of `home`.
    fn waits_in(home: &TestHome) -> usize {
        spool::waiting(home.folder())
            .unwrap_or_else(|why| panic!("the spool does not list: {why}"))
            .len()
    }

    /// Waits until a daemon that served ended by itself since its home was gone, which it said once.
    fn ended_for_its_home(
        served: &mpsc::Receiver<io::Result<()>>,
        said: &crate::daemon::diagnostics::Queue,
    ) {
        let error = served
            .recv_timeout(WAIT)
            .expect("the daemon stops by itself")
            .expect_err("the end says why");
        let error = error.to_string();
        assert!(error.contains("deleted or replaced under it"), "{error}");
        let lines = said.taken();
        assert_eq!(
            lines.matches("takes nothing more of its spool").count(),
            1,
            "the daemon says it once: {lines}"
        );
    }

    /// A daemon whose home was moved away under it, or deleted, takes no hook that a shim keeps for
    /// the home at the path, leaves the `api.json` there, which is another daemon's, and stops by
    /// itself (`listen/standing.rs`). It makes nothing at a path where nothing is.
    #[cfg(unix)]
    #[test]
    fn a_daemon_whose_home_is_another_takes_nothing_of_it_and_stops() {
        for another in [true, false] {
            let home = TestHome::new("replaced").expect("a home of the test");
            let away = TestHome::new("replaced-away").expect("a place to move it to");
            let new = TestHome::new("replaced-by").expect("another home");
            kept_in(&new, 1, "new");
            std::fs::write(new.folder().join(API_FILE), "of another daemon").expect("its file");
            let (diagnostics, said) = Diagnostics::new();
            let started = started_saying(&home, diagnostics);
            let hub = Arc::clone(&started.hub);
            let (_stop, served) = serving_within(
                started,
                Bounds {
                    spool: TICK,
                    ..Bounds::DAEMON
                },
            );
            std::fs::rename(home.folder(), away.folder()).expect("the home moves away");
            // An ask that no rule answered, which a stop writes into the home of the daemon.
            let late = (hub.lock().unwrap_or_else(PoisonError::into_inner)).count_in(home.folder());
            late.count(
                Point::ToolAboutToRun,
                Went::On,
                Timestamp::from_unix_millis(1_893_456_000_000).expect("a time"),
            );
            if another {
                std::fs::rename(new.folder(), home.folder()).expect("another takes its place");
            }
            ended_for_its_home(&served, &said);
            if another {
                assert_eq!(
                    waits_in(&home),
                    1,
                    "the hook waits for the daemon of its home"
                );
                assert_eq!(
                    std::fs::read_to_string(home.folder().join(API_FILE)).expect("the file"),
                    "of another daemon"
                );
                assert!(
                    late::read(home.folder()).expect("no count").is_empty(),
                    "the count of the daemon is not of this home"
                );
            } else {
                assert!(!home.folder().exists(), "nothing is made at the path");
            }
        }
    }

    /// The one body of the homes of the test below, kept in `store`.
    #[cfg(unix)]
    fn one_body(store: &mut SqliteStore) -> BodyRef {
        use hive_store::contract::Blobs as _;
        let body = hive_store::blobs::clean::passed(b"a body");
        store.put(body).expect("the body is kept")
    }

    /// The place of the file of `body` in `home`.
    #[cfg(unix)]
    fn place_of(home: &TestHome, body: &BodyRef) -> PathBuf {
        let (scheme, digest) = body.as_str().split_once(':').expect("a scheme");
        let (first, rest) = digest.split_at(2);
        home.folder()
            .join(hive_store::blobs::FOLDER)
            .join(scheme)
            .join(first)
            .join(rest)
    }

    /// Each file of the store in `home`: its number in the file system, its length and the time of
    /// its last write. It opens none, as the close of any handle of the database would let go of the
    /// locks that SQLite holds on it in this process.
    #[cfg(unix)]
    fn files_of_the_store(home: &TestHome) -> Vec<(String, u64, u64, (i64, i64))> {
        use std::os::unix::fs::MetadataExt as _;
        ["", "-wal", "-shm", ".lock"]
            .into_iter()
            .map(|end| {
                let name = format!("{}{end}", hive_store::sqlite::FILE);
                let file = std::fs::metadata(home.folder().join(&name))
                    .unwrap_or_else(|why| panic!("{name} is there: {why}"));
                (
                    name,
                    file.ino(),
                    file.len(),
                    (file.mtime(), file.mtime_nsec()),
                )
            })
            .collect()
    }

    /// The sessions of Claude Code whose start the store in `home` holds, read by a daemon that
    /// starts there.
    #[cfg(unix)]
    fn sessions_kept_in(home: &TestHome) -> Vec<String> {
        // With randomness of its own, as the start of the test drew its ids by that of the others.
        let started = started_by(home, Diagnostics::new().0, 8);
        let sessions = events_of(&started)
            .into_iter()
            .filter(|event| event["kind"] == "session.started")
            .map(|event| {
                let id = event["data"]["harness_id"].as_str();
                id.expect("the id of the session").to_owned()
            })
            .collect();
        stop(started).expect("the daemon stops");
        sessions
    }

    /// A daemon that ends as its home was moved away lets go of its store and touches nothing of
    /// the store at the path, which another daemon holds by then: the files of that one are the
    /// ones that they were, with no write since, and so is a body that the old store still had to
    /// remove, which it names by the path. A kill of the other daemon at that time loses nothing
    /// that it kept, and the home that moved holds what the old daemon kept.
    #[cfg(unix)]
    #[test]
    fn a_daemon_whose_home_is_another_leaves_the_store_there_as_it_is() {
        let home = TestHome::new("replaced-store").expect("a home of the test");
        let away = TestHome::new("replaced-store-away").expect("a place to move it to");
        let other = TestHome::new("replaced-store-other").expect("another home");
        let killed = TestHome::new("replaced-store-killed").expect("a place for a copy");
        let old = started_reading_kept(&home, Arc::new(ClaudeCode::observing()), |mut store| {
            // The system does not let the file of the body go, so that its removal waits.
            let body = one_body(&mut store);
            let place = place_of(&home, &body);
            std::fs::remove_file(&place).expect("the file goes");
            std::fs::create_dir(&place).expect("a folder takes its name");
            assert!(store.remove_body(&body).expect("the body is removed"));
            Log::start(store, QUEUE_OF_JOBS)
        });
        kept_in(&home, 1, "old");
        drain_of(&home, &old).pass().expect("a pass of the drain");
        let (stops, served) = serving(old);
        taken(&home);
        std::fs::rename(home.folder(), away.folder()).expect("the home moves away");
        std::fs::rename(other.folder(), home.folder()).expect("another takes its place");
        let mut body = None;
        let new = started_reading_kept(&home, Arc::new(ClaudeCode::observing()), |mut store| {
            body = Some(one_body(&mut store));
            Log::start(store, QUEUE_OF_JOBS)
        });
        let place = place_of(&home, &body.expect("the body of the other home"));
        kept_in(&home, 2, "new");
        drain_of(&home, &new).pass().expect("a pass of the drain");
        let before = files_of_the_store(&home);
        assert!(before[1].2 > 0, "the journal holds commits: {before:?}");

        // A look of the old daemon may have stopped it already.
        let _ = stops.send(());
        let error = served
            .recv_timeout(WAIT)
            .expect("the old daemon ends")
            .expect_err("its end says that its home is gone");
        assert!(
            error.to_string().contains("deleted or replaced under it"),
            "{error}"
        );
        assert_eq!(
            files_of_the_store(&home),
            before,
            "the files of the other store are the same"
        );
        assert_eq!(
            std::fs::read(place).expect("the body of the other home stays"),
            b"a body"
        );
        for end in ["", "-wal"] {
            let name = format!("{}{end}", hive_store::sqlite::FILE);
            std::fs::copy(home.folder().join(&name), killed.folder().join(&name))
                .expect("a copy as a kill leaves it");
        }
        assert_eq!(sessions_kept_in(&killed), ["new"]);
        assert_eq!(sessions_kept_in(&away), ["old"]);
        stop(new).expect("the other daemon stops");
        assert_eq!(sessions_kept_in(&home), ["new"]);
    }

    /// A tick of the ends writes nothing by the path of a home that is another's: the count of the
    /// asks that no rule answered is written by the tick in the daemon's own home alone.
    #[test]
    fn a_tick_of_the_ends_writes_nothing_once_the_home_is_another() {
        let home = TestHome::new("replaced-at-a-tick").expect("a home of the test");
        let started = started(&home);
        let late =
            (started.hub.lock().unwrap_or_else(PoisonError::into_inner)).count_in(home.folder());
        late.count(
            Point::ToolAboutToRun,
            Went::On,
            Timestamp::from_unix_millis(1_893_456_000_000).expect("a time"),
        );
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        for own in [false, true] {
            let stands: Stands = Arc::new(move || own);
            let wait = runtime.block_on(tick_in_the_home(&started.hub, &stands));
            assert_eq!(wait.is_some(), own);
            assert_eq!(
                late::read(home.folder())
                    .expect("the count reads")
                    .is_empty(),
                !own,
                "the home is the daemon's own: {own}"
            );
        }
        drop(runtime);
        stop(started).expect("the daemon stops");
    }

    /// The parts are told what the definition files say while the setting steer is on, and not without it.
    #[test]
    fn a_part_is_told_what_the_files_say_only_while_steer_is_on() {
        let home = TestHome::new("files-to-launch-by").expect("a home of the test");
        let started = started(&home);
        let watching = started.watching.as_ref();
        assert!(watching.is_some(), "the daemon reads its definition files");
        assert!(to_launch_by(&started.hub, watching).is_none());
        (started.hub.lock().unwrap_or_else(PoisonError::into_inner)).steers();
        assert!(to_launch_by(&started.hub, watching).is_some());
        assert!(to_launch_by(&started.hub, None).is_none());
        stop(started).expect("the daemon stops");
    }

    /// The start of the parts tells each how to ask whether the home stands: the part of the launched
    /// sessions, which asks as it starts, and the importer, which asks on its own thread before each of its
    /// looks, ask by what the start was given.
    #[test]
    fn the_parts_of_a_daemon_ask_whether_the_home_stands() {
        let home = TestHome::new("parts-that-ask").expect("a home of the test");
        let started = started(&home);
        let (diagnostics, _said) = Diagnostics::new();
        let (asked, hears) = mpsc::channel();
        let stands: Stands = Arc::new(move || {
            let _ = asked.send(std::thread::current().id());
            false
        });
        let mut parts = started_parts(
            home.folder(),
            &stands,
            (None, None),
            &diagnostics,
            9,
            &started.hub,
            WAIT,
        )
        .expect("the parts start");
        let here = std::thread::current().id();
        let (mut starts, mut importer) = (false, false);
        while !(starts && importer) {
            let by = hears.recv_timeout(WAIT).unwrap_or_else(|_| {
                panic!("a part does not ask: as it starts {starts}, on its own thread {importer}")
            });
            starts |= by == here;
            importer |= by != here;
        }
        for part in parts.iter_mut().rev() {
            part.stop();
        }
        drop(parts);
        stop(started).expect("the daemon stops");
    }

    /// The start tells each part of the sanitizer of the daemon before it starts it, also with steer off: the part
    /// that takes up a session of before does not say that it was given none.
    #[test]
    fn the_parts_of_a_daemon_are_given_its_sanitizer_before_they_start() {
        use crate::daemon::launched::part::{KEPT, SESSIONS};
        let home = TestHome::new("parts-that-mask").expect("a home of the test");
        let started = started(&home);
        let harness = "0f8fad5b-d9cb-469f-a165-70867728950e";
        let id = "019af463-8f9b-7001-8203-04050607080a";
        let folder = home.folder().join(SESSIONS).join(harness);
        std::fs::create_dir_all(&folder).expect("the folder of a session");
        let reach = serde_json::json!({"session": harness, "version": "2.1.4", "process": "one"});
        let kept = serde_json::json!({
            "session": id, "run": id, "agent": id, "reach": reach.to_string(),
        });
        std::fs::write(folder.join(KEPT), kept.to_string()).expect("its record");
        let (diagnostics, said) = Diagnostics::new();
        let stands: Stands = Arc::new(|| true);
        let mut parts = started_parts(
            home.folder(),
            &stands,
            (None, None),
            &diagnostics,
            9,
            &started.hub,
            WAIT,
        )
        .expect("the parts start");
        // The part takes the session up on a thread of its own, which a stop before that ends.
        let (_open, pause) = mpsc::channel::<()>();
        let deadline = hive_testkit::runner::process::Deadline::after(WAIT);
        let mut log = said.taken();
        while !log.contains(id) {
            assert!(!deadline.passed(), "the session is not taken up: {log}");
            let _ = pause.recv_timeout(std::time::Duration::from_millis(20));
            log += &said.taken();
        }
        for part in parts.iter_mut().rev() {
            part.stop();
        }
        drop(parts);
        stop(started).expect("the daemon stops");
        assert!(!log.contains("the seam of the sanitizer"), "{log}");
    }

    /// A daemon one of whose parts did not start says why, and removes its `api.json`. One whose home was
    /// another's by then leaves that of the other daemon, and says that its home is gone.
    #[test]
    fn a_start_that_ends_leaves_what_is_there_where_the_home_is_another() {
        for another in [false, true] {
            let home = TestHome::new("unstarted").expect("a home of the test");
            let (diagnostics, said) = Diagnostics::new();
            let started = started_saying(&home, diagnostics.clone());
            let takes = started
                .hub
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .takes();
            let standing = Standing::new(
                home.folder().to_owned(),
                started.lock,
                diagnostics,
                Arc::new(Notify::new()),
            );
            let api = home.folder().join(API_FILE);
            if another {
                std::fs::remove_file(home.folder().join(LOCK_FILE)).expect("the file goes");
                std::fs::write(&api, "of another daemon").expect("its file");
            }
            let why = io::Error::other("the part does not start");
            let error = unstarted(why, &standing, started.running, &takes).to_string();
            assert_eq!(api.exists(), another, "the api.json, another {another}");
            assert_eq!(
                error.contains("deleted or replaced under it"),
                another,
                "{error}"
            );
            assert_eq!(
                error.contains("the part does not start"),
                !another,
                "{error}"
            );
            let lines = said.taken();
            assert_eq!(lines.contains("takes nothing more"), another, "{lines}");
            if !another {
                drop(started.hub);
                let clock = SimulatedClock::new(
                    Timestamp::from_unix_millis(1_893_456_000_000).expect("a time"),
                );
                let id = draw(&clock, &SeededEntropy::new(9)).expect("seeded entropy draws");
                let roots = Roots::of_this_process();
                let opened = SqliteStore::open(home.folder(), id, &roots, crate::cli::db::pause())
                    .expect("the store opens");
                assert!(opened.checked.is_none(), "the store was not closed");
            }
        }
    }

    /// The end of a daemon one of whose parts did not start, over a home that another took the place of,
    /// removes no body there, though the store that goes had one of the same bytes to remove. No home that
    /// is in use can be moved on Windows.
    #[cfg(unix)]
    #[test]
    fn a_start_that_ends_removes_no_body_of_another_home() {
        let home = TestHome::new("unstarted-body").expect("a home of the test");
        let away = TestHome::new("unstarted-body-away").expect("a place for it");
        let other = TestHome::new("unstarted-body-other").expect("another home");
        let (told, body) = mpsc::channel();
        let started =
            started_reading_kept(&home, Arc::new(ClaudeCode::observing()), |mut store| {
                let body = one_body(&mut store);
                // A folder in the place of the file keeps the removal waiting.
                let place = place_of(&home, &body);
                std::fs::remove_file(&place).expect("the file goes");
                std::fs::create_dir(&place).expect("a folder takes its name");
                assert!(store.remove_body(&body).expect("the body is removed"));
                let there = place_of(&other, &body);
                std::fs::create_dir_all(there.parent().expect("a folder")).expect("its folder");
                std::fs::write(&there, b"a body").expect("the body of the other home");
                told.send(body).expect("the test hears");
                Log::start(store, QUEUE_OF_JOBS)
            });
        let body = body.recv().expect("the body");
        std::fs::rename(home.folder(), away.folder()).expect("the home moves away");
        std::fs::rename(other.folder(), home.folder()).expect("another takes its place");
        let takes = started
            .hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .takes();
        let standing = Standing::new(
            home.folder().to_owned(),
            started.lock,
            Diagnostics::new().0,
            Arc::new(Notify::new()),
        );
        let why = io::Error::other("the part does not start");
        let _ = unstarted(why, &standing, started.running, &takes);
        assert!(
            place_of(&home, &body).is_file(),
            "the end removed a body of the other home"
        );
    }

    /// A daemon whose lock file went, which every system lets a person remove, stops as well: no
    /// command finds that it runs, and another daemon would take the lock of a new file.
    #[test]
    fn a_daemon_whose_lock_file_went_stops() {
        let home = TestHome::new("no-lock-file").expect("a home of the test");
        let (diagnostics, said) = Diagnostics::new();
        let (_stop, served) = serving_within(
            started_saying(&home, diagnostics),
            Bounds {
                spool: TICK,
                ..Bounds::DAEMON
            },
        );
        std::fs::remove_file(home.folder().join(LOCK_FILE)).expect("the file goes");
        ended_for_its_home(&served, &said);
    }

    /// A pass that began while the home stood looks again before each hook that it hands, and leaves
    /// the rest once the home is another.
    #[test]
    fn a_pass_hands_no_hook_once_the_home_is_another() {
        let home = TestHome::new("gone-in-a-pass").expect("a home of the test");
        let started = started(&home);
        kept_in(&home, 1, "first");
        kept_in(&home, 2, "second");
        let mut drain = Arc::into_inner(drain_of(&home, &started)).expect("the one drain");
        // The home stands at the begin of the pass and before its first hook.
        let looks = AtomicU64::new(0);
        drain.stands = Arc::new(move || looks.fetch_add(1, Ordering::SeqCst) < 2);
        drain.pass().expect_err("the second hook ends the pass");
        assert_eq!(waits_in(&home), 1, "the second hook stays");
        assert_eq!(
            drain.pass().expect("a pass that does nothing"),
            Drained::default()
        );
        assert_eq!(waits_in(&home), 1, "the second hook stays");
        drop(drain);
        stop(started).expect("the daemon stops");
    }

    /// The spool counts as taken once a pass left nothing in it: a file that the system does not let the pass read, one behind
    /// the end of a pass that was cut, and one that is refused and stays may each be of a session that nothing else tells of
    /// (`unseen.rs`, After a start).
    #[test]
    fn the_spool_is_taken_once_a_pass_leaves_no_file() {
        let home = TestHome::new("spool-taken").expect("a home of the test");
        let started = started(&home);
        kept_in(&home, 1, "first");
        let mut drain = Arc::into_inner(drain_of(&home, &started)).expect("the one drain");
        let is_taken = || {
            let hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
            hub.spool_taken().load(Ordering::SeqCst)
        };
        spool::testing::refuse_reads(1, io::ErrorKind::WouldBlock);
        let left = drain.pass().expect("a pass of the drain").left;
        assert_eq!((left.len(), is_taken()), (1, false));

        // The home stands at the begin of the pass and not before its first hook.
        let looks = AtomicU64::new(0);
        drain.stands = Arc::new(move || looks.fetch_add(1, Ordering::SeqCst) < 1);
        let cut = drain.pass().expect_err("the first hook ends the pass");
        let of_the_cut = (cut.drained.left.len(), cut.drained.stay);
        assert_eq!((of_the_cut, is_taken()), ((0, 0), false), "a cut pass");
        drain.stands = Arc::new(|| true);

        // The daemon has no adapter for this harness, and nothing is set aside while a file lies in the place of the folder.
        // That file is no hook, so it stays beside the one that is refused.
        let (retired, bound) = ("retired", &spool::BOUND);
        spool::keep(home.folder(), retired, &stamp_of(2), b"{}", bound).expect("a hook is kept");
        let place = home.folder().join(SPOOL).join(retired).join(UNREAD);
        crate::daemon::home::write_own(&place, b"a file").expect("a file in that place");
        let stay = drain.pass().expect("a pass of the drain").stay;
        assert_eq!((stay, is_taken()), (2, false), "a hook that stays");
        std::fs::remove_file(&place).expect("the file goes");

        drain.pass().expect("a pass of the drain");
        assert_eq!((waits_in(&home), is_taken()), (0, true));
        drop(drain);
        stop(started).expect("the daemon stops");
    }

    /// The drain of a daemon that serves tells its hub that it took the spool: without that word no session of the log would
    /// end an hour after a start (`unseen.rs`, After a start).
    #[test]
    fn a_daemon_that_serves_tells_its_hub_that_the_spool_is_taken() {
        let home = TestHome::new("spool-taken-served").expect("a home of the test");
        let started = started(&home);
        kept_in(&home, 1, "first");
        let taken = (started.hub.lock().unwrap_or_else(PoisonError::into_inner)).spool_taken();
        assert!(!taken.load(Ordering::SeqCst), "nothing took it yet");
        let (stop, served) = serving(started);
        assert!(
            comes(|| taken.load(Ordering::SeqCst)),
            "the hub is told that the spool is taken"
        );
        assert_eq!(waits_in(&home), 0, "the hook left the spool");
        stop_serving(stop, &served);
    }

    /// Before a live hook that ends a session, the daemon takes the hooks of the spool from before
    /// it in the order of their stamps (the module doc, The serving): the end of a worker that
    /// waited in the spool is kept ahead of the end of its session, its file goes once the
    /// `SessionEnd` is answered, and a hook of the spool from after the `SessionEnd` waits for a
    /// pass of the drain.
    #[test]
    fn a_hook_that_ends_a_turn_takes_the_hooks_of_the_spool_from_before_it_first() {
        let home = TestHome::new("ends-after-spool").expect("a home of the test");
        let spooled = |n: u8, input: &str| {
            let kept = spool::keep(
                home.folder(),
                "claude-code",
                &stamp_of(n),
                input.as_bytes(),
                &spool::BOUND,
            );
            assert!(matches!(kept, Ok(spool::Kept::File(_))), "{kept:?}");
        };
        let waiting = || {
            spool::waiting(home.folder())
                .map(|hooks| hooks.into_iter().map(|hook| hook.stamp).collect::<Vec<_>>())
                .unwrap_or_else(|why| panic!("the spool does not list: {why}"))
        };
        // A hook spooled before the start shows when the first pass ran, and no tick follows it.
        spooled(1, &session_start("early"));
        let started = started(&home);
        let (port, token) = (started.port, started.token.clone());
        let (stop, served) = serving_within(
            started,
            Bounds {
                spool: NEVER,
                unhurried: true,
                ..Bounds::DAEMON
            },
        );
        assert!(
            comes(|| waiting().is_empty()),
            "the first pass did not drain the spool"
        );
        let post = |n: u8, input: &str| {
            let (status, body) = raw(
                port,
                &format!(
                    "POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\n{STAMP}: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{input}",
                    token.as_str(),
                    stamp_of(n).text(),
                    input.len()
                ),
            );
            assert_eq!(status, 200, "{input}: {}", String::from_utf8_lossy(&body));
        };
        post(2, &session_start("ending"));
        post(3, &of_worker("SubagentStart", "ending"));
        // The end of the worker waits in the spool, as that of a shim whose time ran out; a hook
        // fired after the `SessionEnd` waits there too.
        spooled(5, &of_worker("SubagentStop", "ending"));
        spooled(7, &session_start("later"));
        post(6, &session_end("ending"));
        // Before a read, which comes after every hook that the spool holds.
        assert!(
            comes(|| waiting() == [stamp_of(7)]),
            "the hook from before the SessionEnd was taken and its file went, and the one from after it waits: {:?}",
            waiting()
        );
        let log = Client::find(home.folder())
            .and_then(|client| client.ask("GET", "/v1/events?limit=1000", b"", WAIT))
            .unwrap_or_else(|why| panic!("the daemon does not answer: {why}"));
        assert_eq!(
            in_order(&log.body, &["agent.finished", "session.ended"]),
            ["agent.finished", "session.ended"],
            "the spooled end of the worker is kept ahead of the end of its session"
        );
        stop_serving(stop, &served);
    }

    /// Before a live start that takes up a session again, here a resume, the daemon takes the
    /// hooks of the spool of its session from before it, as before an end (the module doc, The
    /// serving): the start of the first process of the session and its worker, which waited in the
    /// spool as those of shims whose time ran out, are kept ahead of the resume. So the log holds
    /// the start as the first process gave it, at its time and as a session that the harness
    /// started afresh, with no origin, and the resume after it. Taken first, the resume wrote the
    /// start itself, at its own time and with an origin that no input named, and the start of the
    /// first process, taken after it, wrote nothing. No pass of the drain runs once the first one
    /// ended, so the start of another session waits in the spool for the read, which comes after
    /// every hook that the spool holds.
    #[test]
    fn a_start_that_takes_a_session_up_again_takes_the_hooks_of_the_spool_from_before_it_first() {
        let home = TestHome::new("resume-after-spool").expect("a home of the test");
        let spooled = |n: u8, input: &str| {
            let kept = spool::keep(
                home.folder(),
                "claude-code",
                &stamp_of(n),
                input.as_bytes(),
                &spool::BOUND,
            );
            assert!(matches!(kept, Ok(spool::Kept::File(_))), "{kept:?}");
        };
        let waiting = || {
            spool::waiting(home.folder())
                .map(|hooks| hooks.into_iter().map(|hook| hook.stamp).collect::<Vec<_>>())
                .unwrap_or_else(|why| panic!("the spool does not list: {why}"))
        };
        // A hook spooled before the start shows when the first pass ran, and no tick follows it.
        spooled(1, &session_start("early"));
        let started = started(&home);
        let (port, token) = (started.port, started.token.clone());
        let (stop, served) = serving_within(
            started,
            Bounds {
                spool: NEVER,
                ..Bounds::DAEMON
            },
        );
        assert!(
            comes(|| waiting().is_empty()),
            "the first pass did not drain the spool"
        );
        spooled(2, &session_start("again"));
        spooled(3, &of_worker("SubagentStart", "again"));
        spooled(4, &session_start("other"));
        let resume = session_start_from("again", "resume");
        let (status, body) = raw(
            port,
            &format!(
                "POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\n{STAMP}: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resume}",
                token.as_str(),
                stamp_of(5).text(),
                resume.len()
            ),
        );
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
        // The files of the hooks handed go once the resume is answered, and the read waits for
        // that: a read that came while the segment that holds them was still in flight would leave
        // the hook of the other session that the segment holds to a pass.
        let settled = comes(|| waiting() == [stamp_of(4)]);
        let left = waiting();
        let log = Client::find(home.folder())
            .and_then(|client| client.ask("GET", "/v1/events?limit=1000", b"", WAIT))
            .unwrap_or_else(|why| panic!("the daemon does not answer: {why}"));
        let starts = of_kind(&log.body, "session.started")
            .into_iter()
            .filter(|start| start["data"]["harness_id"] == "again")
            .collect::<Vec<_>>();
        let at = serde_json::to_value(stamp_of(2).at).expect("a time is JSON");
        assert_eq!(
            starts.iter().map(|start| &start["at"]).collect::<Vec<_>>(),
            [&at],
            "the session started once, at the start of its first process: {starts:?}"
        );
        let reports = of_kind(&log.body, "session.reported")
            .into_iter()
            .filter(|report| report["data"]["about"] == starts[0]["id"])
            .map(|report| report["data"]["on"]["derived_from"].clone())
            .collect::<Vec<_>>();
        assert_eq!(
            reports,
            [serde_json::json!([])],
            "the start is reported as the first process gave it, a session started afresh"
        );
        // The starts and the resume in the order of the log, each with the harness's id of its
        // session: the start of another session that waited in the spool came with the read, after
        // the resume.
        let page: serde_json::Value =
            serde_json::from_slice(&log.body).expect("the page of the log reads");
        let events: Vec<&serde_json::Value> = page["items"]
            .as_array()
            .expect("the items of a page")
            .iter()
            .map(|item| &item["event"])
            .collect();
        let named: BTreeMap<String, String> = events
            .iter()
            .filter(|event| event["kind"] == "session.started")
            .map(|event| {
                (
                    event["session"].to_string(),
                    event["data"]["harness_id"]
                        .as_str()
                        .unwrap_or("")
                        .to_owned(),
                )
            })
            .collect();
        let order: Vec<String> = events
            .iter()
            .filter(|event| {
                ["session.started", "session.resumed"]
                    .contains(&event["kind"].as_str().unwrap_or(""))
            })
            .map(|event| {
                let name = named
                    .get(&event["session"].to_string())
                    .map_or("", String::as_str);
                format!("{} {name}", event["kind"].as_str().unwrap_or(""))
            })
            .collect();
        assert_eq!(
            order,
            [
                "session.started early",
                "session.started again",
                "session.resumed again",
                "session.started other"
            ],
            "the hooks of the session from before the resume came ahead of it, and the start of another session waited"
        );
        assert!(
            settled,
            "the files of the hooks from before the resume went, and the one of another session waited: {left:?}"
        );
        stop_serving(stop, &served);
    }

    /// A read of the API comes after every hook that the spool holds (the module doc, The
    /// serving): the start of a session that its shim kept in the spool while the daemon serves,
    /// as one whose time ran out, is in the views that answer the next read, though no pass of the
    /// drain came, and its file goes once it is settled. Without it, `hive tree` printed the root
    /// of a run without its session, and so without its model and its generation, until the next
    /// tick of the drain.
    #[test]
    fn a_read_of_the_api_comes_after_the_hooks_that_the_spool_holds() {
        let home = TestHome::new("read-after-spool").expect("a home of the test");
        let spooled = |n: u8, session: &str| {
            let kept = spool::keep(
                home.folder(),
                "claude-code",
                &stamp_of(n),
                session_start(session).as_bytes(),
                &spool::BOUND,
            );
            assert!(matches!(kept, Ok(spool::Kept::File(_))), "{kept:?}");
        };
        let empty = || spool::waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty());
        // A hook spooled before the start shows when the first pass ran, and no tick follows it.
        spooled(1, "early");
        let started = started(&home);
        let (stop, served) = serving_within(
            started,
            Bounds {
                spool: NEVER,
                ..Bounds::DAEMON
            },
        );
        assert!(comes(empty), "the first pass did not drain the spool");
        spooled(2, "late");
        let client = Client::find(home.folder())
            .unwrap_or_else(|why| panic!("the daemon is not found: {why}"));
        let runs = client
            .ask("GET", "/v1/runs", b"", WAIT)
            .unwrap_or_else(|why| panic!("the daemon does not answer: {why}"));
        let runs: serde_json::Value =
            serde_json::from_slice(&runs.body).expect("the page of the runs reads");
        let names: Vec<&str> = runs["items"]
            .as_array()
            .expect("the items of a page")
            .iter()
            .filter_map(|item| item["run"]["name"].as_str())
            .collect();
        assert!(
            names.contains(&"session-late"),
            "the read holds the run that the start of a session in the spool opened: {names:?}"
        );
        let log = client
            .ask("GET", "/v1/events?limit=1000", b"", WAIT)
            .unwrap_or_else(|why| panic!("the daemon does not answer: {why}"));
        assert_eq!(
            of_kind(&log.body, "session.started").len(),
            2,
            "each start of a session was taken once"
        );
        assert!(
            comes(empty),
            "the file of the hook taken ahead of the read goes once it is settled"
        );
        stop_serving(stop, &served);
    }

    /// The path of a launch, and those of the other commands that start a session, a rotation and the
    /// return to a session, once the contract holds them.
    fn that_start_one() -> Vec<String> {
        use hive_api::contract::routes::ROUTES;

        let one = "0192f0c1-2d3e-7a4b-8c5d-6e7f80910a1b";
        ["sessions.launch", "sessions.continue", "agents.rotate"]
            .into_iter()
            .filter_map(|id| ROUTES.iter().find(|route| route.id == id))
            .map(|route| route.path.replace("{session}", one).replace("{agent}", one))
            .collect()
    }

    /// The path of the command that sets a budget.
    const BUDGETS: &str = "/v1/budgets";

    /// The path of each command that comes after the spool: those that start a session, the one that sets a
    /// budget, the confirmation of the standing rules, the two on the order of the accounts, and the turn of the
    /// setting steer on.
    fn that_come_after_the_spool() -> Vec<String> {
        let mut paths = that_start_one();
        paths.push(BUDGETS.to_owned());
        paths.push("/v1/inbox/rules/confirm".to_owned());
        paths.extend(["/v1/account-order/skips", "/v1/account-order"].map(str::to_owned));
        paths.push(crate::daemon::paths::STEER_ON.to_owned());
        paths
    }

    /// Lets the hub of the test steer, and has it serve the commands on the order of the accounts.
    fn with_the_order(started: &Started) {
        let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
        hub.steers();
        hub.serving_resource(Box::new(crate::daemon::hub::testing::Orders));
    }

    /// Whether `body` refuses a command since the daemon does not know a session that runs.
    fn is_held_up(body: &str) -> bool {
        body.contains("does not know which process runs the session")
    }

    /// A command that starts a session or sets a budget, here that of the project of the session, a confirmation of
    /// the standing rules, a skip of an account, a new order of the accounts and the turn of steer on come after
    /// every hook that the spool holds, before the question whose they are (the module doc, The serving): a
    /// session whose start waits in the spool counts as one that may have sent it, over a real port and though no
    /// pass of the drain came. Without it, that session could launch another in the time before the pass, confirm
    /// rules of its own, or turn steer on by itself.
    #[test]
    fn a_command_that_any_session_may_have_sent_comes_after_the_hooks_that_the_spool_holds() {
        for path in &that_come_after_the_spool() {
            let home = TestHome::new("launch-after-spool").expect("a home of the test");
            let empty = || spool::waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty());
            // A hook spooled before the start shows when the first pass ran, and no tick follows it.
            // Its session ended, so it holds up nothing.
            spooled_at(&home, &stamp_of(1), &session_start("early"));
            let end = r#"{"hook_event_name":"SessionEnd","session_id":"early","cwd":"/work/shop","reason":"other"}"#;
            spooled_at(&home, &stamp_of(2), end);
            let started = started(&home);
            with_the_order(&started);
            let (stop, served) = serving_within(
                started,
                Bounds {
                    spool: NEVER,
                    ..Bounds::DAEMON
                },
            );
            assert!(comes(empty), "the first pass did not drain the spool");
            let client = Client::find(home.folder())
                .unwrap_or_else(|why| panic!("the daemon is not found: {why}"));
            let ask = |method: &str, path: &str, body: &[u8]| {
                client
                    .ask(method, path, body, WAIT)
                    .unwrap_or_else(|why| panic!("the daemon does not answer: {why}"))
            };
            let sent = if path == BUDGETS {
                let runs = ask("GET", "/v1/runs", b"").body;
                let runs: serde_json::Value = serde_json::from_slice(&runs).expect("JSON");
                let project = &runs["items"][0]["run"]["project"];
                assert!(project.is_string(), "the log names a project: {runs}");
                let place = serde_json::json!({ "kind": "project", "project": project });
                serde_json::json!({ "place": place, "cap": 1, "unit": "money" }).to_string()
            } else {
                "{}".to_owned()
            };
            let command = || {
                let answer = ask("POST", path, sent.as_bytes());
                (
                    answer.status,
                    String::from_utf8_lossy(&answer.body).into_owned(),
                )
            };
            let (status, body) = command();
            assert!(
                !is_held_up(&body),
                "{path}: no session runs: {status} {body}"
            );
            spooled_at(&home, &stamp_of(3), &session_start("late"));
            let (status, body) = command();
            assert_eq!(status, 422, "{path}: {body}");
            assert!(is_held_up(&body), "{path}: {body}");
            assert!(
                comes(empty),
                "the file of the hook taken ahead of the command goes once it is settled"
            );
            stop_serving(stop, &served);
        }
    }

    /// Such a command is answered `503 busy` and goes no further where the hub does not
    /// hold every hook of the spool: where its budget ran out while a job of one goes on, where the
    /// handing ended before the last hook, where a hook stays for a pass, also one that another hands, and
    /// where the spool does not read. A read of the API is answered all the same, and an interrupt and a stop,
    /// the brake of the person, wait for none. Once the hub holds them all, the command goes on to the
    /// question whose it is.
    #[test]
    fn a_command_that_any_session_may_have_sent_waits_for_no_less_than_every_hook_of_the_spool() {
        let home = TestHome::new("launch-past-budget").expect("a home of the test");
        let (held, release, beginning) = HeldFor::of("long");
        let started = started_reading(&home, Arc::new(held));
        with_the_order(&started);
        let drain = drain_of(&home, &started);
        let runtime = runtime_of_the_test();
        let ask = |method: &str, path: &str, before: &Before| {
            let request = axum::extract::Request::builder()
                .method(method)
                .uri(path)
                .header("Host", format!("127.0.0.1:{}", started.port))
                .header(
                    "Authorization",
                    format!("Bearer {}", started.token.as_str()),
                )
                .header("Content-Type", "application/json")
                .body(Body::from(if method == "POST" { "{}" } else { "" }))
                .expect("a request of the test");
            ruled_answer(&runtime, &started, before, ruling(), request)
        };
        // The answers to what it handed, and what became of each hook that another hands.
        let given_beside =
            |cut: bool, given: Vec<Answer>, others: &'static [Option<bool>]| -> Before {
                let given = Mutex::new(given);
                Some(Arc::new(move |_: &End, _: &mut Deadline| {
                    let mut given = given.lock().unwrap_or_else(PoisonError::into_inner);
                    Some(Ahead {
                        given: given.drain(..).map(Served::Whole).collect(),
                        cut,
                        waits: others.iter().map(|one| watch::channel(*one).1).collect(),
                        flying: Flying::default(),
                        settle: Box::new(|_| {}),
                    })
                }))
            };
        let given = |cut: bool, given: Vec<Answer>| given_beside(cut, given, &[]);
        let nothing: Before = Some(Arc::new(|_: &End, _: &mut Deadline| None));
        let unread = {
            let home = TestHome::new("launch-no-spool").expect("a home of the test");
            fs::write(home.folder().join("spool"), "a file and no folder").expect("a file");
            let drain = Arc::new(Drain {
                home: home.folder().to_owned(),
                ..Arc::into_inner(drain_of(&home, &started)).expect("the drain is of nobody else")
            });
            (before_of(&drain, &Hand::default()), home)
        };
        let busy = || server::refuse(ErrorCode::Busy);
        let taken = || server::refuse(ErrorCode::BadBody);
        for path in &that_come_after_the_spool() {
            for (case, before, goes_on) in [
                ("nothing waits", nothing.clone(), true),
                (
                    "each was settled",
                    given(false, vec![taken(), taken()]),
                    true,
                ),
                ("the handing was cut", given(true, vec![taken()]), false),
                (
                    "one stays for a pass",
                    given(false, vec![taken(), busy()]),
                    false,
                ),
                (
                    "another hands one, and it is settled",
                    given_beside(false, vec![taken()], &[Some(true)]),
                    true,
                ),
                (
                    "another hands one, and it stays for a pass",
                    given_beside(false, vec![taken()], &[Some(true), Some(false)]),
                    false,
                ),
                (
                    "another handed one and went",
                    given_beside(false, vec![taken()], &[None]),
                    false,
                ),
                ("the spool does not read", unread.0.clone(), false),
            ] {
                let (status, body) = ask("POST", path, &before)
                    .recv_timeout(WAIT)
                    .expect("the command is answered");
                let is_busy = status == StatusCode::SERVICE_UNAVAILABLE;
                assert_eq!(is_busy, !goes_on, "{path}, {case}: {status} {body}");
                assert_eq!(
                    body.contains("did not take every hook")
                        && body.contains("cannot read the folder spool"),
                    !goes_on,
                    "{path}, {case}: {body}"
                );
            }
        }
        let (status, _) = ask("GET", "/v1/runs", &given(true, vec![busy()]))
            .recv_timeout(WAIT)
            .expect("the read is answered");
        assert_eq!(status, StatusCode::OK, "a read is answered with less");
        for brake in ["interrupt", "stop"] {
            let path = format!("/v1/sessions/0192f0c1-2d3e-7a4b-8c5d-6e7f80910a1b/{brake}");
            let (status, body) = ask("POST", &path, &given(true, vec![busy()]))
                .recv_timeout(WAIT)
                .expect("the command is answered");
            assert!(!body.contains("did not take every hook"), "{brake}: {body}");
            assert_ne!(status, StatusCode::SERVICE_UNAVAILABLE, "{brake}: {body}");
        }
        // The budget runs out while the job of a hook goes on.
        spooled_at(&home, &stamp_at(1), &session_start("long"));
        let budget = Hand::default();
        let answers = ask("POST", "/v1/sessions", &before_of(&drain, &budget));
        beginning
            .recv_timeout(WAIT)
            .expect("the job of the hook holds the writer");
        assert!(comes(|| in_flight(&drain) == 1), "the hook is handed");
        assert!(answers.try_recv().is_err(), "the command waits for it");
        budget.pass();
        let (status, body) = answers.recv_timeout(WAIT).expect("it is answered");
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
        drop(release);
        let (status, body) = ask("POST", "/v1/sessions", &before_of(&drain, &Hand::default()))
            .recv_timeout(WAIT)
            .expect("the next command is answered");
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        // The turn of steer off takes a right away, and waits for no hook.
        let off = crate::daemon::paths::STEER_OFF;
        let (status, body) = ask("POST", off, &given(true, vec![busy()]))
            .recv_timeout(WAIT)
            .expect("the turn off is answered");
        assert!(!body.contains("did not take every hook"), "{body}");
        assert_ne!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
    }

    /// A read waits for the hooks of the spool at most its budget, and its answer is still within
    /// the wait of a command of the command line for a whole request.
    #[test]
    fn a_read_is_answered_within_the_wait_of_a_command() {
        assert!(
            READ_BUDGET * 2 <= crate::cli::client::WAIT,
            "a read waits up to {READ_BUDGET:?} for the spool, and a command waits {:?} for a whole request",
            crate::cli::client::WAIT
        );
    }

    /// Reads whose budget ran out while the writer works on a hook handed ahead of them are answered
    /// with what the hub holds: the one that handed the hooks of three sessions, whose first job
    /// holds the writer as one that brings a long folded session back does, and one that came
    /// after it and waits for the hooks that the first handed. The jobs go on without them: the
    /// hooks stay in flight, so that a pass meanwhile takes none of them, each is kept once, its
    /// file goes once its job ended, and the next read holds all three. The wait for the jobs that
    /// a read handed itself had no deadline, and a command whose read met three such sessions gave
    /// up after 10 s.
    #[test]
    fn a_read_past_its_budget_is_answered_while_the_jobs_handed_ahead_of_it_go_on() {
        let home = TestHome::new("read-past-budget").expect("a home of the test");
        let (held, release, beginning) =
            HeldFor::matching(r#""session_id":"long"#, Arc::new(ClaudeCode::observing()));
        let started = started_reading(&home, Arc::new(held));
        let page = page_of(&started.hub, &started.token, started.port);
        for n in 1..=3 {
            spooled_at(&home, &stamp_at(n), &session_start(&format!("long-{n}")));
        }
        let drain = drain_of(&home, &started);
        let budget = Hand::default();
        let before = before_of(&drain, &budget);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let read = |before: &Before| {
            let (answered, answers) = mpsc::channel();
            let (hub, proof, before) = (
                Arc::clone(&started.hub),
                started.proof.clone(),
                before.clone(),
            );
            let request = axum::extract::Request::builder()
                .method("GET")
                .uri("/v1/events?limit=1000")
                .header("Host", format!("127.0.0.1:{}", started.port))
                .header("Authorization", page.as_str())
                .body(Body::empty())
                .expect("a request of the test");
            runtime.spawn(async move {
                let response =
                    answer(&hub, &proof, &Stop::default(), &before, ruling(), request).await;
                let status = response.status();
                let body = axum::body::to_bytes(response.into_body(), usize::MAX).await;
                let _ = answered.send((status, body.map(|body| body.to_vec()).unwrap_or_default()));
            });
            answers
        };
        let first = read(&before);
        beginning
            .recv_timeout(WAIT)
            .expect("the job of the first hook holds the writer");
        assert!(
            comes(|| in_flight(&drain) == 3),
            "the first read hands the three hooks"
        );
        let second = read(&before);
        assert!(
            first.try_recv().is_err() && second.try_recv().is_err(),
            "each read waits for the hooks while its budget lasts"
        );
        budget.pass();
        for (which, answers) in [("the first", first), ("the second", second)] {
            let (status, page) = answers.recv_timeout(WAIT).unwrap_or_else(|why| {
                panic!("{which} read is not answered past its budget, while a job of a hook ahead of it goes on ({why})")
            });
            assert_eq!(status, StatusCode::OK, "{which} read");
            assert_eq!(
                of_kind(&page, "session.started").len(),
                0,
                "{which} read shows what the hub held"
            );
        }
        assert_eq!(in_flight(&drain), 3, "the hooks handed stay in flight");
        let meanwhile = drain.pass();
        assert!(
            meanwhile
                .as_ref()
                .is_ok_and(|passed| passed.taken == 0 && passed.unread == 0),
            "a pass takes none of the hooks in flight: {meanwhile:?}"
        );
        drop(release);
        assert!(
            comes(|| in_flight(&drain) == 0
                && spool::waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty())),
            "the hooks are settled once their jobs ended, though no read waits for them"
        );
        let (status, page) = read(&before_of(&drain, &Hand::default()))
            .recv_timeout(WAIT)
            .expect("the next read is answered");
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            of_kind(&page, "session.started").len(),
            3,
            "each start of a session was taken once"
        );
        let after = drain.pass();
        assert!(
            after.as_ref().is_ok_and(|passed| passed.taken == 0),
            "a pass takes none of them again: {after:?}"
        );
        let jobs = 1 + beginning.try_iter().count();
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
        assert_eq!(jobs, 3, "each hook is one job");
    }

    /// A hook that ends a turn or a session, here a `SessionEnd`, is answered once its own job and
    /// the jobs of the hooks of the spool handed ahead of it are kept, and the files of those hooks
    /// are settled after the answer, which never waits for them (the module doc, The serving). The
    /// drain of the test hands the end of a worker ahead of the `SessionEnd` as the drain of the
    /// daemon does, and its settling waits until the test lets it go: the `SessionEnd` is answered
    /// while it waits, and the log then holds the end of the worker, kept ahead of the end of the
    /// session.
    #[test]
    fn a_hook_that_ends_a_turn_is_answered_before_the_files_of_the_hooks_ahead_of_it_are_settled() {
        let home = TestHome::new("answered-ahead").expect("a home of the test");
        let started = started_reading(&home, Arc::new(ClaudeCode::observing()));
        let (hub, proof) = (Arc::clone(&started.hub), started.proof.clone());
        let host = format!("127.0.0.1:{}", started.port);
        let bearer = format!("Bearer {}", started.token.as_str());
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let request = |n: u8, input: String| {
            axum::extract::Request::builder()
                .method("POST")
                .uri("/hooks/claude-code")
                .header("Host", &host)
                .header("Authorization", &bearer)
                .header(STAMP, stamp_of(n).text())
                .header("Content-Type", "application/json")
                .body(Body::from(input))
                .expect("a request of the test")
        };
        // The settling tells the test what became of the hook handed ahead, and then waits until
        // the test lets it go, or goes.
        let (told, telling) = mpsc::channel::<Vec<io::Result<()>>>();
        let (release, released) = mpsc::channel::<()>();
        let held = Mutex::new(Some((told, released)));
        let before: Before = Some({
            let (hub, host, bearer) = (Arc::clone(&hub), host.clone(), bearer.clone());
            let end = of_worker("SubagentStop", "ending");
            Arc::new(move |_: &End, _: &mut Deadline| {
                let (told, released) =
                    held.lock().unwrap_or_else(PoisonError::into_inner).take()?;
                let stamp = stamp_of(5).text();
                let given = hub
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .serve(&Request {
                        method: "POST",
                        path: "/hooks/claude-code",
                        query: "",
                        headers: &[("Host", &host), ("Authorization", &bearer), (STAMP, &stamp)],
                        body: end.as_bytes(),
                    });
                Some(Ahead {
                    given: vec![given],
                    cut: false,
                    waits: Vec::new(),
                    flying: Flying::default(),
                    settle: Box::new(move |taken| {
                        let _ = told.send(taken);
                        let _ = released.recv();
                    }),
                })
            })
        });
        for (n, input) in [
            (2, session_start("ending")),
            (3, of_worker("SubagentStart", "ending")),
        ] {
            let answered = runtime.block_on(answer(
                &hub,
                &proof,
                &Stop::default(),
                &before,
                ruling(),
                request(n, input),
            ));
            assert_eq!(answered.status(), StatusCode::OK);
        }
        let (answered, answers) = mpsc::channel();
        runtime.spawn({
            let (hub, proof, before, end) = (
                Arc::clone(&hub),
                proof.clone(),
                before.clone(),
                request(6, session_end("ending")),
            );
            async move {
                let response = answer(&hub, &proof, &Stop::default(), &before, ruling(), end).await;
                let _ = answered.send(response.status());
            }
        });
        let status = answers.recv_timeout(WAIT).unwrap_or_else(|why| {
            panic!("the SessionEnd is not answered {WAIT:?} after it came, while the settling of the files of the hook ahead of it waits: the answer waits for the files of the spool ({why})")
        });
        assert_eq!(status, StatusCode::OK);
        let taken = telling
            .recv_timeout(WAIT)
            .expect("the hook ahead of the SessionEnd is settled");
        assert!(
            matches!(taken.as_slice(), [Ok(())]),
            "the hook ahead of the SessionEnd was taken: {taken:?}"
        );
        let (_, page) = asked(&started, "GET", "/v1/events?limit=1000", b"");
        assert_eq!(
            in_order(&page, &["agent.finished", "session.ended"]),
            ["agent.finished", "session.ended"],
            "the end of the worker handed ahead was kept ahead of the end of its session"
        );
        drop(release);
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
    }

    thread_local! {
        /// The bodies of which this thread read a member ([`member`]).
        pub(super) static MEMBERS: Cell<u64> = const { Cell::new(0) };
    }

    /// A stamped start of a session of Claude Code that takes up a session again, from the source
    /// `resume` or `compact`, comes after the hooks of the spool of its session as an end does, with
    /// the budget of 5 seconds that setup gives its hook. A start of a session that the harness has
    /// just made, from `startup`, `clear` or `fork`, a start of a word that no release named, one
    /// that names no source and one without a stamp do not, and the body of a start whose text
    /// names neither source is not read.
    #[test]
    fn a_stamped_start_that_takes_a_session_up_again_comes_after_the_spool_of_its_session() {
        let stamp = stamp_of(1).text();
        let stamped = [(STAMP, stamp.as_str())];
        let hook = Some(Own::Hook {
            harness: "claude-code",
        });
        let read = |headers: &[(&str, &str)], body: &str| {
            ends(hook.as_ref(), headers, body.as_bytes())
                .map(|end| (end.stamp, end.whose, end.budget))
        };
        for source in ["resume", "compact"] {
            assert_eq!(
                read(&stamped, &session_start_from("s", source)),
                Some((
                    stamp_of(1),
                    Whose::Session(Some("s".to_owned())),
                    Duration::from_secs(5)
                )),
                "{source}"
            );
        }
        for source in ["clear", "fork", "later"] {
            assert_eq!(
                read(&stamped, &session_start_from("s", source)),
                None,
                "{source}"
            );
        }
        assert_eq!(
            read(
                &stamped,
                r#"{"hook_event_name":"SessionStart","session_id":"resume"}"#
            ),
            None,
            "a start that names no source"
        );
        assert_eq!(
            read(&[], &session_start_from("s", "resume")),
            None,
            "no stamp"
        );
        let members = MEMBERS.with(Cell::get);
        assert_eq!(read(&stamped, &session_start("s")), None, "startup");
        assert_eq!(
            MEMBERS.with(Cell::get),
            members,
            "the body of a start from startup is not read"
        );
    }

    /// A hook of Claude Code with a stamp at one of the four points that the harness waits for is
    /// one that ends a turn or a session, with its session and the budget of its point, and nothing
    /// else is: another point, a hook without a stamp, the hook of another harness and a status
    /// line. The stamp is read first, so the body of a hook without one is not read, and of the body
    /// only the point and the session are read: a member that no number of Rust holds, past the
    /// range of `f64`, keeps no end from being one.
    #[test]
    fn only_a_stamped_hook_of_a_point_that_waits_ends_a_turn_or_a_session() {
        let stamp = stamp_of(1).text();
        let stamped = [(STAMP, stamp.as_str())];
        let hook = Some(Own::Hook {
            harness: "claude-code",
        });
        let input = |point: &str| format!(r#"{{"hook_event_name":"{point}","session_id":"s"}}"#);
        let read = |own: Option<&Own<'_>>, headers: &[(&str, &str)], body: &[u8]| {
            ends(own, headers, body).map(|end| (end.stamp, end.whose, end.budget))
        };
        let ended = |budget: u64| {
            Some((
                stamp_of(1),
                Whose::Session(Some("s".to_owned())),
                Duration::from_millis(budget),
            ))
        };
        for (point, budget) in [
            ("Stop", 5000),
            ("StopFailure", 5000),
            ("Interrupt", 5000),
            ("SessionEnd", 1500),
        ] {
            assert_eq!(
                read(hook.as_ref(), &stamped, input(point).as_bytes()),
                ended(budget),
                "{point}"
            );
        }
        for point in [
            "PreToolUse",
            "SubagentStop",
            "PostToolUse",
            "UserPromptSubmit",
        ] {
            assert_eq!(
                read(hook.as_ref(), &stamped, input(point).as_bytes()),
                None,
                "{point}"
            );
        }
        let stop = input("Stop");
        let members = MEMBERS.with(Cell::get);
        assert_eq!(read(hook.as_ref(), &[], stop.as_bytes()), None, "no stamp");
        assert_eq!(
            MEMBERS.with(Cell::get),
            members,
            "the body of a hook without a stamp is not read"
        );
        for other in [
            Own::Hook { harness: "another" },
            Own::StatusLine {
                harness: "claude-code",
            },
        ] {
            assert_eq!(read(Some(&other), &stamped, stop.as_bytes()), None);
        }
        assert_eq!(read(None, &stamped, stop.as_bytes()), None);
        assert_eq!(
            read(hook.as_ref(), &stamped, br#"{"hook_event_name":"Stop""#),
            None,
            "an input that does not read"
        );
        assert_eq!(
            read(
                hook.as_ref(),
                &stamped,
                br#"{"hook_event_name":"Stop","session_id":"s","tool_response":{"size":1e400}}"#
            ),
            ended(5000),
            "the rest of the body is not built"
        );
    }

    /// The budget of a hook that ends a turn or a session counts from the time of its stamp, as its
    /// shim counts it: what is left of it at a later time, and all of it at a time before the stamp.
    #[test]
    fn the_budget_of_an_end_counts_from_the_time_of_its_stamp() {
        let at =
            |millis: i64| Timestamp::from_unix_millis(1_893_456_000_000 + millis).expect("a time");
        let end = |point: &str| End {
            stamp: Stamp {
                at: at(0),
                seed: [1; SEED_BYTES],
            },
            whose: Whose::Session(None),
            budget: budget(point).expect("a point that ends a turn or a session"),
        };
        let millis = Duration::from_millis;
        assert_eq!(end("SessionEnd").left(at(0)), millis(1500));
        assert_eq!(end("SessionEnd").left(at(400)), millis(1100));
        assert_eq!(
            end("SessionEnd").left(at(-250)),
            millis(1500),
            "a stamp later than the clock has all of it"
        );
        assert_eq!(end("Stop").left(at(4999)), millis(1));
        assert_eq!(end("Interrupt").left(at(9000)), Duration::ZERO);
        assert_eq!(budget("SubagentStop"), None);
    }

    /// The adapter of Claude Code, whose observation of an input of the session `held` says that it
    /// began and then waits until the test lets it go: the job of such a hook holds the writer of
    /// the store meanwhile, as a commit that stalls does, while the jobs of other sessions that came
    /// before it pass. One made by [`HeldFor::matching`] holds the inputs that hold given text, and
    /// observes through a given adapter.
    struct HeldFor {
        adapter: Arc<dyn Adapter>,
        named: String,
        began: Mutex<mpsc::Sender<()>>,
        released: Mutex<mpsc::Receiver<()>>,
    }

    impl HeldFor {
        /// The adapter that holds the jobs of `held`, the end that lets them go, and the channel
        /// that says each job that began to wait.
        fn of(held: &'static str) -> (Self, mpsc::Sender<()>, mpsc::Receiver<()>) {
            Self::matching(
                &format!(r#""session_id":"{held}""#),
                Arc::new(ClaudeCode::observing()),
            )
        }

        /// The adapter that holds the jobs of the inputs that hold `named`, and observes through
        /// `adapter`, with the end that lets them go and the channel that says each job that began
        /// to wait.
        fn matching(
            named: &str,
            adapter: Arc<dyn Adapter>,
        ) -> (Self, mpsc::Sender<()>, mpsc::Receiver<()>) {
            let (began, beginning) = mpsc::channel();
            let (release, released) = mpsc::channel();
            let adapter = Self {
                adapter,
                named: named.to_owned(),
                began: Mutex::new(began),
                released: Mutex::new(released),
            };
            (adapter, release, beginning)
        }
    }

    impl Adapter for HeldFor {
        fn declaration(&self) -> &Declaration {
            self.adapter.declaration()
        }

        fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
            let named = self.named.as_bytes();
            if input.bytes.windows(named.len()).any(|part| part == named) {
                let _ = self
                    .began
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .send(());
                let _ = self
                    .released
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(WAIT);
            }
            self.adapter.observe(input, cx)
        }

        fn reply(&self, point: Point, answer: &RuleAnswer, tested: Option<&Tested>) -> Vec<u8> {
            self.adapter.reply(point, answer, tested)
        }

        fn control(&self) -> Option<&dyn Control> {
            self.adapter.control()
        }
    }

    /// The adapter of Claude Code, whose job panics at an input of the worker `w-fails`, as a job
    /// that the keeper loses: the hub answers its hook `500`.
    struct Failing(ClaudeCode);

    impl Adapter for Failing {
        fn declaration(&self) -> &Declaration {
            self.0.declaration()
        }

        fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
            let fails = br#""agent_id":"w-fails""#;
            assert!(
                !input.bytes.windows(fails.len()).any(|part| part == fails),
                "the job of the worker w-fails is lost"
            );
            self.0.observe(input, cx)
        }

        fn reply(&self, point: Point, answer: &RuleAnswer, tested: Option<&Tested>) -> Vec<u8> {
            self.0.reply(point, answer, tested)
        }

        fn control(&self) -> Option<&dyn Control> {
            self.0.control()
        }
    }

    /// The stamp of the `n`th hook of a test of the handing ahead of an end: `n` milliseconds after
    /// the time of the clock of the daemons of the tests, so that the budget of an end is all left.
    fn stamp_at(n: u32) -> Stamp {
        let mut seed = [0_u8; SEED_BYTES];
        seed[..4].copy_from_slice(&n.to_be_bytes());
        Stamp {
            at: Timestamp::from_unix_millis(1_893_456_000_000 + i64::from(n)).expect("a time"),
            seed,
        }
    }

    /// Keeps `input` in the spool of a test under `stamp`, as the shim keeps a hook that it could not
    /// hand over.
    fn spooled_at(home: &TestHome, stamp: &Stamp, input: &str) {
        let kept = spool::keep(
            home.folder(),
            "claude-code",
            stamp,
            input.as_bytes(),
            &spool::BOUND,
        );
        assert!(matches!(kept, Ok(spool::Kept::File(_))), "{kept:?}");
    }

    /// The input of a hook of the worker `worker` of the session `session` of Claude Code at
    /// `point`.
    fn of_worker_named(point: &str, session: &str, worker: &str) -> String {
        format!(
            r#"{{"hook_event_name":"{point}","session_id":"{session}","agent_id":"{worker}","agent_type":"Explore"}}"#
        )
    }

    /// The input of the end of a turn of the session `session` of Claude Code.
    fn turn_end(session: &str) -> String {
        format!(r#"{{"hook_event_name":"Stop","session_id":"{session}","stop_hook_active":false}}"#)
    }

    /// The drain of a started daemon of a test, as `serve_within` makes it.
    fn drain_of(home: &TestHome, started: &Started) -> Arc<Drain> {
        drain_over(home, &started.hub, (started.port, &started.token))
    }

    /// A drain over the hub `hub` of a daemon of a test at `port`, which takes `token`.
    fn drain_over(
        home: &TestHome,
        hub: &Arc<Mutex<Hub<SqliteStore>>>,
        (port, token): (u16, &Token),
    ) -> Arc<Drain> {
        let doors = (hub.lock().unwrap_or_else(PoisonError::into_inner)).doors();
        let clock = (hub.lock().unwrap_or_else(PoisonError::into_inner)).clock();
        Arc::new(Drain {
            home: home.folder().to_owned(),
            hub: Arc::clone(hub),
            port,
            token: token.clone(),
            diagnostics: Diagnostics::new().0,
            doors,
            waiting: of_the_waiting(hub),
            clock,
            stopping: Arc::default(),
            flight: Arc::default(),
            sessions: Mutex::default(),
            missed: Mutex::default(),
            cut: Arc::default(),
            nowhere: Mutex::default(),
            took_all: (hub.lock().unwrap_or_else(PoisonError::into_inner)).spool_taken(),
            stands: Arc::new(|| true),
        })
    }

    /// The handing ahead of an end through `drain`, as `serve_within` gives it to the handler, but
    /// for the budget of the end: it ends with `budget`, and no time ends it.
    fn before_of(drain: &Arc<Drain>, budget: &Hand) -> Before {
        let (drain, budget) = (Arc::clone(drain), budget.clone());
        Some(Arc::new(move |end: &End, within: &mut Deadline| {
            *within = budget.deadline();
            drain.ahead(end, within)
        }))
    }

    /// A hook of Claude Code with `stamp`, as the shim posts it to a started daemon of a test.
    fn hook_of(started: &Started, stamp: &Stamp, input: String) -> axum::extract::Request {
        axum::extract::Request::builder()
            .method("POST")
            .uri("/hooks/claude-code")
            .header("Host", format!("127.0.0.1:{}", started.port))
            .header(
                "Authorization",
                format!("Bearer {}", started.token.as_str()),
            )
            .header(STAMP, stamp.text())
            .header("Content-Type", "application/json")
            .body(Body::from(input))
            .expect("a request of the test")
    }

    /// Answers `request` on `runtime` through the handler, with the handing `before`, as a task of
    /// its own: the channel on which its status comes.
    fn answering(
        runtime: &tokio::runtime::Runtime,
        started: &Started,
        before: &Before,
        request: axum::extract::Request,
    ) -> mpsc::Receiver<StatusCode> {
        let (answered, answers) = mpsc::channel();
        let (hub, proof, before) = (
            Arc::clone(&started.hub),
            started.proof.clone(),
            before.clone(),
        );
        runtime.spawn(async move {
            let response = answer(&hub, &proof, &Stop::default(), &before, ruling(), request).await;
            let _ = answered.send(response.status());
        });
        answers
    }

    /// The kinds of the events of the log of a started daemon of a test, in the order of the log,
    /// with the kind of each event that names a worker marked `worker`: `agent.started worker`.
    fn logged(started: &Started) -> Vec<String> {
        events_of(started)
            .iter()
            .map(|event| {
                let kind = event["kind"].as_str().unwrap_or_default();
                if event["data"]["worker"].is_object() {
                    format!("{kind} worker")
                } else {
                    kind.to_owned()
                }
            })
            .collect()
    }

    /// The events of the log of a started daemon of a test, in the order of the log.
    fn events_of(started: &Started) -> Vec<serde_json::Value> {
        let reader = started
            .hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .reader_apart();
        let mut events = Vec::new();
        let mut after = None;
        loop {
            let page = reader
                .read(
                    &Scope::All,
                    after.as_ref(),
                    NonZeroUsize::new(1000).expect("a limit"),
                )
                .expect("the log reads");
            for entry in &page.entries {
                if let Entry::Event(stored) = entry {
                    events.push(serde_json::from_str(stored.text.get()).expect("an event reads"));
                }
            }
            if !page.more {
                return events;
            }
            after = page.until;
        }
    }

    /// The files in flight of `drain`.
    fn in_flight(drain: &Drain) -> usize {
        drain
            .flight
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    /// With more hooks of one session in the spool than the queue of the keeper takes, and a writer
    /// that stalls on the first of them (the review of #365): once a pass learned their session,
    /// the end of another session reads and hands none of them and is answered at once, and the
    /// end of the spooled session waits for room within its budget. That one is answered `503` once
    /// its budget ran out and a pass takes it after the hooks ahead of it, or is answered once they
    /// are kept: its events come after theirs either way. The keeper takes eight jobs into its
    /// queue, and the spool holds four times as many hooks: each hook that the spool keeps is two
    /// writes synced to the disk, which for more than the queue of the daemon took most of two
    /// minutes on a runner of Windows.
    #[test]
    fn an_end_hands_the_spool_of_its_own_session_alone_and_keeps_its_order() {
        let home = TestHome::new("big-spool").expect("a home of the test");
        let (held, release, beginning) = HeldFor::of("spooled");
        let queue = NonZeroUsize::new(8).expect("a queue");
        let started = started_reading_queued(&home, Arc::new(held), queue);
        let n = u32::try_from(4 * queue.get()).expect("a count of hooks");
        spooled_at(&home, &stamp_at(1), &session_start("spooled"));
        for i in 2..=n {
            let worker = format!("w{i}");
            let input = of_worker_named("SubagentStart", "spooled", &worker);
            spooled_at(&home, &stamp_at(i), &input);
        }
        let drain = drain_of(&home, &started);
        // A pass that left them learns their session, as one does after a keeper that is busy.
        drain.learn();
        let budget = Hand::default();
        let before = before_of(&drain, &budget);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let other = hook_of(&started, &stamp_at(n + 2), session_end("other"));
        let status = answering(&runtime, &started, &before, other)
            .recv_timeout(WAIT)
            .expect("the end of another session is answered while the spooled session is held");
        assert_eq!(status, StatusCode::OK, "the end of another session");
        assert_eq!(
            beginning.try_iter().count(),
            0,
            "the end of another session handed none of the hooks of the spooled session"
        );
        // A hook of its own holds the writer first: the writer takes every job that waits into its
        // group before it runs the first, so without it no count of the hooks handed would be sure.
        let first = answering(
            &runtime,
            &started,
            &None,
            hook_of(
                &started,
                &stamp_at(n + 3),
                of_worker_named("SubagentStart", "spooled", "w0"),
            ),
        );
        beginning
            .recv_timeout(WAIT)
            .expect("the hook of its own holds the writer");
        let end = hook_of(&started, &stamp_at(n + 1), session_end("spooled"));
        let answers = answering(&runtime, &started, &before, end);
        assert!(
            comes(|| in_flight(&drain) == queue.get()),
            "the hooks of the spooled session fill the queue"
        );
        budget.pass();
        let status = answers
            .recv_timeout(WAIT)
            .expect("the end of the spooled session is answered once its budget ran out");
        drop(release);
        assert_eq!(
            first
                .recv_timeout(WAIT)
                .expect("the hook of its own is answered"),
            StatusCode::OK
        );
        assert!(
            comes(|| in_flight(&drain) == 0),
            "the hooks handed ahead of the end are settled once the writer goes on"
        );
        if status == StatusCode::SERVICE_UNAVAILABLE {
            // Its shim spools it, and a pass takes it after the rest, in the order of the stamps.
            spooled_at(&home, &stamp_at(n + 1), &session_end("spooled"));
            let drained = drain.pass();
            assert!(
                drained.as_ref().is_ok_and(|drained| drained.taken >= 1),
                "{drained:?}"
            );
        } else {
            assert_eq!(status, StatusCode::OK, "the end of the spooled session");
        }
        assert!(
            spool::waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty()),
            "every hook of the spool is taken"
        );
        let kinds = logged(&started);
        let started_workers = kinds
            .iter()
            .filter(|kind| *kind == "agent.started worker")
            .count();
        assert_eq!(started_workers, n as usize, "every worker started once");
        assert!(
            kinds
                .iter()
                .rposition(|kind| kind == "agent.started worker")
                < kinds.iter().rposition(|kind| kind == "session.ended"),
            "the end of the spooled session is kept after the hooks of its spool ({status}): {:?}",
            &kinds[kinds.len().saturating_sub(4)..]
        );
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
    }

    /// The hooks handed ahead of an end, and then its own job, wait for room in the queue of the
    /// keeper where the jobs of its own handing filled it: once the writer goes on, the end is
    /// answered, and not refused for its own handing.
    #[test]
    fn an_end_waits_for_room_for_the_hooks_that_it_hands_and_is_not_refused_for_them() {
        let home = TestHome::new("room").expect("a home of the test");
        let (held, release, beginning) = HeldFor::of("spooled");
        let started = started_reading_queued(
            &home,
            Arc::new(held),
            NonZeroUsize::new(1).expect("a queue"),
        );
        for i in 1..=4 {
            let worker = format!("w{i}");
            let input = of_worker_named("SubagentStart", "spooled", &worker);
            spooled_at(&home, &stamp_at(i), &input);
        }
        let drain = drain_of(&home, &started);
        let before = before_of(&drain, &Hand::default());
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let answers = answering(
            &runtime,
            &started,
            &before,
            hook_of(&started, &stamp_at(5), turn_end("spooled")),
        );
        beginning
            .recv_timeout(WAIT)
            .expect("the first hook handed ahead of the end holds the writer");
        // A hook of another session is refused once the queue is full: the handing waits for room.
        let host = format!("127.0.0.1:{}", started.port);
        let bearer = format!("Bearer {}", started.token.as_str());
        let probe = of_worker_named("SubagentStart", "probe", "p1");
        assert!(
            comes(|| {
                let served = started
                    .hub
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .serve(&Request {
                        method: "POST",
                        path: "/hooks/claude-code",
                        query: "",
                        headers: &[("Host", &host), ("Authorization", &bearer)],
                        body: probe.as_bytes(),
                    });
                matches!(served, Served::Whole(answer) if answer.status == 503)
            }),
            "the queue of the keeper fills"
        );
        drop(release);
        let status = answers
            .recv_timeout(WAIT)
            .expect("the end is answered once the writer goes on");
        assert_eq!(
            status,
            StatusCode::OK,
            "the end waited for room for the hooks of its own handing"
        );
        assert!(
            comes(|| in_flight(&drain) == 0
                && spool::waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty())),
            "the hooks handed ahead are taken and their files go"
        );
        let kinds = logged(&started);
        assert!(
            kinds
                .iter()
                .filter(|kind| *kind == "agent.started worker")
                .count()
                >= 4,
            "the four workers of the spool started, and the hook of another session where it had room: {kinds:?}"
        );
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
    }

    /// Two ends of one session that come while the jobs of the hooks of the spool handed ahead of
    /// the first wait hand each of those hooks once (the review of #365), and a pass of the drain in
    /// the meantime takes none of them: each is in flight until its job ended and its file is
    /// settled.
    #[test]
    fn the_hooks_of_the_spool_in_flight_are_handed_once_however_many_ends_come() {
        let home = TestHome::new("in-flight").expect("a home of the test");
        let (held, release, beginning) = HeldFor::of("a");
        let started = started_reading(&home, Arc::new(held));
        let n: u32 = 10;
        for i in 1..=n {
            let worker = format!("w{i}");
            spooled_at(
                &home,
                &stamp_at(i),
                &of_worker_named("SubagentStart", "a", &worker),
            );
        }
        let drain = drain_of(&home, &started);
        let (handed, handings) = mpsc::channel::<()>();
        let handed = Mutex::new(handed);
        let before: Before = Some({
            let drain = Arc::clone(&drain);
            Arc::new(move |end: &End, within: &mut Deadline| {
                *within = Hand::default().deadline();
                let ahead = drain.ahead(end, within);
                let _ = handed
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .send(());
                ahead
            })
        });
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let mut answers = Vec::new();
        for (input, i) in [(turn_end("a"), n + 1), (session_end("a"), n + 2)] {
            answers.push(answering(
                &runtime,
                &started,
                &before,
                hook_of(&started, &stamp_at(i), input),
            ));
            handings
                .recv_timeout(WAIT)
                .expect("the handing ahead of the end ran");
        }
        let pass = {
            let drain = Arc::clone(&drain);
            thread::spawn(move || drain.pass())
        };
        let passed = pass.join().expect("the pass ends");
        assert!(
            passed
                .as_ref()
                .is_ok_and(|passed| passed.taken == 0 && passed.unread == 0),
            "a pass takes none of the hooks in flight: {passed:?}"
        );
        drop(release);
        for answers in answers {
            let status = answers.recv_timeout(WAIT).expect("each end is answered");
            assert_eq!(status, StatusCode::OK);
        }
        assert!(
            comes(|| in_flight(&drain) == 0
                && spool::waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty())),
            "the files go once"
        );
        let jobs = beginning.try_iter().count();
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
        assert_eq!(
            jobs,
            n as usize + 2,
            "each hook of the spool is one job, and each end one"
        );
    }

    /// Where a hook handed ahead of an end stays for a later pass, as one whose job was lost, the
    /// end is answered `503`, so that its shim spools it and a pass takes it after that one; a hook
    /// refused for what it holds is moved aside, and holds no end back.
    #[test]
    fn an_end_after_a_hook_ahead_of_it_that_stays_for_a_pass_is_answered_503() {
        let home = TestHome::new("ahead-fails").expect("a home of the test");
        let started = started_reading(&home, Arc::new(Failing(ClaudeCode::observing())));
        let input = of_worker_named("SubagentStart", "s", "w-fails");
        spooled_at(&home, &stamp_at(1), &input);
        let drain = drain_of(&home, &started);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let end = hook_of(&started, &stamp_at(2), session_end("s"));
        let status = answering(
            &runtime,
            &started,
            &before_of(&drain, &Hand::default()),
            end,
        )
        .recv_timeout(WAIT)
        .expect("the end is answered");
        assert_eq!(
            status,
            StatusCode::SERVICE_UNAVAILABLE,
            "the job of the hook ahead of the end was lost"
        );
        assert!(
            comes(|| in_flight(&drain) == 0),
            "the hook ahead is settled"
        );
        assert_eq!(
            spool::waiting(home.folder()).map(|hooks| hooks.len()).ok(),
            Some(1),
            "the hook whose job was lost stays for a pass"
        );
        let refused: Before = Some(Arc::new(|_: &End, _: &mut Deadline| {
            Some(Ahead {
                given: vec![Served::Whole(server::refuse(ErrorCode::BadBody))],
                cut: false,
                waits: Vec::new(),
                flying: Flying::default(),
                settle: Box::new(|_| {}),
            })
        }));
        let end = hook_of(&started, &stamp_at(3), session_end("t"));
        let status = answering(&runtime, &started, &refused, end)
            .recv_timeout(WAIT)
            .expect("the end is answered");
        assert_eq!(
            status,
            StatusCode::OK,
            "a hook refused for what it holds holds no end back"
        );
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
    }

    /// The stamp of the `n`th hook of a test of the handing ahead of an end, `back` before the time
    /// of the clock of the daemons of the tests and `n` milliseconds after that: an end of it has
    /// that much less of its budget left.
    fn stamp_back(n: u32, back: Duration) -> Stamp {
        let back = i64::try_from(back.as_millis()).expect("a short time");
        Stamp {
            at: Timestamp::from_unix_millis(1_893_456_000_000 + i64::from(n) - back)
                .expect("a time"),
            ..stamp_at(n)
        }
    }

    /// The handing ahead of an end through `drain`, as [`before_of`] gives it, which says how many
    /// files of the spool each handing read. Where `late` is set, it first waits until the deadline
    /// of the budget of its end has passed.
    fn counting(drain: &Arc<Drain>, late: bool) -> (Before, mpsc::Receiver<u64>) {
        let (read, reads) = mpsc::channel();
        let read = Mutex::new(read);
        let drain = Arc::clone(drain);
        let before: Before = Some(Arc::new(move |end: &End, within: &mut Deadline| {
            if late {
                tokio::runtime::Handle::current().block_on(&mut *within);
            } else {
                *within = Hand::default().deadline();
            }
            let from = spool::testing::reads();
            let ahead = drain.ahead(end, within);
            let _ = read
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .send(spool::testing::reads() - from);
            ahead
        }));
        (before, reads)
    }

    /// The number of starts of workers in the log of a started daemon of a test.
    fn workers_started(started: &Started) -> usize {
        logged(started)
            .iter()
            .filter(|kind| *kind == "agent.started worker")
            .count()
    }

    /// A client that goes while its end hands the hooks of the spool ahead of it, as a shim whose
    /// time ran out (the narrow check of #365), leaves the handing and the serving of the end to
    /// their task: each hook handed is kept once, its file is settled and leaves the files in
    /// flight, and no pass takes it again.
    #[test]
    fn an_end_whose_client_goes_while_it_hands_still_settles_what_it_handed_once() {
        let home = TestHome::new("goes-ahead").expect("a home of the test");
        let (held, release, beginning) =
            HeldFor::matching(r#""agent_id":"w"#, Arc::new(ClaudeCode::observing()));
        let started = started_reading_queued(
            &home,
            Arc::new(held),
            NonZeroUsize::new(1).expect("a queue"),
        );
        for i in 1..=3 {
            let worker = format!("w{i}");
            spooled_at(
                &home,
                &stamp_at(i),
                &of_worker_named("SubagentStart", "s", &worker),
            );
        }
        let drain = drain_of(&home, &started);
        let before = before_of(&drain, &Hand::default());
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let (hub, proof) = (Arc::clone(&started.hub), started.proof.clone());
        let request = hook_of(&started, &stamp_at(4), turn_end("s"));
        let client = runtime.spawn(async move {
            answer(&hub, &proof, &Stop::default(), &before, ruling(), request)
                .await
                .status()
        });
        beginning
            .recv_timeout(WAIT)
            .expect("the first hook handed holds the writer");
        // The client goes while the handing waits for room, as a shim whose time ran out.
        client.abort();
        drop(release);
        let settled = comes(|| {
            in_flight(&drain) == 0
                && spool::waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty())
        });
        assert!(
            settled,
            "the hooks handed are settled and leave the files in flight once the client went: {} in flight, {:?} in the spool",
            in_flight(&drain),
            spool::waiting(home.folder()).map(|hooks| hooks.len())
        );
        let passed = drain.pass();
        assert!(
            passed.as_ref().is_ok_and(|passed| passed.taken == 0),
            "a pass takes none of them again: {passed:?}"
        );
        let workers = workers_started(&started);
        let jobs = 1 + beginning.try_iter().count();
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
        assert_eq!(workers, 3, "each hook handed is kept");
        assert_eq!(jobs, 3, "each hook handed is one job, taken once");
    }

    /// An end reads no file of the spool that the drain knows to be of another session, and none
    /// once its budget ran out (the narrow check of #365). A pass that the keeper refused at its
    /// first hook leaves the hooks of two sessions in the spool, and reads the session of each once.
    /// The end of a session with nothing spooled then reads none of their files and is answered,
    /// the end of the session with one hook spooled reads that one alone, a file spooled later is
    /// read by the first end that meets it alone, and an end whose budget ran out reads none and is
    /// answered `503`. The bound is a count of reads, which holds on a machine at any load: no end
    /// of the test hands more than one hook within its budget.
    #[test]
    fn an_end_reads_no_file_of_another_session_that_the_drain_knows_and_none_past_its_budget() {
        let home = TestHome::new("reads-of-ends").expect("a home of the test");
        let (held, release, beginning) = HeldFor::of("held");
        let started = started_reading_queued(
            &home,
            Arc::new(held),
            NonZeroUsize::new(1).expect("a queue"),
        );
        let n: u32 = 100;
        for i in 1..=n {
            let worker = format!("w{i}");
            let input = of_worker_named("SubagentStart", "spooled", &worker);
            spooled_at(&home, &stamp_at(i), &input);
        }
        let one = of_worker_named("SubagentStart", "one", "o1");
        spooled_at(&home, &stamp_at(n + 1), &one);
        let drain = drain_of(&home, &started);
        let host = format!("127.0.0.1:{}", started.port);
        let bearer = format!("Bearer {}", started.token.as_str());
        let serve = |input: &str| {
            started
                .hub
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .serve(&Request {
                    method: "POST",
                    path: "/hooks/claude-code",
                    query: "",
                    headers: &[("Host", &host), ("Authorization", &bearer)],
                    body: input.as_bytes(),
                })
        };
        // One job holds the writer and another fills the queue of the keeper, which then refuses
        // the first hook of the pass.
        let first = serve(&session_start("held"));
        beginning
            .recv_timeout(WAIT)
            .expect("the job of the first holds the writer");
        let second = serve(&of_worker_named("SubagentStart", "held", "h1"));
        let from = spool::testing::reads();
        let passed = drain.pass();
        let pass_read = spool::testing::reads() - from;
        assert!(
            passed
                .as_ref()
                .is_err_and(|error| error.to_string().contains("503")),
            "the keeper refused the first hook of the pass: {passed:?}"
        );
        assert_eq!(
            pass_read,
            u64::from(n + 1),
            "the pass read each file of the spool once"
        );
        drop(release);
        for given in [first, second] {
            if let Served::Waits(waiting) = given {
                drop(waiting.kept_now());
            }
        }
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let (before, reads) = counting(&drain, false);
        let ask = |n: u32, input: String| {
            let status = answering(
                &runtime,
                &started,
                &before,
                hook_of(&started, &stamp_at(n), input),
            )
            .recv_timeout(WAIT)
            .expect("the end is answered");
            let read = reads.recv_timeout(WAIT).expect("the handing ran");
            (status, read)
        };
        assert_eq!(
            ask(n + 2, session_end("other")),
            (StatusCode::OK, 0),
            "the end of a session with nothing spooled reads no file of the spool"
        );
        assert_eq!(
            ask(n + 3, turn_end("one")),
            (StatusCode::OK, 1),
            "the end of the session with one hook spooled reads that one alone"
        );
        assert!(
            comes(|| spool::waiting(home.folder())
                .is_ok_and(|hooks| hooks.len() == usize::try_from(n).expect("a count"))),
            "the hook handed is taken, and the others stay"
        );
        spooled_at(
            &home,
            &stamp_at(n + 4),
            &of_worker_named("SubagentStart", "spooled", "late"),
        );
        assert_eq!(
            ask(n + 5, session_end("other")),
            (StatusCode::OK, 1),
            "a file that no pass read yet is read by the first end that meets it"
        );
        assert_eq!(
            ask(n + 6, session_end("another")),
            (StatusCode::OK, 0),
            "and by no other"
        );
        // An end whose budget ran out reads no file, and is answered `503`.
        let back = Duration::from_secs(2);
        spooled_at(
            &home,
            &stamp_back(1, back),
            &of_worker_named("SubagentStart", "unknown", "u1"),
        );
        let (late, late_reads) = counting(&drain, true);
        let status = answering(
            &runtime,
            &started,
            &late,
            hook_of(&started, &stamp_back(2, back), session_end("unknown")),
        )
        .recv_timeout(WAIT)
        .expect("the late end is answered");
        let read = late_reads.recv_timeout(WAIT).expect("the handing ran");
        assert_eq!(
            (status, read),
            (StatusCode::SERVICE_UNAVAILABLE, 0),
            "an end whose budget ran out reads no file"
        );
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
    }

    /// The handing ahead of an end through `drain`, as [`before_of`] gives it, whose thread
    /// refuses the next `reads` reads of the spool as the system refuses the read of a file that
    /// another program holds. The budget of the end ends once one read more than `most` was asked
    /// for, and at no time.
    fn refusing(drain: &Arc<Drain>, reads: u32, most: u64) -> Before {
        let drain = Arc::clone(drain);
        Some(Arc::new(move |end: &End, within: &mut Deadline| {
            spool::testing::refuse_reads(reads, io::ErrorKind::WouldBlock);
            let from = spool::testing::reads();
            *within = Deadline::once(move || spool::testing::reads().saturating_sub(from) > most);
            let ahead = drain.ahead(end, within);
            spool::testing::refuse_reads(0, io::ErrorKind::WouldBlock);
            ahead
        }))
    }

    /// A read of a hook of the spool ahead of an end that the system refuses now, as while a
    /// program that scans files holds it, is tried again within the budget of the end (the narrow
    /// check of #365): a hook that reads again is handed ahead of the end, which is answered once
    /// it is kept, and one that does not read within the budget cuts the handing, so that the end
    /// is answered `503` and the hook stays in place for a pass.
    #[test]
    fn a_hook_ahead_of_an_end_whose_read_is_refused_now_is_read_again_within_the_budget() {
        let home = TestHome::new("read-again").expect("a home of the test");
        let started = started_reading(&home, Arc::new(ClaudeCode::observing()));
        let drain = drain_of(&home, &started);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        spooled_at(
            &home,
            &stamp_at(1),
            &of_worker_named("SubagentStart", "s", "w1"),
        );
        let end = hook_of(&started, &stamp_at(2), turn_end("s"));
        let status = answering(&runtime, &started, &refusing(&drain, 2, u64::MAX), end)
            .recv_timeout(WAIT)
            .expect("the end is answered");
        assert_eq!(status, StatusCode::OK);
        assert!(
            comes(|| spool::waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty())),
            "the hook read at the third read was handed ahead of the end, taken, and its file went"
        );
        assert_eq!(workers_started(&started), 1, "the hook handed is kept");
        // A hook that does not read within the budget of the end, which three reads use up.
        let back = Duration::from_millis(1300);
        spooled_at(
            &home,
            &stamp_back(3, back),
            &of_worker_named("SubagentStart", "s", "w2"),
        );
        let end = hook_of(&started, &stamp_back(4, back), session_end("s"));
        let status = answering(&runtime, &started, &refusing(&drain, u32::MAX, 2), end)
            .recv_timeout(WAIT)
            .expect("the end is answered");
        assert_eq!(
            status,
            StatusCode::SERVICE_UNAVAILABLE,
            "a hook ahead of the end that does not read within its budget cuts the handing"
        );
        assert_eq!(
            spool::waiting(home.folder()).map(|hooks| hooks.len()).ok(),
            Some(1),
            "the hook stays for a pass"
        );
        assert!(
            !home
                .folder()
                .join(SPOOL)
                .join("claude-code")
                .join(UNREAD)
                .exists(),
            "nothing is moved aside"
        );
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
    }

    /// An end waits for a hook of its session from before it that another hands now (the narrow
    /// check of #365). Where the job of that hook fails, the end is answered `503`, as the end that
    /// handed it is, so that its shim spools it and a pass takes it after that hook. Where the hook
    /// is not settled within the budget of the end, the end is answered `503` too, and where it is,
    /// the end is answered.
    #[test]
    fn an_end_waits_for_a_hook_of_its_session_that_another_hands_and_is_answered_503_where_it_stays()
     {
        let home = TestHome::new("waits-for-another").expect("a home of the test");
        let (held, release, beginning) = HeldFor::matching(
            r#""agent_id":"w-"#,
            Arc::new(Failing(ClaudeCode::observing())),
        );
        let started = started_reading(&home, Arc::new(held));
        let drain = drain_of(&home, &started);
        let (handed, handings) = mpsc::channel::<()>();
        let handed = Mutex::new(handed);
        // The budget of the end of the session `t` that comes first. No time ends that of any other.
        let budget = Hand::default();
        let late_stamp = stamp_back(5, Duration::from_millis(1300));
        let before: Before = Some({
            let (drain, budget) = (Arc::clone(&drain), budget.clone());
            Arc::new(move |end: &End, within: &mut Deadline| {
                *within = match end.stamp == late_stamp {
                    true => budget.deadline(),
                    false => Hand::default().deadline(),
                };
                let ahead = drain.ahead(end, within);
                let _ = handed
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .send(());
                ahead
            })
        });
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        spooled_at(
            &home,
            &stamp_at(1),
            &of_worker_named("SubagentStart", "s", "w-fails"),
        );
        let first = answering(
            &runtime,
            &started,
            &before,
            hook_of(&started, &stamp_at(2), turn_end("s")),
        );
        handings.recv_timeout(WAIT).expect("the first end handed");
        beginning
            .recv_timeout(WAIT)
            .expect("the hook handed ahead of the first end holds the writer");
        let second = answering(
            &runtime,
            &started,
            &before,
            hook_of(&started, &stamp_at(3), session_end("s")),
        );
        handings
            .recv_timeout(WAIT)
            .expect("the second end found the hook in flight");
        drop(release);
        for (end, answers) in [("first", first), ("second", second)] {
            let status = answers.recv_timeout(WAIT).expect("each end is answered");
            assert_eq!(
                status,
                StatusCode::SERVICE_UNAVAILABLE,
                "the {end} end comes after a hook whose job was lost"
            );
        }
        assert!(
            comes(|| in_flight(&drain) == 0),
            "the hook ahead is settled"
        );
        assert_eq!(
            spool::waiting(home.folder()).map(|hooks| hooks.len()).ok(),
            Some(1),
            "the hook whose job was lost stays for a pass"
        );
        // A hook of the session that another hands, whose outcome the test holds: an end whose
        // budget ran out is answered `503`, and one after the hook settled is answered.
        let back = Duration::from_millis(1300);
        spooled_at(
            &home,
            &stamp_back(4, back),
            &of_worker_named("SubagentStart", "t", "x1"),
        );
        let file = spool::waiting(home.folder())
            .expect("the spool lists")
            .into_iter()
            .find(|hook| hook.stamp == stamp_back(4, back))
            .expect("the hook is spooled")
            .file;
        let mut flying = Flying::of(&drain.flight);
        flying.add(
            &mut drain.flight.lock().unwrap_or_else(PoisonError::into_inner),
            &file,
        );
        let late = answering(
            &runtime,
            &started,
            &before,
            hook_of(&started, &late_stamp, session_end("t")),
        );
        handings.recv_timeout(WAIT).expect("the late end handed");
        budget.pass();
        assert_eq!(
            late.recv_timeout(WAIT).expect("the late end is answered"),
            StatusCode::SERVICE_UNAVAILABLE,
            "the hook ahead was not settled within the budget of the end"
        );
        flying.tell([true]);
        let after = answering(
            &runtime,
            &started,
            &before,
            hook_of(&started, &stamp_at(6), turn_end("t")),
        );
        handings.recv_timeout(WAIT).expect("the end handed");
        assert_eq!(
            after.recv_timeout(WAIT).expect("the end is answered"),
            StatusCode::OK,
            "the hook ahead is settled"
        );
        drop(flying);
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
    }

    /// A file of the spool leaves the files in flight only once it left the spool (the narrow
    /// check of #365), so that no handing reads it and hands it again in between: each file that a
    /// pass takes, and each that an end hands, is still in flight at the moment it is removed.
    #[test]
    fn a_file_of_the_spool_leaves_the_flight_only_once_it_left_the_spool() {
        let home = TestHome::new("leaves-flight").expect("a home of the test");
        let started = started_reading(&home, Arc::new(ClaudeCode::observing()));
        let drain = drain_of(&home, &started);
        let (told, telling) = mpsc::channel::<(PathBuf, bool)>();
        let watch = {
            let flight = Arc::clone(&drain.flight);
            spool::testing::watch_leaving(home.folder(), move |file| {
                let flying = flight
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .contains_key(file);
                let _ = told.send((file.to_path_buf(), flying));
            })
        };
        for i in 1..=2 {
            let worker = format!("w{i}");
            spooled_at(
                &home,
                &stamp_at(i),
                &of_worker_named("SubagentStart", "s", &worker),
            );
        }
        let passed = drain.pass();
        assert!(
            passed.as_ref().is_ok_and(|passed| passed.taken == 2),
            "{passed:?}"
        );
        spooled_at(
            &home,
            &stamp_at(3),
            &of_worker_named("SubagentStart", "s", "w3"),
        );
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let end = hook_of(&started, &stamp_at(4), turn_end("s"));
        let status = answering(
            &runtime,
            &started,
            &before_of(&drain, &Hand::default()),
            end,
        )
        .recv_timeout(WAIT)
        .expect("the end is answered");
        assert_eq!(status, StatusCode::OK);
        assert!(
            comes(|| in_flight(&drain) == 0
                && spool::waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty())),
            "the hook handed ahead of the end is settled"
        );
        drop(watch);
        let left: Vec<(PathBuf, bool)> = telling.try_iter().collect();
        assert_eq!(left.len(), 3, "three files left the spool: {left:?}");
        assert!(
            left.iter().all(|(_, flying)| *flying),
            "each file was in flight when it left the spool: {left:?}"
        );
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
    }

    /// A stop that begins while a handing ahead of an end waits for room in the queue of the keeper
    /// ends that wait before the runtime of the serving shuts down (the narrow check of #365), so
    /// that no wait polls a timer of a runtime that stopped: the handing ends, cut, with no panic,
    /// and the rest of the spool waits for the next start. A wait of the test beside it, told as
    /// the waits of the handings are, finds the runtime still running a task: the stop told the
    /// waits before it shut the runtime down, which a race of the threads of the runtime with the
    /// stop would hide from the handing alone.
    #[test]
    fn a_stop_ends_the_waits_of_a_handing_before_the_runtime_shuts_down() {
        let home = TestHome::new("stop-waits").expect("a home of the test");
        let (held, release, beginning) = HeldFor::of("s");
        let started = started_reading_queued(
            &home,
            Arc::new(held),
            NonZeroUsize::new(1).expect("a queue"),
        );
        for i in 1..=3 {
            let worker = format!("w{i}");
            spooled_at(
                &home,
                &stamp_at(i),
                &of_worker_named("SubagentStart", "s", &worker),
            );
        }
        let drain = drain_of(&home, &started);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        // A hook of its own holds the writer first: the writer takes every job that waits into its
        // group before it runs the first, so a group of two hooks of the spool would leave the third
        // the room that it is to wait for.
        let _own = answering(
            &runtime,
            &started,
            &None,
            hook_of(
                &started,
                &stamp_at(5),
                of_worker_named("SubagentStart", "s", "w0"),
            ),
        );
        beginning
            .recv_timeout(WAIT)
            .expect("the hook of its own holds the writer");
        let handing = {
            let (drain, runtime) = (Arc::clone(&drain), runtime.handle().clone());
            thread::spawn(move || {
                let _entered = runtime.enter();
                let end = End {
                    stamp: stamp_at(4),
                    whose: Whose::Session(Some("s".to_owned())),
                    budget: WAIT,
                };
                let mut within = Deadline::after(WAIT);
                drain.ahead(&end, &mut within).map(|ahead| ahead.cut)
            })
        };
        assert!(
            comes(|| in_flight(&drain) == 1),
            "the first hook of the spool is queued, and the second waits for room: {} in flight",
            in_flight(&drain)
        );
        // The wait of the test holds the stop, as a wait of a handing does, until it has seen
        // whether a task spawned once it was told still runs.
        let (waits, waiting) = mpsc::channel();
        let open = {
            let (stopping, runtime) = (Arc::clone(&drain.stopping), runtime.handle().clone());
            thread::spawn(move || {
                let _waits = stopping
                    .waits
                    .read()
                    .unwrap_or_else(PoisonError::into_inner);
                let _ = waits.send(());
                runtime.block_on(async {
                    let told = stopping.told.notified();
                    tokio::pin!(told);
                    told.as_mut().enable();
                    if !stopping.stops() {
                        told.await;
                    }
                });
                let (ran, runs) = mpsc::channel();
                drop(runtime.spawn(async move {
                    let _ = ran.send(());
                }));
                runs.recv_timeout(WAIT).is_ok()
            })
        };
        waiting
            .recv_timeout(WAIT)
            .expect("the wait of the test began");
        shut_down(runtime, &drain.stopping);
        let ended = handing.join();
        let open = open.join();
        drop(release);
        closed(started.running).expect("the store of the test closes");
        assert!(
            matches!(open, Ok(true)),
            "the runtime still ran a task once the stop told the waits: {open:?}"
        );
        assert!(
            matches!(ended, Ok(Some(true))),
            "the handing ended, cut, with no panic: {ended:?}"
        );
        assert_eq!(
            spool::waiting(home.folder()).map(|hooks| hooks.len()).ok(),
            Some(3),
            "the spool waits for the next start"
        );
    }

    /// A file of the spool that the system does not let the drain read in each of [`MISSES`] passes
    /// in a row is said once, stays in place, and is taken once it reads.
    #[test]
    fn a_file_of_the_spool_that_does_not_read_for_several_passes_is_said_once() {
        let home = TestHome::new("missed").expect("a home of the test");
        let input = session_start("missed");
        spooled_at(&home, &stamp_at(1), &input);
        let (saying, said) = mpsc::channel::<String>();
        let (taking, takes) = mpsc::channel::<()>();
        // No tick waits: a send ends once the thread of the drain waits for it, after its pass.
        let (tick, ticks) = mpsc::sync_channel::<()>(0);
        let stopping = Arc::new(AtomicBool::new(false));
        let draining = {
            let (folder, stopping) = (home.folder().to_path_buf(), Arc::clone(&stopping));
            thread::spawn(move || {
                spool::testing::refuse_reads(MISSES + 1, io::ErrorKind::WouldBlock);
                passes(
                    &folder,
                    &ticks,
                    &stopping,
                    &Mutex::default(),
                    || Ok(Back::default()),
                    || {
                        spool::drain(&folder, |_, _| {
                            let _ = taking.send(());
                            Ok(())
                        })
                    },
                    |line| {
                        let _ = saying.send(line);
                    },
                );
            })
        };
        for pass in 1..=MISSES + 2 {
            tick.send(())
                .unwrap_or_else(|why| panic!("the drain ended at pass {pass}: {why}"));
        }
        stopping.store(true, Ordering::SeqCst);
        drop(tick);
        draining.join().expect("the drain ends at the stop");
        let said: Vec<String> = said.try_iter().collect();
        let missed: Vec<&String> = said
            .iter()
            .filter(|line| line.contains("did not let the drain read"))
            .collect();
        assert_eq!(missed.len(), 1, "the file is said once: {said:?}");
        assert!(
            missed[0].contains(&format!("{MISSES} passes")),
            "{missed:?}"
        );
        assert_eq!(
            takes.try_iter().count(),
            1,
            "the pass after the refused reads took the hook"
        );
        assert!(
            spool::waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty()),
            "the file went once it read"
        );
        assert!(
            !home
                .folder()
                .join(SPOOL)
                .join("claude-code")
                .join(UNREAD)
                .exists(),
            "nothing is moved aside"
        );
    }

    /// Lays the hook `input` aside in the spool of `home`, in a frame that names no process, as a build does that
    /// does not know this form.
    fn set_aside_by_an_earlier_build(home: &TestHome, input: &str) {
        let harness = home.folder().join(SPOOL).join("claude-code");
        let unread = harness.join(UNREAD);
        for folder in [&home.folder().join(SPOOL), &harness, &unread] {
            crate::daemon::home::make_own_folder(folder).expect("a folder of the spool");
        }
        let note = spool::Note {
            process: Some(spool::Named::None),
            ..spool::Note::default()
        };
        let frame = spool::noted(&stamp_at(1), &note, input.as_bytes()).expect("a frame");
        let name = format!("{}.{}", stamp_at(1).text(), spool::ENDING);
        crate::daemon::home::write_own(&unread.join(name), &frame).expect("a frame set aside");
    }

    /// The drain puts nothing back in a home that is not the daemon's any more: what lies aside there is another
    /// daemon's.
    #[test]
    fn nothing_goes_back_in_a_home_that_is_another() {
        let home = TestHome::new("put-back-another").expect("a home of the test");
        let started = started(&home);
        set_aside_by_an_earlier_build(&home, &session_start("aside"));
        let mut drain = drain_of(&home, &started);
        for (stands, hooks) in [(false, 0), (true, 1)] {
            let of_the_test = Arc::get_mut(&mut drain).expect("the test alone holds it");
            of_the_test.stands = Arc::new(move || stands);
            let back = drain.put_back().expect("the folder lists");
            assert_eq!(back, Back { hooks, left: 0 }, "it stands: {stands}");
            assert_eq!(
                u64::try_from(waits_in(&home)),
                Ok(hooks),
                "it stands: {stands}"
            );
        }
        drop(drain);
        closed(started.running).expect("the store of the test closes");
    }

    /// A daemon that starts takes the hooks that one of an earlier build set aside, since it did not know their
    /// form, and says how many they were. A start that finds none says nothing.
    #[test]
    fn a_start_takes_the_hooks_that_an_earlier_build_set_aside() {
        let home = TestHome::new("put-back").expect("a home of the test");
        let input = session_start("aside");
        set_aside_by_an_earlier_build(&home, &input);
        for (start, expected) in [(1, vec![input]), (2, Vec::new())] {
            let (mut taken, mut said) = (Vec::new(), Vec::new());
            let (_, ticks) = mpsc::channel::<()>();
            passes(
                home.folder(),
                &ticks,
                &AtomicBool::new(false),
                &Mutex::default(),
                || spool::aside::put_back(home.folder(), &spool::BOUND),
                || {
                    spool::drain(home.folder(), |_, body| {
                        taken.push(String::from_utf8_lossy(body).into_owned());
                        Ok(())
                    })
                },
                |line| said.push(line),
            );
            let told = said.iter().any(|line| line.contains("put 1 hooks back"));
            assert_eq!(told, !expected.is_empty(), "start {start}: {said:?}");
            assert_eq!(taken, expected, "start {start}");
        }
    }

    /// The hooks that could not go back are asked for again before the next passes, a few times, and what is left
    /// then is said once. Where all went, or none lay there, nobody asks again.
    #[test]
    fn hooks_that_cannot_go_back_are_asked_for_again_a_few_times() {
        let back = |hooks, left| Ok(Back { hooks, left });
        let refused = || Err(io::Error::from(io::ErrorKind::PermissionDenied));
        let last = format!("left 2 hooks in {UNREAD}/");
        for (answers, said) in [
            (vec![back(0, 0)], vec![]),
            (vec![back(2, 0)], vec!["put 2 hooks back"]),
            (vec![back(1, 1), back(1, 0)], vec!["put 1 hooks back"; 2]),
            (vec![refused(), back(0, 0)], vec![]),
            (vec![back(0, 2), back(0, 2), back(0, 2)], vec![&*last]),
            (
                vec![refused(), refused(), refused()],
                vec!["could not look"],
            ),
        ] {
            let (mut backs, mut answers) = (Backs(MISSES), answers.into_iter());
            let (mut asked, mut lines) = (0, Vec::new());
            let expected = answers.len();
            for _ in 0..MISSES + 2 {
                lines.extend(backs.ask(Path::new("home"), || {
                    asked += 1;
                    answers.next().expect("it is asked no more")
                }));
            }
            assert_eq!(asked, expected, "{said:?}");
            assert_eq!(lines.len(), said.len(), "{lines:?}");
            for (line, said) in lines.iter().zip(&said) {
                assert!(line.contains(said), "{line}");
            }
        }
    }

    /// A folder of the spool that the system does not let the daemon enter is said once over the passes, by
    /// its name, while the first of them takes the hooks of the other folders.
    #[test]
    fn a_folder_of_the_spool_that_nobody_may_enter_is_said_once() {
        let home = TestHome::new("closed").expect("a home of the test");
        for (n, harness) in [(1, "claude-code"), (2, "other-harness")] {
            spool::keep(home.folder(), harness, &stamp_at(n), b"{}", &spool::BOUND)
                .expect("a hook is kept");
        }
        let folder = home.folder().join(SPOOL).join("claude-code");
        let closed = spool::testing::closed(&folder);
        let (tick, ticks) = mpsc::channel::<()>();
        for _ in 0..=MISSES {
            tick.send(()).expect("the ticks of the passes");
        }
        drop(tick);
        let (mut said, mut took) = (Vec::new(), Vec::new());
        passes(
            home.folder(),
            &ticks,
            &AtomicBool::new(false),
            &Mutex::default(),
            || Ok(Back::default()),
            || {
                let drained = spool::drain(home.folder(), |_, _| Ok(()));
                took.push(drained.as_ref().map(|drained| drained.taken).ok());
                drained
            },
            |line| said.push(line),
        );
        drop(closed);
        let passes = usize::try_from(MISSES).expect("a few") + 2;
        assert_eq!(took[0], Some(1), "the other folder goes on");
        assert_eq!(took[1..], vec![Some(0); passes - 1]);
        let named = format!("into the folder {} of the spool", folder.display());
        let once = said.iter().filter(|line| line.contains(&named)).count();
        assert_eq!(once, 1, "{said:?}");
        assert!(
            !said.iter().any(|line| line.contains("in part")),
            "{said:?}"
        );
    }

    /// A pass that a take ends, as on a keeper that is busy at every pass, counts the files that it
    /// left before its end all the same (the third narrow check of #365, N3): a file ahead of the
    /// busy keeper that the system does not let the passes read is said once after [`MISSES`] such
    /// passes, and marked from then on, so that no end waits for it.
    #[test]
    fn a_pass_that_a_busy_keeper_ends_counts_the_files_that_it_left() {
        let home = TestHome::new("missed-busy").expect("a home of the test");
        spooled_at(&home, &stamp_at(1), &session_start("unread"));
        spooled_at(&home, &stamp_at(2), &session_start("busy"));
        let files: Vec<PathBuf> = spool::waiting(home.folder())
            .expect("the spool lists")
            .into_iter()
            .map(|hook| hook.file)
            .collect();
        let (saying, said) = mpsc::channel::<String>();
        // The passes run on this thread: each after a tick that waits already, and none after the
        // last, since the ticks end with it.
        let (tick, ticks) = mpsc::channel::<()>();
        for _ in 1..MISSES {
            tick.send(()).expect("the ticks wait");
        }
        drop(tick);
        let misses = Mutex::default();
        let mut takes = 0;
        passes(
            home.folder(),
            &ticks,
            &AtomicBool::new(false),
            &misses,
            || Ok(Back::default()),
            || {
                // The read of the first file is refused now, and the keeper is busy for the second.
                spool::testing::refuse_reads(1, io::ErrorKind::WouldBlock);
                spool::drain(home.folder(), |_, _| {
                    takes += 1;
                    Err(io::Error::other("the hub answered 503"))
                })
            },
            |line| {
                let _ = saying.send(line);
            },
        );
        let said: Vec<String> = said.try_iter().collect();
        let missed: Vec<&String> = said
            .iter()
            .filter(|line| line.contains("did not let the drain read"))
            .collect();
        let misses = misses.into_inner().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(takes, MISSES, "each pass ended at the busy keeper");
        assert_eq!(missed.len(), 1, "the file is said once: {said:?}");
        assert!(
            missed[0].contains(&files[0].display().to_string()),
            "the file ahead of the busy keeper is said: {missed:?}"
        );
        assert_eq!(
            misses.get(&files[0]).copied(),
            Some(MISSES),
            "each pass counted the file that it left before its end: {misses:?}"
        );
        assert!(
            !misses.contains_key(&files[1]),
            "the file that read is not counted: {misses:?}"
        );
    }

    /// The count of the misses of one pass (the third narrow check of #365, N2 and N3): a pass that
    /// went through the spool forgets each file that it did not leave, one that a take ended
    /// forgets what it got alone, and each counts the files that it left.
    #[test]
    fn a_pass_counts_what_it_left_and_only_a_whole_pass_forgets() {
        let [a, b, c] = ["a.hook", "b.hook", "c.hook"].map(PathBuf::from);
        let left = |files: &[&PathBuf]| -> Vec<(PathBuf, io::ErrorKind)> {
            files
                .iter()
                .map(|file| ((*file).clone(), io::ErrorKind::WouldBlock))
                .collect()
        };
        let mut misses = HashMap::from([(a.clone(), 1), (b.clone(), 2)]);
        let lines = missed(
            &mut misses,
            &left(&[&a, &c]),
            Some(&Got::default()),
            unread_line,
        );
        assert_eq!(
            misses,
            HashMap::from([(a.clone(), 2), (b.clone(), MISSES - 1), (c.clone(), 1)]),
            "a pass that a take ended counts what it left, and forgets none"
        );
        assert!(lines.is_empty(), "no file reached {MISSES}: {lines:?}");
        let got = Got::of([b.clone(), c.clone()]);
        let mut opened = misses.clone();
        let none = missed(&mut opened, &left(&[&c]), Some(&got), unread_line);
        assert_eq!(
            opened,
            HashMap::from([(a.clone(), 2), (c.clone(), 2)]),
            "a pass that a take ended forgets what it got, but for what it left all the same"
        );
        assert!(none.is_empty(), "{none:?}");
        let lines = missed(&mut misses, &left(&[&b, &c]), None, unread_line);
        assert_eq!(
            misses,
            HashMap::from([(b.clone(), MISSES), (c.clone(), 2)]),
            "a pass that went through the spool forgets the files that it did not leave"
        );
        assert_eq!(
            lines.len(),
            1,
            "the file that reached {MISSES} is said: {lines:?}"
        );
    }

    /// The passes in a row in which the passes of `drain` missed `file`, as the system did not let
    /// them read it.
    fn misses_of(drain: &Drain, file: &Path) -> u32 {
        drain
            .missed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(file)
            .copied()
            .unwrap_or_default()
    }

    /// The handing ahead of an end through `drain`, as [`before_of`] gives it, whose thread the
    /// system lets read no file of the spool, as where another program holds the files for good,
    /// and which says how many reads of the spool each handing made.
    fn refusing_every_read(drain: &Arc<Drain>) -> (Before, mpsc::Receiver<u64>) {
        let (read, reads) = mpsc::channel();
        let read = Mutex::new(read);
        let drain = Arc::clone(drain);
        let before: Before = Some(Arc::new(move |end: &End, within: &mut Deadline| {
            spool::testing::refuse_reads(u32::MAX, io::ErrorKind::WouldBlock);
            let from = spool::testing::reads();
            // One read uses up the budget of the end, and no time does.
            *within = Deadline::once(move || spool::testing::reads() > from);
            let ahead = drain.ahead(end, within);
            let _ = read
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .send(spool::testing::reads() - from);
            spool::testing::refuse_reads(0, io::ErrorKind::WouldBlock);
            ahead
        }));
        (before, reads)
    }

    /// A file of the spool that the system never lets the daemon read holds the ends of other
    /// sessions only until the passes of the drain marked it (the second narrow check of #365, its
    /// test turned around). Before the mark, an end of another session tries the read of the file
    /// again for the whole of its budget and is answered `503`, after each pass that missed it.
    /// Once the passes missed it in each of [`MISSES`] passes in a row, an end of another session
    /// passes over it, as over a file of another session: it reads no file of the spool and is
    /// answered `200`, as a handing that reads nothing is, at `SessionEnd` and at `Stop` alike,
    /// each with the whole of its budget. The file stays for a pass. The bound is a count of reads.
    #[test]
    fn a_file_that_never_reads_holds_the_ends_only_until_the_passes_marked_it() {
        let home = TestHome::new("never-reads").expect("a home of the test");
        let started = started_reading(&home, Arc::new(ClaudeCode::observing()));
        // A hook of the session `a`, from before every end of the test.
        spooled_at(
            &home,
            &stamp_back(1, Duration::from_secs(60)),
            &of_worker_named("SubagentStart", "a", "w1"),
        );
        let file = spool::waiting(home.folder())
            .expect("the spool lists")
            .into_iter()
            .next()
            .expect("the hook is spooled")
            .file;
        let drain = drain_of(&home, &started);
        let (before, reads) = refusing_every_read(&drain);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let ask = |stamp: &Stamp, input: String| {
            let status = answering(&runtime, &started, &before, hook_of(&started, stamp, input))
                .recv_timeout(WAIT)
                .expect("the end is answered");
            let read = reads.recv_timeout(WAIT).expect("the handing ran");
            (status, read)
        };
        // The passes of the drain run on a thread of their own, whose every read of the spool the
        // system refuses. No tick waits: a send ends once the thread of the drain waits for it,
        // after its pass, and the next pass waits for the next send.
        let (tick, ticks) = mpsc::sync_channel::<()>(0);
        let draining = {
            let drain = Arc::clone(&drain);
            thread::spawn(move || {
                spool::testing::refuse_reads(u32::MAX, io::ErrorKind::WouldBlock);
                drain.run(&ticks);
            })
        };
        let back = Duration::from_millis(1000);
        for pass in 1..MISSES {
            assert!(
                comes(|| misses_of(&drain, &file) == pass),
                "pass {pass} of the drain missed the file: {} passes in a row",
                misses_of(&drain, &file)
            );
            let (status, read) = ask(
                &stamp_back(10 + pass, back),
                session_end(&format!("before-{pass}")),
            );
            assert!(
                status == StatusCode::SERVICE_UNAVAILABLE && read == 1,
                "before the mark, after pass {pass}, an end of another session tries the read of the file for its budget and is answered 503: {status} after {read} reads"
            );
            tick.send(()).expect("the drain waits for its tick");
        }
        assert!(
            comes(|| misses_of(&drain, &file) == MISSES),
            "pass {MISSES} of the drain missed the file: {} passes in a row",
            misses_of(&drain, &file)
        );
        for (n, input) in [(20, session_end("b")), (21, turn_end("c"))] {
            assert_eq!(
                ask(&stamp_at(n), input),
                (StatusCode::OK, 0),
                "once the passes marked the file, an end of another session reads no file of the spool and is answered"
            );
        }
        assert_eq!(
            spool::waiting(home.folder()).map(|hooks| hooks.len()).ok(),
            Some(1),
            "the file stays for a pass"
        );
        drain.stopping.stop();
        drop(tick);
        let ended = draining.join();
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
        assert!(ended.is_ok(), "the drain ends at the stop");
    }

    /// A segment that the system never lets the daemon read, as one that a harness run by another user wrote,
    /// holds up a command that comes after the spool only until the passes marked it. Before that the command
    /// waits for its whole budget and is answered `503`. After it the hooks beside the segment are handed ahead
    /// of the command, and those of the segment too once it reads again, marked or not.
    #[test]
    fn a_segment_that_never_reads_holds_a_command_only_until_the_passes_marked_it() {
        let home = TestHome::new("segment-never-reads").expect("a home of the test");
        let started = started_reading(&home, Arc::new(ClaudeCode::observing()));
        with_the_order(&started);
        spooled_at(&home, &stamp_at(1), &session_start("unread"));
        // A pass that takes nothing leaves the hook in a segment.
        let nothing = spool::drain(home.folder(), |_, _| Err(io::Error::other("not yet")));
        assert!(nothing.is_err(), "{nothing:?}");
        // The files that hold hooks.
        let files = || -> Vec<PathBuf> {
            fs::read_dir(home.folder().join(SPOOL).join("claude-code"))
                .expect("the folder of the spool")
                .filter_map(|file| Some(file.ok()?.path()))
                .filter(|file| {
                    let ending = file.extension();
                    ending.is_some_and(|ending| ending == spool::SEGMENT || ending == "log")
                })
                .collect()
        };
        let [segment] = files().try_into().expect("one segment");
        let shut = spool::testing::shut(&segment);
        let drain = drain_of(&home, &started);
        let runtime = runtime_of_the_test();
        let ask = |path: &str, budget: &Hand| {
            let request = axum::extract::Request::builder()
                .method("POST")
                .uri(path)
                .header("Host", format!("127.0.0.1:{}", started.port))
                .header(
                    "Authorization",
                    format!("Bearer {}", started.token.as_str()),
                )
                .header("Content-Type", "application/json")
                .body(Body::from("{}"))
                .expect("a request of the test");
            let before = before_of(&drain, budget);
            ruled_answer(&runtime, &started, &before, ruling(), request)
        };
        // No tick waits: a send ends once the thread of the drain waits for it, after its pass.
        let (tick, ticks) = mpsc::sync_channel::<()>(0);
        let draining = {
            let drain = Arc::clone(&drain);
            thread::spawn(move || drain.run(&ticks))
        };
        let paths = that_come_after_the_spool();
        for pass in 1..MISSES {
            assert!(
                comes(|| misses_of(&drain, &segment) == pass),
                "pass {pass} missed the segment: {} passes in a row",
                misses_of(&drain, &segment)
            );
            for path in &paths {
                let budget = Hand::default();
                let answers = ask(path, &budget);
                assert!(answers.try_recv().is_err(), "{path}: it waits");
                budget.pass();
                let (status, body) = answers.recv_timeout(WAIT).expect("it is answered");
                assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{path}: {body}");
            }
            tick.send(()).expect("the drain waits for its tick");
        }
        assert!(
            comes(|| misses_of(&drain, &segment) == MISSES),
            "pass {MISSES} missed the segment"
        );
        spooled_at(&home, &stamp_at(2), &session_start("beside"));
        for path in &paths {
            // The budget never passes, so the command waits for nothing.
            let (status, body) = ask(path, &Hand::default())
                .recv_timeout(WAIT)
                .expect("it is answered");
            // No process holds the connection of the test, which is asked about after the spool.
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{path}: {body}");
            assert!(
                comes(|| files() == [segment.clone()]),
                "{path}: the hook beside it was handed: {:?}",
                files()
            );
        }
        drop(shut);
        let (status, body) = ask(&paths[0], &Hand::default())
            .recv_timeout(WAIT)
            .expect("it is answered");
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert!(
            comes(|| files().is_empty()),
            "the hook of the segment was handed once it read: {:?}",
            files()
        );
        drain.stopping.stop();
        drop(tick);
        let ended = draining.join();
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
        assert!(ended.is_ok(), "the drain ends at the stop");
    }

    /// A file of the spool of a session that the passes missed, and that the reading of the
    /// sessions after a pass then read, is handed ahead of an end of that session (the third narrow
    /// check of #365, N1), also where later passes mark it again (the review of #420, F1). The file
    /// is missed in each of [`MISSES`] passes in a row, and read by the reading after the last of
    /// them, which forgets the mark (`Drain::learned`). The passes after that, which the system
    /// does not let read it, mark it again, as the reading of the sessions reads it no more: an end
    /// passes over a marked file only where no read gave its session. The worker that its hook
    /// starts comes before the end in the log at the answer.
    #[test]
    fn a_missed_file_that_reads_again_is_handed_ahead_of_an_end_of_its_session() {
        let home = TestHome::new("missed-reads").expect("a home of the test");
        let started = started_reading(&home, Arc::new(ClaudeCode::observing()));
        spooled_at(
            &home,
            &stamp_back(1, Duration::from_secs(60)),
            &of_worker_named("SubagentStart", "s", "w1"),
        );
        let hook = spool::waiting(home.folder())
            .expect("the spool lists")
            .into_iter()
            .next()
            .expect("the hook is spooled");
        let drain = drain_of(&home, &started);
        // The passes run on this thread: each after a tick that waits already, and none after the
        // last. Each pass reads the file once, and the reading of the sessions after it once: every
        // read is refused but the last, that of the reading after the last pass.
        let (tick, ticks) = mpsc::channel::<()>();
        for _ in 1..MISSES {
            tick.send(()).expect("the ticks wait");
        }
        drop(tick);
        spool::testing::refuse_reads(2 * MISSES - 1, io::ErrorKind::WouldBlock);
        passes(
            home.folder(),
            &ticks,
            &AtomicBool::new(false),
            &drain.missed,
            || Ok(Back::default()),
            || drain.pass(),
            |_| {},
        );
        let (marked, session) = (drain.marked(&hook.file), drain.session_of(&hook));
        // The last of those passes counts the file after the read forgot the mark, as its take did
        // not read it, so `MISSES - 1` more passes that the system does not let read the file mark
        // it again: the reading of the sessions does not read it, as it knows its session.
        let (tick, ticks) = mpsc::channel::<()>();
        for _ in 2..MISSES {
            tick.send(()).expect("the ticks wait");
        }
        drop(tick);
        spool::testing::refuse_reads(MISSES - 1, io::ErrorKind::WouldBlock);
        passes(
            home.folder(),
            &ticks,
            &AtomicBool::new(false),
            &drain.missed,
            || Ok(Back::default()),
            || drain.pass(),
            |_| {},
        );
        spool::testing::refuse_reads(0, io::ErrorKind::WouldBlock);
        let again = drain.marked(&hook.file);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let status = answering(
            &runtime,
            &started,
            &before_of(&drain, &Hand::default()),
            hook_of(&started, &stamp_at(2), session_end("s")),
        )
        .recv_timeout(WAIT);
        let at_answer = logged(&started);
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
        assert_eq!(status.ok(), Some(StatusCode::OK), "the end is answered");
        let place = |kind: &str| at_answer.iter().position(|logged| logged == kind);
        assert!(
            place("agent.started worker")
                .is_some_and(|worker| place("session.ended").is_some_and(|end| worker < end)),
            "the worker of the spooled hook comes before the end in the log at its answer: {at_answer:?}"
        );
        assert_eq!(
            session,
            Some(Some("s".to_owned())),
            "the reading after the last pass learned the session of the file"
        );
        assert!(!marked, "the read forgot the passes that missed the file");
        assert!(
            again,
            "the passes that the system did not let read the file after its read marked it again"
        );
    }

    /// The handing ahead of an end through the drain that runs one pass of the drain between its
    /// read of the first file that it hands and its hand of that file: the seam of the spool
    /// between the two ([`spool::Handing`]), where another may take the file whole.
    struct PassBetween<'a> {
        hands: HandsAhead<'a>,
        passed: Option<Result<Drained, Cut>>,
    }

    impl spool::Handing<Served> for PassBetween<'_> {
        fn look(&mut self, hook: &Spooled, refused: Option<&io::Error>) -> io::Result<bool> {
            self.hands.look(hook, refused)
        }

        fn segment(&mut self, segment: &Path, held: Held) -> io::Result<bool> {
            self.hands.segment(segment, held)
        }

        fn hand(&mut self, hook: &Spooled, body: &[u8]) -> io::Result<Option<Served>> {
            if self.passed.is_none() {
                self.passed = Some(self.hands.drain.pass());
            }
            self.hands.hand(hook, body)
        }
    }

    /// A hook of the spool that a handing ahead of an end read, and that a pass then put in
    /// flight, kept, settled and let go of before the handing handed it, is not handed again (the
    /// second narrow check of #365, L1): its file left the spool, so it counts as handed by
    /// another, and settled. The window between the read of the handing and its hand is held
    /// through the seam of the spool there, and the hook is one job, queued once.
    #[test]
    fn a_hook_that_a_pass_took_after_a_handing_read_it_is_not_handed_again() {
        let home = TestHome::new("read-then-taken").expect("a home of the test");
        let (held, release, beginning) =
            HeldFor::matching(r#""agent_id":"w"#, Arc::new(ClaudeCode::observing()));
        // No job is held: each job of a worker that begins is counted.
        drop(release);
        let started = started_reading(&home, Arc::new(held));
        spooled_at(
            &home,
            &stamp_at(1),
            &of_worker_named("SubagentStart", "s", "w1"),
        );
        let drain = drain_of(&home, &started);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let (given, waits, passed) = {
            let _entered = runtime.enter();
            let end = End {
                stamp: stamp_at(2),
                whose: Whose::Session(Some("s".to_owned())),
                budget: WAIT,
            };
            let mut within = Deadline::after(WAIT);
            let mut handing = PassBetween {
                hands: HandsAhead {
                    drain: &drain,
                    end: &end,
                    within: &mut within,
                    runtime: Some(runtime.handle().clone()),
                    flying: Flying::of(&drain.flight),
                    waits: Vec::new(),
                },
                passed: None,
            };
            let handed = spool::hand_until(home.folder(), &end.stamp, &mut handing);
            let PassBetween { hands, passed } = handing;
            let given = handed.map(|(_, given)| given.len());
            (given, hands.waits, passed)
        };
        let settled: Vec<Option<bool>> = waits.iter().map(|outcome| *outcome.borrow()).collect();
        let jobs = beginning.try_iter().count();
        let workers = workers_started(&started);
        let flying = in_flight(&drain);
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
        assert!(
            passed
                .as_ref()
                .is_some_and(|passed| passed.as_ref().is_ok_and(|passed| passed.taken == 1)),
            "the pass took the hook whole between the read of the handing and its hand: {passed:?}"
        );
        assert_eq!(
            given.ok(),
            Some(0),
            "the handing hands no hook whose file left the spool"
        );
        assert_eq!(
            settled,
            vec![Some(true)],
            "the hook counts as handed by another, and settled"
        );
        assert_eq!(flying, 0, "no file is left in flight");
        assert_eq!((jobs, workers), (1, 1), "the hook is one job, kept once");
    }

    /// A hand of the drain takes the lock of the hub before that of the files in flight (the
    /// second narrow check of #365, L2), and does not take it again while it holds the flight after
    /// it served its hook (the third narrow check of #365), so that a `Flying` dropped under the
    /// lock of the hub, which takes the lock of the flight, never waits on a hand that waits for
    /// the hub. The test holds the lock of the flight while a pass hands a hook: the hand holds the
    /// lock of the hub as it waits for that of the flight. Once the hand served the hook and let
    /// the hub go (`let_go`), the test holds the lock of the hub through the seam of the drain
    /// there, and the hand lets the flight go all the same. The pass takes the hook once the test
    /// lets both go.
    #[test]
    fn a_hand_of_the_drain_takes_the_lock_of_the_hub_before_that_of_the_flight() {
        let home = TestHome::new("lock-order").expect("a home of the test");
        let started = started_reading(&home, Arc::new(ClaudeCode::observing()));
        spooled_at(
            &home,
            &stamp_at(1),
            &of_worker_named("SubagentStart", "s", "w1"),
        );
        let drain = drain_of(&home, &started);
        let flight = Arc::clone(&drain.flight);
        let held = flight.lock().unwrap_or_else(PoisonError::into_inner);
        let (served, serves) = mpsc::channel::<()>();
        let (go, goes) = mpsc::channel::<()>();
        let passing = {
            let drain = Arc::clone(&drain);
            thread::spawn(move || {
                seam::on_served(move || {
                    let _ = served.send(());
                    let _ = goes.recv_timeout(WAIT);
                });
                drain.pass().map(|passed| passed.taken)
            })
        };
        let hub_first = comes(|| started.hub.try_lock().is_err());
        drop(held);
        let serve = serves.recv_timeout(WAIT);
        let flight_free = {
            let _hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = go.send(());
            comes(|| flight.try_lock().is_ok())
        };
        let passed = passing.join();
        closed(started.running).expect("the store of the test closes");
        assert!(
            hub_first,
            "the hand held the lock of the hub while it waited for that of the flight"
        );
        assert!(serve.is_ok(), "the hand served the hook: {serve:?}");
        assert!(
            flight_free,
            "the hand let the flight go while the test held the hub after the serve: it waited for the hub under the flight"
        );
        assert!(
            matches!(passed, Ok(Ok(1))),
            "the pass took the hook once the flight and the hub were free: {passed:?}"
        );
    }

    /// A handing that is cut after it handed hooks ahead of its end, as where the budget of the
    /// end runs out while the queue of the keeper is full (the second narrow check of #365, L3):
    /// the end is answered `503`, and each hook that the handing handed is still answered and kept
    /// once, its file settled and out of flight, so that a pass takes the rest alone and none of
    /// them again.
    #[test]
    fn a_handing_cut_after_it_handed_hooks_still_answers_and_settles_them() {
        let home = TestHome::new("cut-after-hands").expect("a home of the test");
        let (held, release, beginning) =
            HeldFor::matching(r#""agent_id":"w"#, Arc::new(ClaudeCode::observing()));
        let started = started_reading_queued(
            &home,
            Arc::new(held),
            NonZeroUsize::new(2).expect("a queue"),
        );
        let (back, budget) = (Duration::from_secs(3), Hand::default());
        for i in 1..=3 {
            let worker = format!("w{i}");
            spooled_at(
                &home,
                &stamp_back(i, back),
                &of_worker_named("SubagentStart", "s", &worker),
            );
        }
        let drain = drain_of(&home, &started);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        // A hook of its own holds the writer first: the writer takes every job that waits into its
        // group before it runs the first, so without it no count of the hooks handed would be sure.
        let first = answering(
            &runtime,
            &started,
            &None,
            hook_of(
                &started,
                &stamp_at(5),
                of_worker_named("SubagentStart", "t", "w0"),
            ),
        );
        beginning
            .recv_timeout(WAIT)
            .expect("the hook of its own holds the writer");
        let end = hook_of(&started, &stamp_back(4, back), turn_end("s"));
        let answers = answering(&runtime, &started, &before_of(&drain, &budget), end);
        assert!(
            comes(|| in_flight(&drain) == 2),
            "two hooks are queued, and the third waits for room"
        );
        budget.pass();
        assert_eq!(
            answers.recv_timeout(WAIT).expect("the end is answered"),
            StatusCode::SERVICE_UNAVAILABLE,
            "the budget of the end ran out while the third hook waited for room, which cut the handing"
        );
        drop(release);
        assert_eq!(
            first
                .recv_timeout(WAIT)
                .expect("the hook of its own is answered"),
            StatusCode::OK
        );
        let settled = comes(|| {
            in_flight(&drain) == 0
                && spool::waiting(home.folder()).is_ok_and(|hooks| hooks.len() == 1)
        });
        assert!(
            settled,
            "the two hooks handed are kept, and their files settled and out of flight: {} in flight, {:?} in the spool",
            in_flight(&drain),
            spool::waiting(home.folder()).map(|hooks| hooks.len())
        );
        let passed = drain.pass();
        assert!(
            passed.as_ref().is_ok_and(|passed| passed.taken == 1),
            "a pass takes the third hook alone, and none of the two again: {passed:?}"
        );
        let workers = workers_started(&started);
        let jobs = 1 + beginning.try_iter().count();
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
        assert_eq!(workers, 4, "each hook is kept");
        assert_eq!(jobs, 4, "each hook is one job, taken once");
    }

    /// A connection to the daemon of a test, its reads held to [`WAIT`], a socket timeout.
    fn connected(port: u16) -> TcpStream {
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .unwrap_or_else(|why| panic!("no connection to the daemon of the test: {why}"));
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream
    }

    /// What the daemon wrote to a connection up to its close, read within [`WAIT`], a socket
    /// timeout. A reset ends it as a close does. An error is a connection that the daemon did not
    /// close within the wait.
    fn rest_of(mut stream: &TcpStream) -> io::Result<Vec<u8>> {
        let mut rest = Vec::new();
        match stream.read_to_end(&mut rest) {
            Ok(_) => Ok(rest),
            Err(why)
                if matches!(
                    why.kind(),
                    io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted
                ) =>
            {
                Ok(rest)
            }
            Err(why) => Err(why),
        }
    }

    #[test]
    fn a_head_that_never_ends_holds_the_stop_no_longer_than_the_grace() {
        let home = TestHome::new("grace").expect("a home of the test");
        let started = started(&home);
        let port = started.port;
        let (stop, served) = serving_within(
            started,
            Bounds {
                head: NEVER,
                grace: SHORT,
                ..Bounds::DAEMON
            },
        );
        let held = holding(port);
        taken(&home);
        let _ = stop.send(());
        let ended = served.recv_timeout(WAIT);
        assert!(
            matches!(ended, Ok(Ok(()))),
            "the serving still runs {WAIT:?} after the stop, held by a connection with no token whose head never ends, where the stop ends once its grace of {SHORT:?} has passed (the module doc, The stop): {ended:?}"
        );
        assert!(
            !home.folder().join(API_FILE).exists(),
            "api.json is removed at the stop"
        );
        let rest = rest_of(&held);
        assert!(
            matches!(&rest, Ok(rest) if rest.is_empty()),
            "the connection that held the stop is closed unanswered at the end of the grace: {rest:?}"
        );
    }

    #[test]
    fn a_call_that_holds_the_hub_holds_the_stop_no_longer_than_the_grace() {
        let home = TestHome::new("held").expect("a home of the test");
        let started = started(&home);
        let hub = Arc::clone(&started.hub);
        let (stop, served) = serving_within(
            started,
            Bounds {
                grace: SHORT,
                ..Bounds::DAEMON
            },
        );
        taken(&home);
        // The test holds the lock of the hub through the stop, as a call on the hub that runs
        // long holds it, a read of the API over the log of a busy week among them.
        let held = hub.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = stop.send(());
        let ended = served.recv_timeout(WAIT);
        drop(held);
        assert!(
            matches!(ended, Ok(Ok(()))),
            "the serving still runs {WAIT:?} after the stop, held by a call that holds the lock of the hub, where the stop ends once its grace of {SHORT:?} has passed (the module doc, The stop): {ended:?}"
        );
        assert!(
            !home.folder().join(API_FILE).exists(),
            "api.json is removed at the stop"
        );
    }

    /// A pass of the drain that waits for the lock of the hub, which a call under way holds, holds
    /// the stop no longer than its grace: the stop waits for the drain within the grace alone, and
    /// the hook that the pass did not hand stays in the spool for the next start.
    #[test]
    fn a_pass_that_waits_for_the_hub_holds_the_stop_no_longer_than_the_grace() {
        let home = TestHome::new("pass-held").expect("a home of the test");
        let started = started(&home);
        let hub = Arc::clone(&started.hub);
        let (stop, served) = serving_within(
            started,
            Bounds {
                grace: SHORT,
                spool: TICK,
                ..Bounds::DAEMON
            },
        );
        taken(&home);
        // The test holds the lock of the hub, as a call on the hub that runs long holds it, and a
        // hook comes to the spool, which the next pass hands under that lock.
        let held = hub.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = spool::keep(
            home.folder(),
            "claude-code",
            &stamp_of(1),
            session_start("held").as_bytes(),
            &spool::BOUND,
        );
        assert!(matches!(kept, Ok(spool::Kept::File(_))), "{kept:?}");
        assert!(
            comes(|| seam::handed(home.folder())),
            "no pass of the drain handed the hook of the spool within {WAIT:?}"
        );
        let _ = stop.send(());
        let ended = served.recv_timeout(WAIT);
        drop(held);
        assert!(
            matches!(ended, Ok(Ok(()))),
            "the serving still runs {WAIT:?} after the stop, held by a pass of the drain that waits for the lock of the hub, where the stop waits for the drain within its grace of {SHORT:?} alone (the module doc, The stop): {ended:?}"
        );
        // The pass that waited has the lock now, after the stop, and hands nothing.
        assert!(
            comes(|| seam::refused(home.folder())),
            "the pass that had the lock of the hub only after the stop handed its hook within {WAIT:?}, where it hands nothing once the daemon stops (the module doc, The stop)"
        );
        let left = spool::waiting(home.folder()).map(|hooks| hooks.len());
        assert_eq!(
            left.ok(),
            Some(1),
            "the hook that the pass did not hand stays in the spool for the next start"
        );
    }

    /// A stop asked through the API while a call holds the lock of the hub is answered, and ends
    /// the daemon within its grace: the door of the stop judges and answers it without that lock,
    /// so `hive daemon stop` stops a daemon whose hub a long read holds.
    #[test]
    fn a_stop_asked_while_a_call_holds_the_hub_is_answered_and_ends_the_daemon() {
        let home = TestHome::new("stop-held").expect("a home of the test");
        let started = started(&home);
        let hub = Arc::clone(&started.hub);
        let (never, served) = serving_within(
            started,
            Bounds {
                grace: SHORT,
                ..Bounds::DAEMON
            },
        );
        taken(&home);
        let client = Client::find(home.folder()).expect("the client finds the daemon");
        // The test holds the lock of the hub through the stop, as a call on the hub that runs
        // long holds it, a read of the API over the log of a busy week among them.
        let held = hub.lock().unwrap_or_else(PoisonError::into_inner);
        let asked = client.ask("POST", crate::daemon::paths::STOP, b"", WAIT);
        let ended = served.recv_timeout(WAIT);
        drop(held);
        drop(never);
        assert!(
            matches!(&asked, Ok(answered) if answered.status == 202),
            "the stop is answered `202` while a call holds the lock of the hub: {:?}",
            asked.map(|answered| answered.status)
        );
        assert!(
            matches!(ended, Ok(Ok(()))),
            "the serving still runs {WAIT:?} after a stop asked through the API while a call holds the lock of the hub, where the stop ends once its grace of {SHORT:?} has passed (the module doc, The stop): {ended:?}"
        );
        assert!(
            !home.folder().join(API_FILE).exists(),
            "api.json is removed at the stop"
        );
    }

    #[test]
    fn a_head_without_a_token_is_refused_before_its_body_comes() {
        let home = TestHome::new("door").expect("a home of the test");
        let started = started(&home);
        let port = started.port;
        // Deadlines and a grace that the test does not reach: only the door ends a request here.
        let (stop, served) = serving_within(
            started,
            Bounds {
                head: NEVER,
                body: NEVER,
                grace: NEVER,
                ..Bounds::DAEMON
            },
        );
        let head = |framing: &str| {
            format!(
                "POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n{framing}\r\n"
            )
        };
        let cases = [
            (
                "a length of the bound of a hook, sent one byte short",
                head(&format!("Content-Length: {HOOK_MOST}\r\n")),
                vec![b' '; HOOK_MOST - 1],
            ),
            (
                "a chunk size that is none",
                head("Transfer-Encoding: chunked\r\n"),
                b"zz\r\n".to_vec(),
            ),
        ];
        for (case, head, body) in cases {
            let mut stream = connected(port);
            stream
                .write_all(head.as_bytes())
                .unwrap_or_else(|why| panic!("{case}: the head is not written: {why}"));
            let answer = rest_of(&stream).unwrap_or_else(|why| {
                panic!(
                    "{case}: no answer within {WAIT:?} to a head without a token whose body is still to come: the daemon judges the door on the head, and reads no body of a request that the door refuses (the module doc, The serving): {why}"
                )
            });
            let answered = read_answer(&answer).unwrap_or_else(|| {
                panic!(
                    "{case}: the answer does not read: {}",
                    String::from_utf8_lossy(&answer)
                )
            });
            assert_eq!(
                answered.status,
                401,
                "{case}: the door refuses a request without a token: {}",
                String::from_utf8_lossy(&answered.body)
            );
            // The body comes after the answer, into a connection that the daemon closes in
            // stages: it drops what it reads of it, and the write may meet the close.
            let _ = stream.write_all(&body);
        }
        stop_serving(stop, &served);
    }

    /// A standard error that nobody reads, as a pipe that the program that started the daemon
    /// holds and never reads: its first write waits until the test lets it go, and no write after.
    struct Unread(mpsc::Receiver<()>);

    impl io::Write for Unread {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            // Ends once the test drops the sender, and at once from then on.
            let _ = self.0.recv();
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// A daemon whose standard error nobody reads once answered 602 hooks at a point that the
    /// adapter did not read and then no request at all, a refusal of the door included, since the
    /// hub waited on its standard error under its lock. Whatever the daemon says goes to the writer
    /// of diagnostics, whose thread alone waits on a full pipe (the module doc, The serving): here
    /// a point that no reading of the adapter reads, said once, and starts that name no folder,
    /// each said, twice as many as the queue holds.
    ///
    /// Each hook goes over a connection of its own whose connect waits as long as the system lets
    /// it, and not within the bound of the connect of a command (`CONNECT_MOST` of the client): on
    /// Linux under the load of every test of the crate at once, a connect on the loopback address
    /// once took longer than that bound, in two runs of fourteen, while the daemon answered every
    /// request that reached it. What the test holds is the answer, within [`WAIT`].
    #[test]
    fn a_daemon_whose_standard_error_nobody_reads_answers_every_hook_and_refuses_at_the_door() {
        let home = TestHome::new("unread").expect("a home of the test");
        let (diagnostics, queue) = Diagnostics::new();
        let (let_go, held) = mpsc::channel::<()>();
        queue
            .write_to(Unread(held))
            .expect("the thread of the writer starts");
        let started = started_saying(&home, diagnostics);
        let port = started.port;
        let (stop, served) = serving(started);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let hook = |case: &str, input: &str| {
            let answer = raw_answer(
                port,
                &format!(
                    "POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{input}",
                    file.token.as_str(),
                    input.len()
                ),
            );
            let answered = read_answer(&answer).unwrap_or_else(|| {
                panic!(
                    "{case}: no answer within {WAIT:?} while nobody reads the standard error of the daemon: no request waits on it (the module doc, The serving): {}",
                    String::from_utf8_lossy(&answer)
                )
            });
            assert_eq!(
                answered.status,
                200,
                "{case}: {}",
                String::from_utf8_lossy(&answered.body)
            );
        };
        let unread =
            r#"{"session_id":"s-1","cwd":"/work/shop","hook_event_name":"MessageDisplay"}"#;
        for n in 1..=1000 {
            hook(&format!("the hook {n} at the point MessageDisplay"), unread);
        }
        for n in 1..=2 * QUEUE + 100 {
            hook(
                &format!("the start {n} that names no folder"),
                &format!(
                    r#"{{"session_id":"s-{n}","hook_event_name":"SessionStart","source":"startup"}}"#
                ),
            );
        }
        let (status, _) = raw(
            port,
            &format!(
                "GET /v1/runs HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
            ),
        );
        assert_eq!(status, 401, "the door refuses a request without a token");
        // The stop does not wait for the thread of the writer, which still waits on its write.
        stop_serving(stop, &served);
        drop(let_go);
    }

    /// The hub of a start over a store in memory that holds the golden log `permission`, whose
    /// readers fail the first `fails` reads of the log (`hub::testing::ReadsFail`): the fold at its
    /// making reads the log first.
    fn hub_failing(fails: usize) -> Arc<Mutex<Hub<ReadsFail>>> {
        let log = hive_testkit::mock_api::golden::GoldenLog::read(
            &hive_testkit::golden::logs().join("permission"),
        )
        .unwrap_or_else(|why| panic!("{why}"));
        let (hub, _) = hub_over(|id| {
            let mut store = MemoryStore::new(id);
            store
                .append(log.texts)
                .expect("the store in memory takes the log");
            ReadsFail {
                store,
                fails: Arc::new(std::sync::atomic::AtomicUsize::new(fails)),
                appends_fail: Arc::default(),
                rows: hive_store::log::fold::MemoryFolds::default(),
            }
        });
        hub
    }

    /// A start serves only once a fold of the log into the projections passed (the review of B15,
    /// D41): over a store whose first read fails, the fold at the making of the hub fails, the
    /// start pauses once and asks again, and the projections follow the log; over a store whose
    /// every read fails, the start ends after [`FOLDS`] folds, with an error that names the home
    /// and the error of the store, so that it never writes `api.json` over projections that stand
    /// empty.
    #[test]
    fn a_start_serves_only_once_a_fold_of_the_log_passed() {
        let home = Path::new("home-of-the-test");
        let hub = hub_failing(1);
        let mut hub = hub.lock().unwrap_or_else(PoisonError::into_inner);
        let failed = hub.unfolded().is_some();
        let mut pauses = 0;
        let followed_once = followed(&mut hub, home, || pauses += 1);
        assert!(failed, "the fold at the making of the hub failed");
        assert!(followed_once.is_ok(), "{followed_once:?}");
        assert_eq!(
            pauses, 1,
            "the start paused once before the fold that passed"
        );
        assert!(
            hub.unfolded().is_none() && hub.reached().is_some(),
            "the projections follow the log"
        );
        let hub = hub_failing(usize::MAX);
        let mut hub = hub.lock().unwrap_or_else(PoisonError::into_inner);
        let mut pauses = 0;
        let ended = followed(&mut hub, home, || pauses += 1);
        assert_eq!(pauses, FOLDS - 1, "a pause between two of the folds");
        assert_eq!(
            ended.map_err(|error| error.to_string()),
            Err(format!(
                "the projections of the home {} did not follow its log in {FOLDS} folds: the store failed: the test fails the read",
                home.display()
            )),
            "the start ends with the error of the last fold"
        );
        assert!(hub.reached().is_none(), "the projections stand reset");
    }

    /// A home on a drive of Windows that WSL mounts, which keeps no modes: every file there reads
    /// as one that others may change, so the clients refused the daemon's own `api.json`, while the
    /// daemon served, and every hook was lost without a word. The test lets others write the file
    /// between its write and its read back, as such a file system shows it, and the reader of the
    /// clients judges it (the module doc, The start).
    #[test]
    fn a_start_whose_api_json_its_clients_refuse_ends_with_why_and_leaves_no_file() {
        let home = TestHome::new("refused").expect("a home of the test");
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        kept::keep_a_port_of_the_system(home.folder(), at).expect("a port is kept");
        let mut written = None;
        let started = start_read_by(
            &Config {
                home: home.folder().to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::new(SimulatedClock::new(at)),
            Arc::new(SeededEntropy::new(7)),
            Diagnostics::new().0,
            |folder: &Path| {
                let file = folder.join(API_FILE);
                written = Some(std::fs::read(&file)?);
                let_others_write(&file);
                read_api_file(folder)
            },
        );
        let Err(error) = started else {
            panic!(
                "the daemon started behind an api.json that its clients refuse, where no client finds it (the module doc, The start)"
            );
        };
        let text = error.to_string();
        let folder = home.folder().display().to_string();
        assert!(
            text.starts_with(&format!(
                "the api.json that it wrote into {folder} is not this user's own: others may change it. "
            )),
            "the error names the home and why: {text}"
        );
        assert!(
            !home.folder().join(API_FILE).exists(),
            "the daemon leaves no api.json behind: {text}"
        );
        let written: ApiFile =
            serde_json::from_slice(&written.expect("the reader was called")).expect("a file");
        assert!(
            TcpStream::connect_timeout(
                &SocketAddr::from((Ipv4Addr::LOCALHOST, written.port)),
                WAIT
            )
            .is_err(),
            "nothing listens at the port of the file"
        );
    }

    /// A clock of the time `at` that keeps what the home says of its start at each reading: the step
    /// of its word, and whether it holds an `api.json`.
    struct Looks {
        at: Timestamp,
        home: PathBuf,
        seen: Mutex<Vec<(Option<Step>, bool)>>,
    }

    impl Clock for Looks {
        fn now(&self) -> Timestamp {
            let step = crate::daemon::starting::word(&self.home).map(|word| word.step);
            self.seen
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((step, self.home.join(API_FILE).exists()));
            self.at
        }
    }

    /// What became of a start on a home whose lock is held, and let go of after as many pauses as
    /// `frees` says: the lock, or whether a daemon served the home. A daemon of the home says that it
    /// starts, or answers, from the look on that each says. With it the looks, and how often the
    /// daemon was asked.
    fn looked(
        frees: Option<u32>,
        starts: Option<u32>,
        answers: Option<u32>,
    ) -> (Result<(), bool>, u32, u32) {
        let home = TestHome::new("lock-looks").expect("a home of the test");
        let mut lock = Some(HomeLock::take(home.folder()).expect("the lock of the home"));
        let (looks, asked) = (std::cell::Cell::new(1), std::cell::Cell::new(0));
        let from = |look: Option<u32>| look.is_some_and(|look| looks.get() >= look);
        let took = lock_of(
            home.folder(),
            &mut || from(starts).then_some(41),
            &mut || {
                asked.set(asked.get() + 1);
                from(answers)
            },
            &mut || {
                if frees == Some(looks.get()) {
                    lock = None;
                }
                looks.set(looks.get() + 1);
            },
        );
        let became = took.map(drop).map_err(|error| {
            HomeHeld::of(&error)
                .unwrap_or_else(|| panic!("the home is held: {error}"))
                .served()
        });
        (became, looks.get(), asked.get())
    }

    /// A start that finds the lock of its home held by no daemon looks again, and takes it once it is
    /// free: a copy that a killed daemon left, or another's look at it, goes by itself.
    #[test]
    fn a_start_looks_again_at_a_lock_that_no_daemon_holds() {
        assert_eq!(looked(Some(1), None, None), (Ok(()), 2, 1));
        assert_eq!(
            looked(Some(LOCK_LOOKS), None, None).0,
            Ok(()),
            "at the last"
        );
    }

    /// A lock that stays held ends the start after its looks, with the word that nobody answered. The
    /// question that may take seconds is asked twice, and not at each look.
    #[test]
    fn a_start_on_a_home_that_stays_held_ends_and_says_that_nobody_answered() {
        assert_eq!(looked(None, None, None), (Err(false), LOCK_LOOKS + 1, 2));
        // The looks take the time that the module doc says, which a test moves by hand.
        assert_eq!(LOCK_PAUSE * LOCK_LOOKS, Duration::from_secs(2));
    }

    /// A daemon that answers, or says that it starts, serves the home: the start ends at the first
    /// look, or at the one at which the daemon says so, as one that began at the same moment does.
    #[test]
    fn a_start_beside_a_daemon_of_the_home_ends_at_once() {
        assert_eq!(looked(None, None, Some(1)), (Err(true), 1, 1), "it answers");
        assert_eq!(looked(None, Some(1), None), (Err(true), 1, 0), "it starts");
        assert_eq!(looked(None, Some(3), None), (Err(true), 3, 1), "it began");
        let late = looked(None, None, Some(2));
        assert_eq!(
            late,
            (Err(true), LOCK_LOOKS + 1, 2),
            "it answers in the end"
        );
    }

    /// The error of a start on a held home names a process only where it is known to be the daemon of
    /// the home: the one that starts by its word, and the one of `daemon.json` where it answers, or
    /// where it is there since before that file. None is said to hang.
    #[test]
    fn a_start_on_a_held_home_names_only_a_process_that_it_knows() {
        let home = TestHome::new("held-by").expect("a home of the test");
        let text = |holder| held(home.folder(), holder).to_string();
        assert!(text(Holder::Unknown).contains("Which process it is is not known"));
        assert!(text(Holder::Answers).contains("runs already. One daemon"));
        // This process stands for the daemon of the file, which was made before it wrote the file.
        let id = std::process::id();
        let made = created(id).expect("the system says when it made this process");
        let of = |process, millis: i64| {
            let at = made.unix_millis() + millis;
            let started_at = Timestamp::from_unix_millis(at).expect("a time");
            let kept = Kept {
                port: 29_250,
                process,
                started_at,
            };
            write_kept(home.folder(), &kept).expect("the file is written");
        };
        let named = format!("the process {id}");
        of(id, 10);
        let busy = text(Holder::Unknown);
        assert!(
            busy.contains(&named) && busy.contains("it is busy, it stops or it hangs"),
            "{busy}"
        );
        assert!(text(Holder::Answers).contains(&format!("{named} listens on 127.0.0.1:29250")));
        let starts = text(Holder::Starts(41));
        assert!(
            starts.contains("the process 41") && !starts.contains(&named),
            "{starts}"
        );
        // A process that is younger than the file has the id of a daemon that is gone.
        of(id, -10);
        let unknown = text(Holder::Unknown);
        assert!(
            !unknown.contains(&named) && !unknown.contains("hangs"),
            "{unknown}"
        );
    }

    /// An entry that left the file while no daemon ran is found by the start, and the first scan has the log say so. A
    /// daemon that is stopped before its first tick of the ends then forgot nothing.
    #[test]
    fn a_start_that_finds_a_yes_ended_writes_the_end_at_once() {
        use hive_core::id::RANDOM_BYTES;
        use hive_registry::kinds::sanitizer::AllowedText;

        use crate::sanitizer::consent::{self, Spent, Yes};

        let home = TestHome::new("ends-a-yes").expect("a home of the test");
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        stop(started(&home)).expect("the daemon before stops");
        let ids = ids::read_ids(home.folder())
            .expect("the ids of the home read")
            .expect("the first start keeps the ids of the home");
        let entry = AllowedText {
            pattern: "shop".parse().expect("a name"),
            print: "0".repeat(64).parse().expect("a print"),
            at,
            note: "a test".to_owned(),
            line: 5,
        };
        let yes = Yes::now(&entry, &Spent::default());
        let by = Actor::Person {
            person: PersonId::new(at, [8; RANDOM_BYTES]),
        };
        let given = consent::given((&entry, yes), (by, at), ids.node).expect("an event");
        let mut store = SqliteStore::open(
            home.folder(),
            draw(&SimulatedClock::new(at), &SeededEntropy::new(8)).expect("an id"),
            &Roots::of_this_process(),
            crate::cli::db::pause(),
        )
        .expect("the store of the home opens")
        .store;
        let given = serde_json::to_string(&given).expect("it is JSON");
        store.append(vec![given]).expect("the store takes the yes");
        store.close().expect("the store closes");
        let (stop, served) = serving(started_by(&home, Diagnostics::new().0, 9));
        let client = Client::find(home.folder()).expect("the client finds the daemon");
        let ends = || {
            let target = "/v1/events?kind=secret.allowance_ended";
            let answered = client.ask("GET", target, b"", WAIT).expect("an answer");
            let page: serde_json::Value = serde_json::from_slice(&answered.body).expect("a page");
            page["items"].as_array().map_or(0, Vec::len) == 1
        };
        // It waits for less time than the first tick of the ends takes to come.
        assert!(comes(ends), "the log has no end of the yes");
        stop_serving(stop, &served);
    }

    /// The whole way of a text that `sanitizer.toml` allows, over the socket of a daemon: a tick asks the person, their
    /// answer is taken, and the next tick records it. The jobs of this daemon run apart, so a call on the hub that said
    /// that it needs no projections may not take them (`hub/turn.rs`): the hubs of the other tests of this run their
    /// jobs themselves, and nothing holds them to it.
    #[test]
    fn the_person_says_yes_to_an_allowed_text_over_the_socket() {
        use crate::cli::client::Commanded;
        use crate::sanitizer::allowed::AllowKey;

        let home = TestHome::new("says-yes").expect("a home of the test");
        // Steer is on from the next start.
        let before = started(&home);
        let turn = crate::daemon::paths::STEER_ON;
        assert_eq!(asked(&before, "POST", turn, b"").0, 200);
        stop(before).expect("the daemon before stops");
        AllowKey::made(home.folder(), &SeededEntropy::new(8)).expect("a key");
        let entry = format!(
            "[[allow]]\npattern = \"github-token\"\nprint = \"{}\"\nat = \"2029-12-31T00:00:00.000Z\"\nnote = \"a test\"\n",
            "0".repeat(64)
        );
        fs::write(home.folder().join("sanitizer.toml"), entry).expect("a file");
        let started = started_by(&home, Diagnostics::new().0, 9);
        let hub = Arc::clone(&started.hub);
        let (stop, served) = serving(started);
        let client = Client::find(home.folder()).expect("the client finds the daemon");
        let read = |target: &str| {
            let answered = client.ask("GET", target, b"", WAIT).expect("an answer");
            assert_eq!(answered.status, 200, "{target}");
            let page: serde_json::Value = serde_json::from_slice(&answered.body).expect("a page");
            page["items"].as_array().cloned().expect("the items")
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let tick = || runtime.block_on(tick_of_the_ends(&hub));
        tick();
        let waits = read("/v1/inbox");
        assert_eq!(waits.len(), 1, "{waits:?}");
        let answer = format!(
            "/v1/inbox/{}/answer",
            waits[0]["item"].as_str().expect("an id")
        );
        let yes = format!("{{\"choice\":{}}}", crate::sanitizer::consent::YES);
        let took = client.command(&answer, yes.as_bytes(), WAIT);
        let took = took.expect("an answer to the answer");
        assert!(matches!(took, Commanded::Accepted(_)), "{took:?}");
        tick();
        let recorded = read("/v1/events?kind=secret.allowed");
        assert_eq!(recorded.len(), 1, "{recorded:?}");
        assert!(read("/v1/inbox").is_empty());
        drop(hub);
        stop_serving(stop, &served);
    }

    /// A start says that it starts, and how far it is, from the lock of its home until it writes
    /// its `api.json`, beside no `api.json` of a daemon that was killed: a home holds one of the two
    /// at most, so a command that waits knows a slow start from a daemon that does not answer.
    #[test]
    fn a_start_says_how_far_it_is_until_it_writes_its_api_json() {
        let home = TestHome::new("says-start").expect("a home of the test");
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let log = hive_testkit::mock_api::golden::GoldenLog::read(
            &hive_testkit::golden::logs().join("permission"),
        )
        .unwrap_or_else(|why| panic!("{why}"));
        // The home of a daemon before that took the log and was killed.
        stop(started(&home)).expect("the daemon before stops");
        let mut store = SqliteStore::open(
            home.folder(),
            draw(&SimulatedClock::new(at), &SeededEntropy::new(8)).expect("an id"),
            &Roots::of_this_process(),
            crate::cli::db::pause(),
        )
        .expect("the store of the home opens")
        .store;
        store.append(log.texts).expect("the store takes the log");
        let of = store.counts().expect("the counts").held;
        store.close().expect("the store closes");
        write_api_file(
            home.folder(),
            &ApiFile {
                api: MAJOR,
                port: 1,
                token: Token::from_bytes([7; 32]),
                proof: ProofKey::from_bytes([9; 32]),
            },
        )
        .expect("the api.json that the killed daemon left");
        let clock = Arc::new(Looks {
            at,
            home: home.folder().to_owned(),
            seen: Mutex::default(),
        });
        let mut at_api_json = None;
        // A start that takes long opens its front, which writes the `api.json` beside the word
        // (`front.rs`). No time opens it here, however busy the machine is.
        let started = start_from(
            &Config {
                home: home.folder().to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::clone(&clock) as Arc<dyn Clock>,
            Arc::new(SeededEntropy::new(7)),
            Diagnostics::new().0,
            |folder: &Path| {
                at_api_json = Some(crate::daemon::starting::word(folder));
                read_api_file(folder)
            },
            None,
            NEVER,
        )
        .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"));
        let seen = clock
            .seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        assert!(of > 0, "the log holds events");
        for step in [Step::Opens, Step::Reads { read: 0, of }, Step::Readies] {
            assert!(
                seen.contains(&(Some(step), false)),
                "the start says {step:?}, beside no api.json: {seen:?}"
            );
        }
        assert!(
            !seen.contains(&(Some(Step::Migrates), false)),
            "the store has the schema of this build: {seen:?}"
        );
        assert_eq!(
            at_api_json,
            Some(None),
            "the word is gone once the api.json is there"
        );
        stop(started).expect("the daemon stops");
    }

    /// A start on a store of an older schema says that it moves it, and says so before it opens it: the
    /// opening draws an id by the clock first. The header of the test's store alone is older, so what the
    /// opening then makes of the file is not looked at.
    #[test]
    fn a_start_says_that_it_moves_a_store_of_an_older_schema_before_it_opens_it() {
        let home = TestHome::new("says-moves").expect("a home of the test");
        stop(started(&home)).expect("the daemon before stops");
        let file = home.folder().join(hive_store::sqlite::FILE);
        let mut bytes = std::fs::read(&file).expect("the store reads");
        let older = hive_store::sqlite::schema::known() - 1;
        bytes[60..64].copy_from_slice(&older.to_be_bytes());
        std::fs::write(&file, bytes).expect("the header of an older schema");
        let clock = Arc::new(Looks {
            at: Timestamp::from_unix_millis(1_893_456_000_000).expect("a time"),
            home: home.folder().to_owned(),
            seen: Mutex::default(),
        });
        let start = start_from(
            &Config {
                home: home.folder().to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::clone(&clock) as Arc<dyn Clock>,
            Arc::new(SeededEntropy::new(7)),
            Diagnostics::new().0,
            |folder: &Path| read_api_file(folder),
            None,
            NEVER,
        );
        if let Ok(started) = start {
            stop(started).expect("the daemon stops");
        }
        let seen = clock
            .seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        assert!(
            seen.contains(&(Some(Step::Migrates), false)),
            "the start says that it moves the store: {seen:?}"
        );
    }

    /// The person turned steer on and off again, and a disk lost the entry of the last turn in the index of the kinds, by
    /// which the setting is read. The first daemon after it reads the whole log, says so, makes the index anew and
    /// judges steer once more. So steer is off, nothing counts as lost, and the next start has nothing to say.
    #[test]
    fn a_start_makes_a_damaged_index_anew_and_then_judges_steer() {
        let home = TestHome::new("index").expect("a home of the test");
        stop(started(&home)).expect("the daemon stops");
        let ids = ids::read_ids(home.folder())
            .expect("the ids of the home read")
            .expect("the first start keeps the ids of the home");
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let clock = SimulatedClock::new(at);
        let mut store = SqliteStore::open(
            home.folder(),
            draw(&clock, &SeededEntropy::new(9)).expect("a draw"),
            &Roots::of_this_process(),
            crate::cli::db::pause(),
        )
        .expect("the store of the home opens")
        .store;
        let here = steered::Here::of(home.folder());
        let mut last = 0;
        for on in [true, false] {
            let stands = steered::stands(&store.reader(), ids.node, &here).expect("the log reads");
            let turning = steered::Turning {
                node: ids.node,
                person: ids.person,
                here: &here,
                clock: &clock,
                entropy: &SeededEntropy::new(20 + u64::from(on)),
            };
            let event = steered::turn(on, &stands, &turning).expect("steer is turned");
            let text = serde_json::to_string(&event.expect("it stood otherwise")).expect("a text");
            let made = store.append(vec![text]).expect("the turn is taken");
            let [Appended::New(position)] = &made[..] else {
                panic!("{made:?}");
            };
            last = position.change().get();
        }
        store.close().expect("the store closes");
        // An entry of the index holds the name of the kind and the change behind it.
        let entry = [
            &b"steer.switched"[..],
            &[u8::try_from(last).expect("a small change")],
        ]
        .concat();
        reindexed::loses(&home, &entry);
        for start in 0..2 {
            let (diagnostics, queue) = Diagnostics::new();
            let started = started_saying(&home, diagnostics);
            let hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
            let steer = hub.door().steer;
            drop(hub);
            let said = queue.taken();
            assert!(!steer, "start {start}: {said}");
            assert_eq!(
                said.contains("a part of the store is damaged: the index of the kinds. "),
                start == 0,
                "{said}"
            );
            assert_eq!(
                said.contains("made anew: the index of the kinds. No event"),
                start == 0,
                "{said}"
            );
            assert_eq!(
                said.contains("steer is on"),
                start == 0,
                "it was read by the index first: {said}"
            );
            assert!(
                !said.contains("not made anew") && !said.contains("said is lost"),
                "{said}"
            );
            stop(started).expect("the daemon stops");
        }
    }

    /// A disk lost the text `lost` in the store of a home, and the index of the kinds the entry of `text`, which stands at `change`.
    fn damages(home: &TestHome, lost: &str, (text, change): (&str, u8)) {
        let file = home.folder().join(hive_store::sqlite::FILE);
        let mut bytes = fs::read(&file).expect("the file reads");
        let lost = lost.as_bytes();
        let at = bytes.windows(lost.len()).position(|part| part == lost);
        bytes[at.expect("the text is there")..][..lost.len()].fill(0);
        let kind = serde_json::from_str::<serde_json::Value>(text).expect("JSON");
        let kind = kind["kind"].as_str().expect("a kind").as_bytes();
        fs::write(&file, &bytes).expect("the file is written");
        reindexed::loses(home, &[kind, &[change]].concat());
    }

    /// Two indexes hold an entry that the log does not have. The person accepted one of them: nothing is made anew, and what is
    /// said names the other and the command that takes the word for it. With that word both are made at once.
    #[test]
    fn a_word_for_one_of_two_indexes_says_which_waits_and_begins_nothing() {
        let home = TestHome::new("index-of-two").expect("a home of the test");
        let open = || {
            let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(9));
            let (made, roots) = (made.expect("a draw"), Roots::of_this_process());
            let opened = SqliteStore::open(home.folder(), made, &roots, crate::cli::db::pause());
            opened.expect("the store opens").store
        };
        let mut texts = Sample::Ep7.read().expect("the sample reads").texts;
        texts.truncate(64);
        let mut store = open();
        store.append(texts.clone()).expect("the texts are taken");
        store.close().expect("the store closes");
        let text = serde_json::from_str::<serde_json::Value>(&texts[40]).expect("JSON");
        let id: uuid::Uuid = serde_json::from_value(text["id"].clone()).expect("an id");
        let kind = text["kind"].as_str().expect("a kind");
        let file = home.folder().join(hive_store::sqlite::FILE);
        let mut bytes = fs::read(&file).expect("the file reads");
        for entry in [
            [kind.as_bytes(), &[41]].concat(),
            [&id.as_bytes()[..], &[41]].concat(),
        ] {
            let mut pages = bytes.chunks_mut(4_096).filter(|page| page[0] == 10);
            let at = pages.find_map(|page| {
                let at = page.windows(entry.len()).position(|part| part == entry)?;
                Some(&mut page[at])
            });
            *at.expect("an index holds the entry") ^= 1;
        }
        fs::write(&file, &bytes).expect("the file is written");
        let mut store = open();
        let ahead = store.log_ahead();
        let read = ahead.read(&Scope::All, None, NonZeroUsize::new(100).expect("a page"));
        assert_eq!(read.expect("the log reads").entries.len(), 64);
        drop(ahead);
        let rows = store.damaged_rows();
        let accepted = super::super::placing::accepted::AcceptedLosses::default();
        let losses = Losses::new(rows.clone(), accepted);
        let unlike: Vec<_> = rows.unlike().into_iter().map(|(_, named)| named).collect();
        assert_eq!(unlike.len(), 2, "{unlike:?}");
        let mut makes = |indexes: &[UnlikeIndex]| {
            let word = LossAccepted {
                rows: Vec::new(),
                indexes: Some(indexes.to_vec()),
            };
            let (steps, mut said) = (std::cell::Cell::new(0), Vec::new());
            let step = |_| steps.set(steps.get() + 1);
            makes_accepted_anew(&mut store, &losses, Some(&word), step, |line| {
                said.push(line)
            });
            (steps.get(), said.join("\n"))
        };
        let (kinds, ids) = ("the index of the kinds", "the index of the ids");
        for (one, accepted, waits) in [(0, ids, kinds), (1, kinds, ids)] {
            let (steps, said) = makes(&unlike[one..=one]);
            assert_eq!(steps, 0, "{said}");
            assert_eq!(
                said,
                format!(
                    "hive daemon: not made anew: {accepted}, which the person accepted. Hive makes all of them anew at once or none, and their word is still to come for {waits}. hive db accept takes it, and Hive makes them anew together then"
                )
            );
            assert_eq!(rows.indexes().len(), 2);
        }
        let (steps, said) = makes(&unlike);
        assert_eq!(steps, 2, "it is made, and the file is held");
        assert!(
            said.ends_with(&format!("hive daemon: made anew: {kinds} and {ids}")),
            "{said}"
        );
        assert_eq!(rows.count(), 0);
        store.close().expect("the store closes");
    }

    /// The job of a word makes an index anew once the log holds the event of that word, and nothing where the group that
    /// was to write it was not kept. What came of it stands in the log of the daemon.
    #[test]
    fn a_word_that_the_log_does_not_hold_lets_no_index_go() {
        let home = TestHome::new("index-word").expect("a home of the test");
        let open = || {
            let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(9));
            let (made, roots) = (made.expect("a draw"), Roots::of_this_process());
            let opened = SqliteStore::open(home.folder(), made, &roots, crate::cli::db::pause());
            opened.expect("the store opens").store
        };
        let mut texts = Sample::Ep7.read().expect("the sample reads").texts;
        texts.truncate(64);
        let of_the_work = |text: &&String| text.contains("\"kind\":\"tool.called\"");
        let lost = texts.iter().find(of_the_work).expect("a call of a tool");
        let mut store = open();
        store.append(texts.clone()).expect("the texts are taken");
        store.close().expect("the store closes");
        damages(&home, lost, (&texts[40], 41));
        let store = open();
        let ahead = store.log_ahead();
        let read = ahead.read(&Scope::All, None, NonZeroUsize::new(100).expect("a page"));
        assert_eq!(read.expect("the log reads").entries.len(), 64);
        drop(ahead);
        let rows = store.damaged_rows();
        let accepted = super::super::placing::accepted::AcceptedLosses::default();
        let losses = Losses::new(rows.clone(), accepted);
        let (diagnostics, queue) = Diagnostics::new();
        let (log, running) = Log::start(store, QUEUE_OF_JOBS).expect("the writer starts");
        let makes_anew = making_anew(log.clone(), losses, diagnostics);
        let id = |text: &str| -> hive_core::event::EventId {
            let text = serde_json::from_str::<serde_json::Value>(text).expect("JSON");
            serde_json::from_value(text["id"].clone()).expect("an id")
        };
        let nowhere =
            id(&serde_json::json!({ "id": "01b8fbe5-0000-7000-8000-000000000001" }).to_string());
        for (id, is_kept) in [(nowhere, false), (id(&texts[0]), true)] {
            let word = LossAccepted {
                rows: Vec::new(),
                indexes: None,
            };
            makes_anew.begins(id, word);
            // The next job stands behind it.
            let (tell, told) = std::sync::mpsc::channel();
            log.run(
                |_| Ok(()),
                move |ended| tell.send(ended).expect("it is told"),
            )
            .expect("the queue takes it");
            told.recv().expect("it ends").expect("it is done");
            let said = queue.taken();
            assert_eq!(rows.indexes().is_empty(), is_kept, "{said}");
            let made = said.contains("hive daemon: made anew: the index of the kinds");
            assert_eq!((made, said.is_empty()), (is_kept, !is_kept), "{said}");
        }
        drop((log, makes_anew));
        let store = running.stop().expect("the writer stops");
        store.close().expect("the store closes");
    }

    /// A start over an index that is damaged goes on where it is not made anew, and says why and what counts then: here
    /// a row of the log does not read, so the index may be all that names its event.
    #[test]
    fn a_start_goes_on_where_a_damaged_index_is_not_made_anew() {
        let home = TestHome::new("index-stays").expect("a home of the test");
        let mut store = SqliteStore::open(
            home.folder(),
            draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(9)).expect("a draw"),
            &Roots::of_this_process(),
            crate::cli::db::pause(),
        )
        .expect("the store opens")
        .store;
        let mut said = Vec::new();
        let step = |step| panic!("a whole store needs no step: {step:?}");
        assert!(!makes_indexes_anew(&mut store, step, |line| said.push(line)));
        assert!(said.is_empty(), "a whole store needs no word: {said:?}");
        let mut texts = Sample::Ep7.read().expect("the sample reads").texts;
        texts.truncate(64);
        store.append(texts.clone()).expect("the texts are taken");
        store.close().expect("the store closes");
        damages(&home, &texts[20], (&texts[40], 41));
        let (diagnostics, queue) = Diagnostics::new();
        let started = started_saying(&home, diagnostics);
        let said = queue.taken();
        assert!(
            said.contains("a part of the store is damaged: the index of the kinds. "),
            "{said}"
        );
        assert!(
            said.contains("not made anew: the index of the kinds. "),
            "{said}"
        );
        assert!(
            said.contains("the row of the change 21 is damaged"),
            "{said}"
        );
        assert!(
            said.contains("what 1 event of the log said is lost"),
            "{said}"
        );
        assert!(
            said.contains("a damaged index hides 1 event from a read, and nothing of that is lost"),
            "{said}"
        );
        stop(started).expect("the daemon stops");
    }

    /// A start removes the files of the last readings of the status line that were written more
    /// than a week before it by its clock, and keeps the newer ones (`readings.rs`).
    #[test]
    fn a_start_sweeps_the_readings_written_more_than_a_week_before_it() {
        let home = TestHome::new("sweep").expect("a home of the test");
        let folder = home.folder().join(readings::READINGS).join(HARNESS);
        std::fs::create_dir_all(&folder).expect("the folder of the readings is made");
        // The time on the clock of the start of `started`.
        let start = std::time::UNIX_EPOCH + Duration::from_millis(1_893_456_000_000);
        let hour = Duration::from_secs(60 * 60);
        for (name, written) in [
            ("old", start - readings::KEPT - hour),
            ("recent", start - readings::KEPT + hour),
        ] {
            let file = std::fs::File::create(folder.join(name)).expect("a file of a reading");
            file.set_modified(written)
                .expect("the time of the file is set");
        }
        let (diagnostics, queue) = Diagnostics::new();
        let started = started_saying(&home, diagnostics);
        stop(started).expect("the daemon stops");
        let left: Vec<String> = std::fs::read_dir(&folder)
            .expect("the folder of the readings stays")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(left, ["recent"]);
        let said = queue.taken();
        assert!(
            !said.contains("readings"),
            "a sweep that removed what it should says nothing: {said}"
        );
    }

    #[test]
    fn a_start_in_a_home_that_others_may_write_says_so_once() {
        let home = TestHome::new("open").expect("a home of the test");
        let (diagnostics, queue) = Diagnostics::new();
        let started = started_saying(&home, diagnostics);
        stop(started).expect("the daemon stops");
        // Every start says which port it took and why (`kept.rs`), and nothing else of its home.
        let said = queue.taken();
        assert_eq!(
            said.lines()
                .filter(|line| !line.starts_with("hive daemon: listens on "))
                .collect::<Vec<_>>(),
            Vec::<&str>::new(),
            "a home of its user alone is said nothing of: {said}"
        );
        // The folder keeps the rights of its owner, and others may write into it.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(home.folder(), std::fs::Permissions::from_mode(0o777))
                .expect("others may write into the home");
        }
        #[cfg(windows)]
        let_others_write(home.folder());
        let (diagnostics, queue) = Diagnostics::new();
        let started = started_saying(&home, diagnostics);
        stop(started).expect("the daemon stops");
        let said = queue.taken();
        let lines: Vec<&str> = said
            .lines()
            .filter(|line| !line.starts_with("hive daemon: listens on "))
            .collect();
        assert_eq!(
            lines,
            [rights_line(home.folder())
                .expect("a line is said of a home that others may write")
                .as_str()],
            "the start says once that others may write into its home"
        );
    }

    /// The pieces in which the test of the close in stages sends a body after the answer: all but
    /// one of them make up [`DRAIN_MOST`] bytes.
    const PIECES: usize = 8;

    #[test]
    fn an_answer_before_the_body_is_followed_by_a_close_in_stages() {
        let home = TestHome::new("stages").expect("a home of the test");
        let started = started(&home);
        let port = started.port;
        // Bounds that the test does not reach: the close in stages ends when the client closes.
        let (stop, served) = serving_within(
            started,
            Bounds {
                head: NEVER,
                body: NEVER,
                drain: NEVER,
                grace: NEVER,
                idle: NEVER,
                write: NEVER,
                spool: NEVER,
                ruled: NEVER,
                steer: NEVER,
                search: NEVER,
                unhurried: false,
            },
        );
        let mut stream = connected(port);
        stream
            .write_all(
                format!(
                    "POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {HOOK_MOST}\r\n\r\n"
                )
                .as_bytes(),
            )
            .unwrap_or_else(|why| panic!("the head is not written: {why}"));
        let answer =
            rest_of(&stream).unwrap_or_else(|why| panic!("no answer within {WAIT:?}: {why}"));
        let answered = read_answer(&answer).unwrap_or_else(|| {
            panic!(
                "the answer does not read: {}",
                String::from_utf8_lossy(&answer)
            )
        });
        assert_eq!(
            answered.status, 401,
            "the door refuses a request without a token"
        );
        // The client goes on with its body after the end of the answer. A connection that the
        // daemon closed outright answers the first piece with a reset, which fails the next.
        let (_open, pause) = mpsc::channel::<()>();
        let piece = vec![b' '; DRAIN_MOST / PIECES];
        for sent in 1..PIECES {
            let _ = pause.recv_timeout(TICK);
            stream.write_all(&piece).unwrap_or_else(|why| {
                panic!(
                    "the piece {sent} of a body after an answer that came before it meets a closed connection: the daemon closes such a connection in stages, and reads on and drops up to DRAIN_MOST bytes until its client closes, so that an answer given before the end of its request arrives rather than a reset (the module doc, The serving): {why}"
                )
            });
        }
        drop(stream);
        stop_serving(stop, &served);
    }

    #[test]
    fn a_head_that_does_not_end_within_its_deadline_is_closed_unanswered() {
        let home = TestHome::new("head").expect("a home of the test");
        let started = started(&home);
        let port = started.port;
        let (stop, served) = serving_within(
            started,
            Bounds {
                head: SHORT,
                ..Bounds::DAEMON
            },
        );
        let held = holding(port);
        let rest = rest_of(&held);
        assert!(
            matches!(&rest, Ok(rest) if rest.is_empty()),
            "a head that never ends is held past its deadline of {SHORT:?}, or answered: the daemon closes its connection unanswered at the deadline of the head (the module doc, The serving): {rest:?}"
        );
        stop_serving(stop, &served);
    }

    /// Writes a whole request of `method` on `path` with `body`, `bearer` and the header lines
    /// `more`, on a connection of its own.
    fn asking_with(
        port: u16,
        bearer: &Token,
        (method, path, body): (&str, &str, &str),
        more: &str,
    ) -> TcpStream {
        let mut stream = connected(port);
        stream
            .write_all(
                format!(
                    "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{more}Connection: close\r\n\r\n{body}",
                    bearer.as_str(),
                    body.len()
                )
                .as_bytes(),
            )
            .unwrap_or_else(|why| panic!("the request is not written: {why}"));
        stream
    }

    /// The key of the hooks of the daemon `started`, which it gives here.
    fn key_of_the_hooks(started: &Started) -> Token {
        let (status, body) = asked(started, "POST", "/daemon/hook-key", b"{}");
        assert_eq!(status, 200, "the key of the hooks is given");
        let given: serde_json::Value = serde_json::from_slice(&body).expect("the answer reads");
        serde_json::from_value(given["key"].clone()).expect("a key")
    }

    /// The places of `stop` that are taken, of `most`.
    fn waiting(places: &Places, most: usize) -> usize {
        most - places.free.available_permits()
    }

    /// The deadlines of a head and of a body bound the client. A request that came whole and waits
    /// for the lock of the hub, which a call holds, is answered once the hub is free, however long
    /// that took: a read and a hook with the token, which wait at the door, and a hook with the key,
    /// which passed it.
    #[test]
    fn a_request_that_came_whole_waits_for_the_hub_past_the_deadline_of_a_head() {
        let home = TestHome::new("door-held").expect("a home of the test");
        let started = started(&home);
        let hub = Arc::clone(&started.hub);
        let (port, token, key) = (
            started.port,
            started.token.clone(),
            key_of_the_hooks(&started),
        );
        let (stop, served) = serving_within(
            started,
            Bounds {
                head: SHORT,
                body: SHORT,
                ..Bounds::DAEMON
            },
        );
        taken(&home);
        let hook = session_start("held");
        for (bearer, asked) in [
            (&token, ("GET", "/v1/installation", "")),
            (&token, ("POST", "/hooks/claude-code", hook.as_str())),
            (&key, ("POST", "/hooks/claude-code", hook.as_str())),
        ] {
            let held = hub.lock().unwrap_or_else(PoisonError::into_inner);
            let mut stream = asking_with(port, bearer, asked, "");
            // The deadline of the head passes twice over while the hub is held.
            stream.set_read_timeout(Some(SHORT * 3)).expect("a timeout");
            let early = stream.read(&mut [0_u8; 1]);
            assert!(
                early.is_err(),
                "the connection of {} {}, which came whole, is closed or answered while a call holds the lock of the hub, past the deadline of a head of {SHORT:?}: that deadline bounds the client and not the daemon (the module doc, The serving): {early:?}",
                asked.0,
                asked.1
            );
            drop(held);
            stream.set_read_timeout(Some(WAIT)).expect("a timeout");
            let rest = rest_of(&stream);
            assert!(
                matches!(&rest, Ok(rest) if rest.starts_with(b"HTTP/1.1 200")),
                "{} {}, which waited for the lock of the hub, is not answered once the hub is free: {rest:?}",
                asked.0,
                asked.1
            );
        }
        stop_serving(stop, &served);
    }

    /// A request to the handler, with no socket: `POST` of `body` to `path` with `token`.
    fn posted(port: u16, token: &Token, path: &str, body: String) -> axum::extract::Request {
        axum::http::Request::post(path)
            .header("Host", format!("127.0.0.1:{port}"))
            .header("Authorization", format!("Bearer {}", token.as_str()))
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(body))
            .expect("a request")
    }

    /// What `call` gives within `most`, or `None` where it still runs then.
    async fn ended_within<T>(most: Duration, call: impl Future<Output = T>) -> Option<T> {
        tokio::select! {
            biased;
            gave = call => Some(gave),
            () = Deadline::after(most) => None,
        }
    }

    /// What the handler knows of the hooks of `hub`, with `places` places.
    fn with_places(hub: &Arc<Mutex<Hub<SqliteStore>>>, places: usize) -> Stop {
        let hooks = hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .door_of_the_hooks();
        Stop {
            hooks: Some(hooks),
            places: Places::of(places, HOOKS_WAIT_BYTES),
            ..Stop::default()
        }
    }

    /// A request whose client went while a call held the lock of the hub. A hook with the key is taken
    /// once the hub is free: it is of the form `http`, which has no spool. A hook with the token of
    /// `api.json` is not, since its shim spooled it, nor is a command, since nobody would learn that
    /// it was done. The end of a client drops its request, as the test does.
    #[test]
    fn of_the_requests_whose_client_went_only_a_hook_with_the_key_is_taken() {
        let home = TestHome::new("door-gone").expect("a home of the test");
        let started = started(&home);
        let (hub, port, token) = (
            Arc::clone(&started.hub),
            started.port,
            started.token.clone(),
        );
        let key = key_of_the_hooks(&started);
        let doors = hub.lock().unwrap_or_else(PoisonError::into_inner).doors();
        let known = with_places(&hub, 1);
        let places = known.places.clone();
        let proof = ProofKey::from_bytes([1; 32]);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let reached = || hub.lock().unwrap_or_else(PoisonError::into_inner).reached();
        let turn = r#"{"turn":true}"#.to_owned();
        for (bearer, path, body, of_the_key) in [
            (&token, "/daemon/hook-key", turn, false),
            (&token, "/hooks/claude-code", session_start("token"), false),
            (&key, "/hooks/claude-code", session_start("key"), true),
        ] {
            let before = reached();
            let held = hub.lock().unwrap_or_else(PoisonError::into_inner);
            let mut request = Box::pin(answer(
                &hub,
                &proof,
                &known,
                &None,
                Ruling {
                    doors: doors.clone(),
                    ..ruling()
                },
                posted(port, bearer, path, body),
            ));
            // The request is polled until it waits for the hub: at the door after the first poll, and
            // a hook of the key once it has the place.
            let waits = runtime.block_on(async {
                for _ in 0..WAIT.as_millis() / TICK.as_millis() {
                    if ended_within(TICK, &mut request).await.is_some() {
                        return false;
                    }
                    if !of_the_key || waiting(&places, 1) == 1 {
                        return true;
                    }
                }
                false
            });
            assert!(
                waits,
                "{path} waits for the lock of the hub, which the test holds"
            );
            drop(request);
            assert_eq!(
                waiting(&places, 1),
                usize::from(of_the_key),
                "a hook of the key holds its place while it waits for the hub, though its client went"
            );
            drop(held);
            if of_the_key {
                assert!(
                    comes(|| reached() != before),
                    "a hook of the key that came whole is not taken within {WAIT:?} where its client went while a call held the lock of the hub (the module doc, The serving)"
                );
                assert!(
                    comes(|| waiting(&places, 1) == 0),
                    "the hook gives its place back once its job is with the writer"
                );
                continue;
            }
            // A request after it is answered once the hub is free, and the one before it left nothing.
            let next = runtime.block_on(answer(
                &hub,
                &proof,
                &known,
                &None,
                ruling(),
                posted(port, &key, "/hooks/claude-code", "{}".to_owned()),
            ));
            assert_eq!(next.status(), 200, "a hook of the key, which holds nothing");
            assert_eq!(
                reached(),
                before,
                "{path} is not done: its client went at the door"
            );
            let keys = hub
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .admits_by_key(
                    "POST",
                    "/hooks/claude-code",
                    &[("Authorization", &format!("Bearer {}", key.as_str()))],
                )
                .is_some();
            assert!(
                keys,
                "the key that stood stands: the ask to turn it is not done"
            );
        }
        drop(runtime);
        stop(started).expect("the daemon of the test stops");
    }

    /// The hooks of the key that wait for the hub have places, and one that finds none free is busy at
    /// once, while a call holds the lock of the hub. The door judges its key first.
    #[test]
    fn a_hook_of_the_key_that_finds_no_place_is_busy_and_one_with_a_wrong_key_is_refused() {
        let home = TestHome::new("door-full").expect("a home of the test");
        let started = started(&home);
        let (hub, port) = (Arc::clone(&started.hub), started.port);
        let key = key_of_the_hooks(&started);
        let known = with_places(&hub, 0);
        let proof = ProofKey::from_bytes([1; 32]);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let status = |token: &Token| {
            let request = posted(port, token, "/hooks/claude-code", session_start("full"));
            let answered = answer(&hub, &proof, &known, &None, ruling(), request);
            runtime
                .block_on(ended_within(WAIT, answered))
                .map(|answered| answered.status().as_u16())
        };
        let held = hub.lock().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(
            status(&key),
            Some(503),
            "a hook that finds no place is busy at once, and does not wait for the hub"
        );
        drop(held);
        assert_eq!(
            status(&Token::from_bytes([7; 32])),
            Some(401),
            "a hook with a wrong key is refused, and not busy"
        );
        stop(started).expect("the daemon of the test stops");
    }

    /// The inputs of the hooks that wait are bounded in all, and each place and its bytes are free
    /// again once the hook let go.
    #[test]
    fn the_places_bound_the_bytes_of_the_hooks_that_wait() {
        let places = Places::of(3, 10);
        let now = || Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let first = places.take(6, now).expect("6 bytes of 10");
        assert!(places.take(5, now).is_none(), "4 bytes are free, and not 5");
        assert_eq!(waiting(&places, 3), 1, "a hook that is busy holds no place");
        let second = places.take(4, now).expect("4 bytes of 4");
        drop(first);
        let third = places.take(6, now).expect("the 6 bytes of the first");
        drop((second, third));
        assert_eq!(waiting(&places, 3), 0);
        assert_eq!(places.bytes.available_permits(), 10);
    }

    /// A daemon of a test that serves on the simulated clock that it is given with, at the time
    /// `FIRED`, whose key of the hooks is given.
    struct OverHttp {
        home: TestHome,
        clock: Arc<SimulatedClock>,
        hub: Arc<Mutex<Hub<SqliteStore>>>,
        port: u16,
        token: Token,
        key: Token,
        places: Places,
        /// What the daemon said.
        said: crate::daemon::diagnostics::Queue,
        stop: oneshot::Sender<()>,
        served: mpsc::Receiver<io::Result<()>>,
    }

    /// The time at which the clock of [`OverHttp`] stands first.
    const FIRED: i64 = 1_893_456_000_000;

    impl OverHttp {
        fn started(word: &str) -> Self {
            Self::started_within(word, Bounds::DAEMON)
        }

        /// [`OverHttp::started`] within `bounds`.
        fn started_within(word: &str, bounds: Bounds) -> Self {
            Self::serving(word, bounds, |_| ())
        }

        /// One that never scans the files. A scan comes every two seconds of real time, however the clock of
        /// the test stands, and after it the places of the runs are read that nobody asked: a test that counts
        /// those reads finds one more wherever it takes as long.
        fn without_scans(word: &str) -> Self {
            Self::serving(word, Bounds::DAEMON, |started| started.watching = None)
        }

        /// One that serves within `bounds`, as `set` leaves what the start gave.
        fn serving(word: &str, bounds: Bounds, set: impl FnOnce(&mut Started)) -> Self {
            let home = TestHome::new(word).expect("a home of the test");
            let at = Timestamp::from_unix_millis(FIRED).expect("a time");
            let clock = Arc::new(SimulatedClock::new(at));
            let (diagnostics, said) = Diagnostics::new();
            let mut started = started_at(&home, diagnostics, 7, Arc::clone(&clock));
            set(&mut started);
            let places = started.places.clone();
            let (hub, port, token) = (
                Arc::clone(&started.hub),
                started.port,
                started.token.clone(),
            );
            let key = key_of_the_hooks(&started);
            let (stop, served) = serving_within(started, bounds);
            taken(&home);
            lock(&hub).asks_no_disk();
            Self {
                home,
                clock,
                hub,
                port,
                token,
                key,
                places,
                said,
                stop,
                served,
            }
        }

        /// Posts `body` with `bearer` and the header lines `more`, and reads nothing.
        fn hook(&self, bearer: &Token, body: &str, more: &str) -> TcpStream {
            asking_with(
                self.port,
                bearer,
                ("POST", "/hooks/claude-code", body),
                more,
            )
        }

        /// The events of the log, each with its kind, its time in milliseconds after [`FIRED`] and
        /// its data.
        fn log(&self) -> Vec<(String, i64, serde_json::Value)> {
            let page = Client::find(self.home.folder())
                .and_then(|client| client.ask("GET", "/v1/events?limit=1000", b"", WAIT))
                .expect("the log is read");
            let page: serde_json::Value = serde_json::from_slice(&page.body).expect("a page");
            (page["items"].as_array().expect("items").iter())
                .map(|item| {
                    let event = &item["event"];
                    let at: Timestamp =
                        serde_json::from_value(event["at"].clone()).expect("a time");
                    let kind = event["kind"].as_str().expect("a kind").to_owned();
                    (kind, at.unix_millis() - FIRED, event["data"].clone())
                })
                .collect()
        }
    }

    /// The hooks of the form `http` that come while a call holds the hub for 14 s, over the socket of
    /// the daemon with the key, each of whose clients gives up after a second: every one is taken once
    /// the hub is free, in the order in which they came and at the time at which each came, and not at
    /// the time at which the hub was free.
    #[test]
    fn hooks_with_the_key_that_wait_for_the_hub_are_taken_in_their_order_at_their_time() {
        const HOOKS: i64 = 10;
        let over = OverHttp::started("http-waits");
        let first = over.hook(&over.token, &session_start("s"), "");
        rest_of(&first).expect("the start of the session is answered");
        let places = over.places.clone();
        let held = over.hub.lock().unwrap_or_else(PoisonError::into_inner);
        for n in 0..HOOKS {
            let body = format!(
                r#"{{"hook_event_name":"SubagentStart","session_id":"s","agent_id":"w{n}","agent_type":"t{n}"}}"#
            );
            let hook = over.hook(&over.key, &body, "");
            let waits = usize::try_from(n).unwrap_or_default() + 1;
            assert!(
                comes(|| waiting(&places, HOOKS_WAIT_MOST) == waits),
                "the hook {n} waits for the hub"
            );
            drop(hook);
            over.clock
                .advance(hive_core::time::Duration::from_millis(1_400).expect("a time"));
        }
        drop(held);
        assert!(
            comes(|| waiting(&places, HOOKS_WAIT_MOST) == 0),
            "every hook is taken"
        );
        let workers = || -> Vec<(String, i64)> {
            (over.log().into_iter())
                .filter(|(kind, _, data)| kind == "agent.started" && data["name"] != "claude-code")
                .filter_map(|(_, at, data)| Some((data["name"].as_str()?.to_owned(), at)))
                .filter(|(name, _)| name.starts_with('t'))
                .collect()
        };
        assert!(
            comes(|| workers().len() == 10),
            "ten workers start: {:?}",
            over.log()
        );
        let expected: Vec<(String, i64)> =
            (0..HOOKS).map(|n| (format!("t{n}"), n * 1_400)).collect();
        assert_eq!(
            workers(),
            expected,
            "in their order, each at the time at which it came"
        );
        stop_serving(over.stop, &over.served);
    }

    /// The two hooks of one firing (`twins.rs`), one of the form `http` that waits while a call holds
    /// the hub for 14 s, and one of a shim, whose input comes from the spool afterwards under its own
    /// stamp: the input is taken once, since the first is stamped as it came.
    #[test]
    fn the_twin_of_a_hook_with_the_key_that_waited_for_the_hub_is_taken_once() {
        let over = OverHttp::started("http-twin");
        let first = over.hook(&over.token, &session_start("s"), "");
        rest_of(&first).expect("the start of the session is answered");
        let body = r#"{"session_id":"s","prompt_id":"p1","cwd":"/work/shop","hook_event_name":"PostToolUse","tool_name":"TaskCreate","tool_use_id":"t1","tool_input":{},"tool_response":{"task":{"id":"t1"}},"duration_ms":5}"#;
        let held = over.hub.lock().unwrap_or_else(PoisonError::into_inner);
        let by_key = over.hook(&over.key, body, "");
        let places = over.places.clone();
        assert!(
            comes(|| waiting(&places, HOOKS_WAIT_MOST) == 1),
            "the hook waits for the hub"
        );
        drop(by_key);
        over.clock
            .advance(hive_core::time::Duration::from_millis(14_000).expect("a time"));
        drop(held);
        let created = || {
            (over.log().iter())
                .filter(|(kind, ..)| kind == "task.created")
                .count()
        };
        assert!(
            comes(|| created() == 1),
            "the hook with the key is taken: {:?}",
            over.log()
        );
        let stamp = format!("{STAMP}: {FIRED}.{}\r\n", "11".repeat(16));
        let shim = over.hook(&over.token, body, &stamp);
        let answer = rest_of(&shim).expect("the hook of the shim is answered");
        assert!(
            answer.starts_with(b"HTTP/1.1 200"),
            "{}",
            String::from_utf8_lossy(&answer)
        );
        assert_eq!(
            created(),
            1,
            "the input of the two hooks is taken once: {:?}",
            over.log()
        );
        stop_serving(over.stop, &over.served);
    }

    /// The time of an answer of the rules counts from the time at which a hook with the key came whole,
    /// which is the time of its stamp. One that waited longer than its harness waits is taken, and no
    /// rule is asked: the log would say of a call that ran that a rule refused it. One that did not
    /// wait is answered by the rule.
    #[test]
    fn a_hook_with_the_key_that_outwaited_its_harness_is_taken_and_asked_no_rule() {
        use super::super::hub::asked::{Launched, WHY, WITHIN, one_rule};
        use crate::cli::hook::HARNESS_VERSION;
        use hive_rules::list::defined::Act;

        let over = OverHttp::started("http-ruled");
        let act = Act::Deny {
            reason: WHY.to_owned(),
        };
        let rules = one_rule(
            &over.home,
            "no-bash",
            Point::ToolAboutToRun,
            Some("Bash"),
            act,
        );
        let (tested, _) = hive_claude::versions::TESTED[0];
        {
            let mut hub = over.hub.lock().unwrap_or_else(PoisonError::into_inner);
            hub.ruled_by(rules, WITHIN);
            hub.launched_by(Launched::with("s", tested));
        }
        let first = over.hook(&over.token, &session_start("s"), "");
        rest_of(&first).expect("the start of the session is answered");
        let version = format!("{HARNESS_VERSION}: {tested}\r\n");
        let call = |id: &str| {
            format!(
                r#"{{"session_id":"s","prompt_id":"p1","cwd":"/work/shop","permission_mode":"default","hook_event_name":"PreToolUse","tool_name":"Bash","tool_use_id":"{id}","tool_input":{{"command":"ls"}}}}"#
            )
        };
        let count = |what: &str| {
            (over.log().iter())
                .filter(|(kind, ..)| kind == what)
                .count()
        };
        let held = over.hub.lock().unwrap_or_else(PoisonError::into_inner);
        let waited = over.hook(&over.key, &call("t1"), &version);
        assert!(
            comes(|| waiting(&over.places, HOOKS_WAIT_MOST) == 1),
            "it waits for the hub"
        );
        over.clock
            .advance(hive_core::time::Duration::from_millis(14_000).expect("a time"));
        drop(held);
        let answer = rest_of(&waited).expect("the hook is answered");
        let answer = String::from_utf8_lossy(&answer).into_owned();
        assert!(!answer.contains(WHY), "nobody waits for a rule: {answer}");
        assert_eq!(
            count("tool.called"),
            1,
            "the call is taken: {:?}",
            over.log()
        );
        assert_eq!(
            count("rule.decided"),
            0,
            "no rule is asked: {:?}",
            over.log()
        );

        let asked = over.hook(&over.key, &call("t2"), &version);
        let answer = rest_of(&asked).expect("the hook is answered");
        let answer = String::from_utf8_lossy(&answer).into_owned();
        assert!(
            answer.contains(WHY),
            "the rule answers a hook that did not wait: {answer}"
        );
        assert_eq!(count("rule.decided"), 1, "{:?}", over.log());
        stop_serving(over.stop, &over.served);
    }

    /// The files of a place, whose read waits until the test lets it go.
    struct SlowGrounds {
        snapshot: Arc<hive_registry::registry::Snapshot>,
        /// Told `true` as a read begins, and `false` where nothing let it go in time.
        began: Mutex<mpsc::Sender<bool>>,
        goes: Mutex<mpsc::Receiver<()>>,
        /// The end of a folder whose read does not wait.
        passes: Arc<Mutex<Option<&'static str>>>,
    }

    impl crate::daemon::placing::files::Grounds for SlowGrounds {
        fn stands(
            &self,
            place: Option<&hive_store::projections::tree::places::Place>,
        ) -> crate::daemon::placing::files::Stands {
            let folder = place.map(|place| place.folder.as_str().replace('\\', "/"));
            let passes = *lock(&self.passes);
            // For no place the disk is not asked.
            if folder.is_some_and(|folder| !passes.is_some_and(|end| folder.ends_with(end))) {
                let began = lock(&self.began);
                let _ = began.send(true);
                if lock(&self.goes).recv_timeout(WAIT).is_err() {
                    let _ = began.send(false);
                }
            }
            crate::daemon::placing::files::Stands {
                snapshot: Arc::clone(&self.snapshot),
                own: None,
                roots: Vec::new(),
                mains: Vec::new(),
                alone: true,
                is_nowhere: false,
                door: crate::daemon::placing::door::testing::by_the_files(&self.snapshot),
            }
        }

        fn types(
            &self,
            _: Option<&hive_store::projections::tree::places::Place>,
            _: Option<&Path>,
        ) -> crate::daemon::placing::types::Types {
            crate::daemon::placing::types::Types::default()
        }

        /// Each project has the one folder `/work/shop`.
        fn folders(
            &self,
            _: hive_core::id::ProjectId,
            here: hive_core::id::NodeId,
        ) -> Vec<hive_store::projections::tree::places::Place> {
            let folder = "/work/shop";
            vec![hive_store::projections::tree::places::Place {
                node: here,
                key: folder.to_owned(),
                folder: hive_core::place::Folder::new(folder.to_owned()).expect("a folder"),
                resolved: true,
                workspace: hive_core::id::WorkspaceId::derived(here, folder),
                checkout: None,
                repository: None,
            }]
        }
    }

    /// The files of a launch are read once, before the hub takes it: while they are read, the hub and the
    /// writer of the log take a hook. Where the read does not end, the launch is refused once its time is over.
    #[test]
    fn the_files_of_a_launch_are_read_once_and_hold_up_no_hook() {
        use super::super::hub::first_world;
        use crate::daemon::parts::Serve;
        use crate::daemon::placing::launch::ToPlace;
        use crate::daemon::placing::world::{self, World as Homely, tree_of_projects};
        use crate::daemon::served::{Command, Decided, Reply, Serving};
        use hive_api::contract::error::{ErrorCode, Problem};
        use hive_api::contract::resource::Resource;
        use hive_api::server::read::World;
        use hive_api::server::{Asking, problem};

        /// The commands of the sessions, which place a launch and make none.
        struct Asks;
        impl Serve for Asks {
            fn resources(&self) -> &'static [Resource] {
                &[Resource::Sessions]
            }

            fn answer(&self, _: Asking<'_>, serving: &Serving<'_>) -> Reply {
                let asked = ToPlace {
                    project: world::project_id(2),
                    role: None,
                    tier: None,
                    node: serving.state.installation.node,
                    run: world::run_id(101),
                    opens: true,
                    cap: None,
                    knows: None,
                    agent: world::agent_id(101),
                    session: world::session_id(101),
                };
                let says = |words: &str| {
                    let problem_of = Problem::new(ErrorCode::CommandRefused, words);
                    problem(&problem_of, &[])
                };
                let conflict = says("the id is of another command");
                let job = move |deciding: &mut dyn crate::daemon::served::Deciding| {
                    let became = deciding.places(&asked)?;
                    let placed = |_| "it is placed".to_owned();
                    let words = became.placed.map_or_else(|no| no.words, placed);
                    Ok(Decided::Refused(says(&words)))
                };
                Reply::Command(Command::deciding(job, conflict))
            }
        }

        let over = OverHttp::started("http-launch");
        let files = Homely::new("http-launch-of");
        let ahead = super::super::sources::Hand::default();
        let ((began, begins), (go, goes)) = (mpsc::channel(), mpsc::channel());
        {
            let mut hub = lock(&over.hub);
            let world = World {
                projects: vec![(None, tree_of_projects())],
                ..first_world()
            };
            hub.define(world, Some(files.prices()));
            let slow = SlowGrounds {
                snapshot: files.registry().current(),
                began: Mutex::new(began),
                goes: Mutex::new(goes),
                passes: Arc::default(),
            };
            hub.place_workers(Arc::default(), Arc::new(slow));
            hub.reads_ahead_until(ahead.clone());
            hub.steers();
            hub.steered_by(Box::new(Asks));
        }
        let launches = |n: u8| {
            let (project, none) = (world::project_id(2), serde_json::Value::Null);
            let body = serde_json::json!({
                "project": project, "run": none, "role": none, "brief": "go",
            })
            .to_string();
            let id = format!("Hive-Command: 019af463-8f9b-7001-8203-0405060708{n:02}\r\n");
            let of = ("POST", laid::LAUNCHES.1, body.as_str());
            asking_with(over.port, &over.token, of, &id)
        };
        let answer = |asked: &TcpStream| {
            let answer = rest_of(asked).expect("the launch is answered");
            String::from_utf8_lossy(&answer).into_owned()
        };
        let asked = launches(1);
        assert_eq!(begins.recv_timeout(WAIT), Ok(true), "a read begins");
        let beside = over.hook(&over.token, &session_start("beside"), "");
        rest_of(&beside).expect("a hook is answered meanwhile");
        go.send(()).expect("the read waits");
        let read = answer(&asked);
        assert!(read.contains("it is placed"), "{read}");
        assert_eq!(begins.try_iter().count(), 0, "no second read");
        // No launch is taken while a session lives whose process the daemon does not know.
        let ended = over.hook(&over.token, &session_end("beside"), "");
        rest_of(&ended).expect("the end of the session is taken");
        ahead.pass();
        let asked = launches(2);
        assert_eq!(begins.recv_timeout(WAIT), Ok(true), "a read begins");
        let read = answer(&asked);
        assert!(read.contains("were not read in time"), "{read}");
        assert!(
            read.contains("the files of the project web, ")
                && read.contains("Launch again once it does"),
            "it names the project and says what to do: {read}"
        );
        go.send(()).expect("the read still waits");
        stop_serving(over.stop, &over.served);
    }

    /// No first call of a worker waits for the places of the runs that the log holds, and none passes for it:
    /// a daemon reads them as it begins to serve, and once its list takes the router while it runs.
    #[test]
    fn the_places_of_the_runs_are_read_before_a_worker_is_asked_for() {
        for while_it_runs in [false, true] {
            let over = OverHttp::started("places-ahead");
            let asked = over.hook(&over.token, &session_start("s1"), "");
            rest_of(&asked).expect("the start of a session is taken");
            let OverHttp {
                home,
                clock,
                stop,
                served,
                ..
            } = over;
            stop_serving(stop, &served);
            let switches_on = || {
                let on = "[router]\nlevel = \"enforce\"\n";
                fs::write(home.folder().join("rules.toml"), on).expect("the rules are written");
            };
            if !while_it_runs {
                switches_on();
            }
            let started = started_at(&home, Diagnostics::new().0, 8, Arc::clone(&clock));
            let hub = Arc::clone(&started.hub);
            let has_left = || lock(&hub).learns_ahead().is_some();
            assert_eq!(has_left(), !while_it_runs, "before it serves");
            if while_it_runs {
                // The scan that is due as the serving begins finds the file.
                switches_on();
                clock.advance(hive_core::time::Duration::from_millis(3_600_000).expect("an hour"));
            }
            let (stop, served) = serving(started);
            let is_ready = || lock(&hub).asks_the_router() && !has_left();
            assert!(
                comes(is_ready),
                "switched on while it runs: {while_it_runs}"
            );
            stop_serving(stop, &served);
        }
    }

    /// The files by which the router judges the call of a worker are read once, before the hub takes the
    /// hook: while they are read, the hub and the writer of the log take another hook. So it is for a hook
    /// with the token and for one with the key, and a call of another tool reads none. A read that does not
    /// end takes no answer of the person's rules away at advise: the call is answered once the time for the read is
    /// over.
    /// For a hook of the spool the drain reads them. A rule of the person that reads what a worker starts on
    /// has them read as well.
    #[test]
    fn the_files_of_a_call_of_a_worker_are_read_once_and_hold_up_no_other_hook() {
        use super::super::hub::asked::{Launched, WITHIN};
        use super::super::hub::first_world;
        use crate::cli::hook::HARNESS_VERSION;
        use crate::daemon::placing::world::{World as Homely, model, tree_of_projects};
        use crate::rules::making::{Definitions, NoProfiles};
        use crate::rules::order::Settings;
        use hive_api::server::read::World;
        use hive_core::event::placement::Level;
        use hive_rules::contract::Unreachable;
        use hive_rules::list::defined::{Act, Definition, When};

        let over = OverHttp::without_scans("http-files");
        let files = Homely::new("http-files-of");
        let desk = Arc::new(Desk::default());
        let ahead = super::super::sources::Hand::default();
        let settings = Settings {
            router: Some(Level::Advise),
            ..Settings::default()
        };
        let denies = Definition {
            name: "not-that".parse().expect("a name"),
            at: vec![Point::ToolAboutToRun],
            when: When {
                input: vec!["what no worker does".to_owned()],
                ..When::default()
            },
            act: Act::Deny {
                reason: "it is denied".to_owned(),
            },
            unreachable: Unreachable::Open,
            reports: false,
        };
        let definitions = Definitions {
            settings,
            rules: vec![denies],
        };
        let (rules, _) = Rules::start_with(
            over.home.folder(),
            Ok(definitions.clone()),
            Arc::new(NoProfiles),
            false,
            Arc::clone(&desk) as Arc<dyn crate::enforce::Spawns>,
        )
        .expect("the asker of the test starts");
        let rules = Arc::new(rules);
        let (tested, _) = hive_claude::versions::TESTED[0];
        let (began, begins) = mpsc::channel();
        let (go, goes) = mpsc::channel();
        let passes = Arc::default();
        {
            let mut hub = lock(&over.hub);
            hub.ruled_by(Arc::clone(&rules), WITHIN);
            hub.launched_by(Launched::with("s", tested));
            let world = World {
                projects: vec![(None, tree_of_projects())],
                accounts: Homely::accounts(),
                ..first_world()
            };
            hub.define(world, Some(files.prices()));
            let slow = SlowGrounds {
                snapshot: files.registry().current(),
                began: Mutex::new(began),
                goes: Mutex::new(goes),
                passes: Arc::clone(&passes),
            };
            hub.place_workers(Arc::clone(&desk), Arc::new(slow));
            hub.reads_ahead_until(ahead.clone());
        }
        let starts = |session: &str, folder: &str| {
            let start = serde_json::json!({
                "hook_event_name": "SessionStart",
                "session_id": session,
                "cwd": folder,
                "source": "startup",
                "model": model("opus").as_str(),
            });
            let start = over.hook(&over.token, &start.to_string(), "");
            rest_of(&start).expect("the start of the session is answered");
        };
        starts("s", "/work/shop");
        let version = format!("{HARNESS_VERSION}: {tested}\r\n");
        let asks = |tool: &str, id: &str, prompt: &str| {
            serde_json::json!({
                "hook_event_name": "PreToolUse",
                "session_id": "s",
                "prompt_id": "p1",
                "cwd": "/work/shop",
                "tool_name": tool,
                "tool_use_id": id,
                "tool_input": { "subagent_type": "reviewer", "prompt": prompt, "model": "opus" },
            })
            .to_string()
        };
        let call = |tool: &str, id: &str| asks(tool, id, "read it");
        let command = over.hook(&over.token, &call("Bash", "t0"), &version);
        rest_of(&command).expect("a call of another tool is answered");
        for (n, bearer) in [&over.token, &over.key].into_iter().enumerate() {
            let id = format!("t{}", n + 1);
            let asked = over.hook(bearer, &call("Agent", &id), &version);
            assert_eq!(begins.recv_timeout(WAIT), Ok(true), "{id}: a read begins");
            let beside = over.hook(&over.token, &session_start(&format!("beside-{id}")), "");
            rest_of(&beside).expect("another hook is answered meanwhile");
            go.send(()).expect("the read waits");
            rest_of(&asked).expect("the call is answered");
            assert_eq!(desk.stands().0, n + 1, "{id}: the router was asked of it");
            let more = begins.try_iter().count();
            assert_eq!(more, 0, "{id}: no second read, none that held up the other");
        }
        ahead.pass();
        let late = "were not read in time";
        for (id, prompt, words, started) in [
            ("t3", "do what no worker does", "it is denied", 2),
            ("t4", "read it", late, 3),
        ] {
            let asked = over.hook(&over.token, &asks("Agent", id, prompt), &version);
            assert_eq!(begins.recv_timeout(WAIT), Ok(true), "{id}: a read begins");
            let answer = rest_of(&asked).expect("the call is answered while its files are read");
            let answer = String::from_utf8_lossy(&answer).into_owned();
            assert!(answer.contains(words), "{id}: {answer}");
            assert_eq!(desk.stands().0, started, "{id}: the workers that started");
            go.send(()).expect("the read still waits");
        }
        assert!(over.said.taken().contains(late), "the daemon says it too");
        // Its own files were read by then, and the place of another run was not: the router is asked.
        starts("elsewhere", "/work/till");
        *lock(&passes) = Some("/work/shop");
        let ahead = super::super::sources::Hand::default();
        lock(&over.hub).reads_ahead_until(ahead.clone());
        let asked = over.hook(&over.token, &call("Agent", "t7"), &version);
        assert_eq!(
            begins.recv_timeout(WAIT),
            Ok(true),
            "the other place is read"
        );
        ahead.pass();
        let answer = rest_of(&asked).expect("the call is answered meanwhile");
        let answer = String::from_utf8_lossy(&answer).into_owned();
        assert!(!answer.contains(late), "it is judged: {answer}");
        assert_eq!(desk.stands().0, 4, "it started");
        go.send(()).expect("the read of the other place waits");
        assert!(
            comes(|| lock(&over.hub).learns_ahead().is_none()),
            "it is known"
        );
        // As many readings are under way as may be, as on a disk that hangs: the next call has none, and its
        // answer says so. Once they ended a call is judged again.
        lock(&over.hub).reads_ahead_until(super::super::sources::Hand::default());
        let mut under_way: Vec<_> = (0..laid::MOST_UNDER_WAY)
            .map(|n| {
                let hub = lock(&over.hub);
                let since = Since {
                    at: hub.now(),
                    most: WITHIN,
                };
                let input = call("Agent", &format!("hangs-{n}"));
                let input = Call::of(input.as_bytes()).expect("the call of a worker");
                let ahead = hub.reads_ahead("claude-code", input, (since, None), None);
                let reading = ahead.expect("the router is asked").reading;
                reading.expect("so many may be under way")
            })
            .collect();
        for (id, is_late, started) in [("t8", true, 5), ("t9", false, 6)] {
            if !is_late {
                under_way.drain(..);
            }
            let asked = over.hook(&over.token, &call("Agent", id), &version);
            let answer = rest_of(&asked).expect("the call is answered");
            let answer = String::from_utf8_lossy(&answer).into_owned();
            assert_eq!(answer.contains(late), is_late, "{id}: {answer}");
            assert_eq!(desk.stands().0, started, "{id}: it started");
        }
        *lock(&passes) = None;
        // The worker of a call that no daemon answered started as well, and the drain reads for it. A line
        // of the daemon is said again after a minute.
        let minutes = hive_core::time::Duration::from_millis(120_000).expect("two minutes");
        over.clock.advance(minutes);
        let stamp = Stamp {
            at: lock(&over.hub).now(),
            seed: [0x55; 16],
        };
        let note = spool::Note {
            stated: Some(tested.to_owned()),
            ..spool::Note::default()
        };
        let (home, input) = (over.home.folder(), call("Agent", "t5"));
        go.send(()).expect("the read of the drain finds it");
        spool::keep_noted(
            home,
            "claude-code",
            &stamp,
            &note,
            input.as_bytes(),
            &spool::BOUND,
        )
        .expect("the hook is kept");
        let drain = drain_over(&over.home, &over.hub, (over.port, &over.token));
        assert!(drain.pass().is_ok(), "the drain passes");
        assert!(comes(|| desk.stands().0 == 7), "its worker is known");
        let said = over.said.taken();
        assert!(!said.contains(late), "the job has what was read: {said}");
        assert_eq!(begins.try_iter().count(), 1, "its files are read once");
        // The rule of the person reads what the worker starts on, so they are read for it alone as well.
        rules.take(Ok(Definitions {
            settings: Settings::default(),
            ..definitions
        }));
        assert!(!lock(&over.hub).asks_the_router());
        let asked = over.hook(&over.token, &call("Agent", "t6"), &version);
        assert_eq!(begins.recv_timeout(WAIT), Ok(true), "a read begins");
        go.send(()).expect("the read waits");
        rest_of(&asked).expect("the call is answered");
        stop_serving(over.stop, &over.served);
    }

    /// The rule of the router gives no answer in time to the call of a worker, as where the machine gives its
    /// thread no time. The hook waits for it with the writer free, so that another one is taken meanwhile, and
    /// its harness reads what the rule says in the end. Before each further ask there is a pause, each twice as
    /// long as the one before it, in which the rule is not asked.
    #[test]
    fn a_call_of_a_worker_waits_for_a_late_rule_and_holds_up_no_other_hook() {
        use super::super::hub::asked::{Launched, WITHIN};
        use crate::cli::hook::HARNESS_VERSION;
        use crate::enforce::{Becomes, Spawn, Spawns};
        use crate::rules::making::{Definitions, NoProfiles};
        use crate::rules::order::Settings;
        use hive_core::event::placement::Level;

        struct Late {
            began: Mutex<mpsc::Sender<()>>,
            goes: Mutex<mpsc::Receiver<()>>,
        }
        impl Spawns for Late {
            fn becomes(&self, _: &Spawn) -> Option<Becomes> {
                let _ = lock(&self.began).send(());
                let _ = lock(&self.goes).recv();
                Some(Becomes::Refused("the budget is reached".to_owned()))
            }
        }

        let over = OverHttp::started("http-again");
        let ((began, begins), (go, goes)) = (mpsc::channel(), mpsc::channel());
        let ((paused, pauses), ends) = (mpsc::channel(), super::super::sources::Hand::default());
        let definitions = Definitions {
            settings: Settings {
                router: Some(Level::Enforce),
                ..Settings::default()
            },
            rules: Vec::new(),
        };
        let late = Late {
            began: Mutex::new(began),
            goes: Mutex::new(goes),
        };
        let started = Rules::start_with(
            over.home.folder(),
            Ok(definitions),
            Arc::new(NoProfiles),
            false,
            Arc::new(late),
        );
        let (rules, _) = started.expect("the asker of the test starts");
        let rules = Arc::new(rules);
        let (tested, _) = hive_claude::versions::TESTED[0];
        {
            let mut hub = lock(&over.hub);
            hub.ruled_by(Arc::clone(&rules), Duration::from_millis(1));
            hub.launched_by(Launched::with("s", tested));
            let (paused, ends) = (Mutex::new(paused), ends.clone());
            hub.pauses_by(Arc::new(move |pause| {
                let _ = lock(&paused).send(pause);
                ends.deadline()
            }));
        }
        let takes = |session: &str| {
            let start = over.hook(&over.token, &session_start(session), "");
            rest_of(&start).expect("the start of a session is answered");
        };
        takes("s");
        let called = || {
            let log = over.log();
            log.iter()
                .filter(|(kind, ..)| kind == "tool.called")
                .count()
        };
        let call = serde_json::json!({
            "hook_event_name": "PreToolUse",
            "session_id": "s",
            "prompt_id": "p1",
            "cwd": "/work/shop",
            "tool_name": "Agent",
            "tool_use_id": "t1",
            "tool_input": { "subagent_type": "reviewer", "prompt": "read it" },
        });
        let version = format!("{HARNESS_VERSION}: {tested}\r\n");
        let asked = over.hook(&over.token, &call.to_string(), &version);
        assert_eq!(begins.recv_timeout(WAIT), Ok(()), "the rule is asked");
        let first = pauses.recv_timeout(WAIT).expect("a pause follows");
        takes("beside");
        assert_eq!(called(), 0, "nothing is written of the call yet");
        assert!(pauses.try_recv().is_err(), "no ask in the pause");
        ends.pass();
        let second = pauses.recv_timeout(WAIT).expect("another pause follows");
        assert_eq!(second, first * 2, "each is twice as long");
        lock(&over.hub).ruled_by(rules, WITHIN);
        drop(go);
        let answer = rest_of(&asked).expect("the call is answered");
        let answer = String::from_utf8_lossy(&answer).into_owned();
        assert!(answer.contains("the budget is reached"), "{answer}");
        assert_eq!(called(), 1, "it is taken once");
        stop_serving(over.stop, &over.served);
    }

    /// The call of a worker in a session that the person started waits for no turn at the projections before
    /// its job, though the list asks the router: nothing is read for it. So it is for a hook of the spool. In a
    /// session that Hive launched it takes the turn, since the place of its run stands there.
    #[test]
    fn a_call_of_a_worker_in_a_session_of_the_person_waits_for_no_projections() {
        use super::super::hub::asked::WITHIN;
        use super::super::hub::has_the_turn;
        use crate::daemon::ruled::Launches;
        use crate::rules::making::{Definitions, NoProfiles};
        use crate::rules::order::Settings;
        use hive_adapter::HarnessVersion;
        use hive_core::event::placement::Level;

        /// The launches of a home that launched one session, which say each session that they are asked of.
        struct Asked(Mutex<mpsc::Sender<String>>);
        impl Launches for Asked {
            fn version(&self, _: &str, session: &str) -> Option<HarnessVersion> {
                let _ = lock(&self.0).send(session.to_owned());
                let (tested, _) = hive_claude::versions::TESTED[0];
                (session == "launched")
                    .then(|| HarnessVersion::from_reported(tested).expect("a version"))
            }
        }

        let over = OverHttp::started("http-by-hand");
        let definitions = Definitions {
            settings: Settings {
                router: Some(Level::Enforce),
                ..Settings::default()
            },
            rules: Vec::new(),
        };
        let started = Rules::start_with(
            over.home.folder(),
            Ok(definitions),
            Arc::new(NoProfiles),
            false,
            Arc::new(Desk::default()),
        );
        let (rules, _) = started.expect("the asker of the test starts");
        for session in ["by-hand", "launched", "by-spool"] {
            let start = over.hook(&over.token, &session_start(session), "");
            rest_of(&start).expect("the start of a session is answered");
        }
        let (says, asked) = mpsc::channel();
        {
            let mut hub = lock(&over.hub);
            hub.ruled_by(Arc::new(rules), WITHIN);
            hub.launched_by(Arc::new(Asked(Mutex::new(says))));
        }
        let call_of = |session: &str| {
            let call = serde_json::json!({
                "hook_event_name": "PreToolUse",
                "session_id": session,
                "prompt_id": "p1",
                "cwd": "/work/shop",
                "tool_name": "Agent",
                "tool_use_id": format!("of-{session}"),
                "tool_input": { "subagent_type": "reviewer", "prompt": "read it" },
            });
            call.to_string()
        };
        let calls = |session: &str| over.hook(&over.token, &call_of(session), "");
        let stamp = Stamp {
            at: lock(&over.hub).now(),
            seed: [0x57; 16],
        };
        let (home, input) = (over.home.folder(), call_of("by-spool"));
        let note = spool::Note::default();
        let input = input.as_bytes();
        spool::keep_noted(home, "claude-code", &stamp, &note, input, &spool::BOUND)
            .expect("the hook is kept");
        let drain = drain_over(&over.home, &over.hub, (over.port, &over.token));
        let asked_of = |session: &str| {
            while asked.recv_timeout(WAIT).expect("the launches are asked") != session {}
        };
        let (by_hand, launched, passed) = has_the_turn(&over.hub, || {
            let by_hand = calls("by-hand");
            // Whether files are to be read for it is asked before its job: once whether that needs the turn, and
            // once as the hub would read ahead. A turn that it waited for would hold up both.
            asked_of("by-hand");
            asked_of("by-hand");
            let launched = calls("launched");
            asked_of("launched");
            let passed = thread::spawn(move || drain.pass().is_ok());
            asked_of("by-spool");
            (by_hand, launched, passed)
        });
        assert!(passed.join().expect("no panic"), "the drain passes");
        for call in [by_hand, launched] {
            rest_of(&call).expect("the call is answered once the turn is free");
        }
        stop_serving(over.stop, &over.served);
    }

    /// A hook with the key whose client closes its connection right after its last byte is taken, with
    /// the hub free: once it came whole, no end of its client takes it back.
    #[test]
    fn a_hook_with_the_key_whose_client_goes_at_once_is_taken() {
        const HOOKS: usize = 20;
        let over = OverHttp::started("http-quick");
        for n in 0..HOOKS {
            drop(over.hook(&over.key, &session_start(&format!("quick-{n}")), ""));
        }
        let started = || {
            (over.log().iter())
                .filter(|(kind, ..)| kind == "session.started")
                .count()
        };
        assert!(
            comes(|| started() == HOOKS),
            "{} of {HOOKS} hooks are taken",
            started()
        );
        stop_serving(over.stop, &over.served);
    }

    /// The stop waits for the hooks with the key that wait for the hub, within its grace, though their
    /// clients went: the next start finds them in the log.
    #[test]
    fn the_stop_takes_the_hooks_with_the_key_that_wait_for_the_hub() {
        const HOOKS: usize = 3;
        let over = OverHttp::started("http-stop");
        let places = over.places.clone();
        let held = over.hub.lock().unwrap_or_else(PoisonError::into_inner);
        for n in 0..HOOKS {
            let hook = over.hook(&over.key, &session_start(&format!("stop-{n}")), "");
            assert!(
                comes(|| waiting(&places, HOOKS_WAIT_MOST) == n + 1),
                "the hook {n} waits"
            );
            drop(hook);
        }
        over.stop.send(()).expect("the serving waits for its stop");
        assert!(
            over.served.recv_timeout(SHORT).is_err(),
            "the stop waits for the hooks while the hub is held"
        );
        drop(held);
        (over.served.recv_timeout(WAIT).expect("the stop ends")).expect("the daemon stops cleanly");
        drop(over.hub);
        let again = started(&over.home);
        let (_, page) = asked(&again, "GET", "/v1/events?limit=1000", b"");
        let page = String::from_utf8_lossy(&page).into_owned();
        assert_eq!(page.matches("\"session.started\"").count(), HOOKS, "{page}");
        stop(again).expect("the daemon stops");
    }

    /// The stop has the hooks with the key go to the writer that wait for the events of a folded session,
    /// though those are read still as its grace ends and their clients went: the next start finds them in
    /// the log, in the order in which they came.
    #[test]
    fn the_stop_takes_the_hooks_with_the_key_that_wait_for_a_folded_session() {
        const DAY_MS: u64 = 86_400_000;
        let bounds = Bounds {
            grace: SHORT,
            ..Bounds::DAEMON
        };
        let over = OverHttp::started_within("http-line", bounds);
        for body in [session_start("s"), session_end("s")] {
            rest_of(&over.hook(&over.token, &body, "")).expect("the hook is answered");
        }
        for _ in 0..3 {
            (over.clock).advance(hive_core::time::Duration::from_millis(DAY_MS).expect("a time"));
        }
        let runtime = tokio::runtime::Runtime::new().expect("a runtime of the test");
        for _ in 0..2 {
            let _ = runtime.block_on(tick_of_the_ends(&over.hub));
        }
        let (opens, held) = mpsc::channel::<()>();
        let held = Mutex::new(held);
        let line = || {
            let hub = over.hub.lock().unwrap_or_else(PoisonError::into_inner);
            hub.its_line()
        };
        (over.hub.lock().unwrap_or_else(PoisonError::into_inner)).once_read(move || {
            // Until the test lets the read end.
            let _ = (held.lock().unwrap_or_else(PoisonError::into_inner)).recv();
        });
        let worker = |name: &str| {
            format!(
                r#"{{"hook_event_name":"SubagentStart","session_id":"s","agent_id":"{name}","agent_type":"{name}"}}"#
            )
        };
        let bodies = [worker("late-0"), session_start("new"), worker("late-1")];
        for (n, body) in bodies.iter().enumerate() {
            let hook = over.hook(&over.key, body, "");
            assert!(
                comes(|| line() == n + 1),
                "the hook {n} waits in the line: {:?}",
                line()
            );
            drop(hook);
        }
        over.stop.send(()).expect("the serving waits for its stop");
        (over.served.recv_timeout(WAIT).expect("the stop ends")).expect("the daemon stops cleanly");
        drop(opens);
        drop(over.hub);
        let again = started_at(&over.home, Diagnostics::new().0, 8, over.clock);
        let (_, page) = asked(&again, "GET", "/v1/events?limit=1000", b"");
        let page: serde_json::Value = serde_json::from_slice(&page).expect("a page");
        let came: Vec<&str> = (page["items"].as_array().expect("items").iter())
            .map(|item| &item["event"])
            .filter_map(|event| match event["kind"].as_str()? {
                "session.started" => Some("a session"),
                "agent.started" => event["data"]["name"].as_str(),
                _ => None,
            })
            .filter(|name| *name == "a session" || name.starts_with("late-"))
            .collect();
        assert_eq!(
            came,
            ["a session", "late-0", "a session", "late-1"],
            "the stop has the line go before the writer ends: serve_within in crates/hive/src/daemon/listen.rs"
        );
        stop(again).expect("the daemon stops");
    }

    #[test]
    fn a_body_that_does_not_come_within_its_deadline_is_closed_unanswered() {
        let home = TestHome::new("body").expect("a home of the test");
        let started = started(&home);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let port = started.port;
        let (stop, served) = serving_within(
            started,
            Bounds {
                body: SHORT,
                ..Bounds::DAEMON
            },
        );
        let mut stream = connected(port);
        stream
            .write_all(
                format!(
                    "POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: 100\r\n\r\n{}",
                    file.token.as_str(),
                    " ".repeat(99)
                )
                .as_bytes(),
            )
            .unwrap_or_else(|why| panic!("the request is not written: {why}"));
        let rest = rest_of(&stream);
        assert!(
            matches!(&rest, Ok(rest) if rest.is_empty()),
            "a body one byte short of its length is held past its deadline of {SHORT:?}, or answered: the daemon closes its connection unanswered at the deadline of the body (the module doc, The serving): {rest:?}"
        );
        stop_serving(stop, &served);
    }

    /// Whether the head of `answer` says `Connection: close`.
    fn says_close(answer: &[u8]) -> bool {
        String::from_utf8_lossy(answer)
            .split("\r\n\r\n")
            .next()
            .unwrap_or_default()
            .split("\r\n")
            .filter_map(|line| line.split_once(':'))
            .any(|(name, value)| {
                name.eq_ignore_ascii_case("connection")
                    && value.trim().eq_ignore_ascii_case("close")
            })
    }

    #[test]
    fn a_connection_is_closed_after_a_refusal_at_the_door() {
        let home = TestHome::new("refused").expect("a home of the test");
        let started = started(&home);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let port = started.port;
        // Deadlines, a drain and a grace that the test does not reach: only the close that follows
        // an answer ends a connection here.
        let (stop, served) = serving_within(
            started,
            Bounds {
                head: NEVER,
                body: NEVER,
                drain: NEVER,
                grace: NEVER,
                idle: NEVER,
                write: NEVER,
                spool: NEVER,
                ruled: NEVER,
                steer: NEVER,
                search: NEVER,
                unhurried: false,
            },
        );
        let host = format!("Host: 127.0.0.1:{port}\r\n");
        let token = format!("Authorization: Bearer {}\r\n", file.token.as_str());
        let input = r#"{"hook_event_name":"SessionStart","session_id":"one"}"#;
        // Each request asks to keep its connection, as HTTP/1.1 does where it says nothing.
        for (case, request, status) in [
            (
                "a request without a token",
                format!("GET /v1/installation HTTP/1.1\r\n{host}\r\n"),
                401,
            ),
            (
                "a hook without a token, its body sent whole",
                format!(
                    "POST /hooks/claude-code HTTP/1.1\r\n{host}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{input}",
                    input.len()
                ),
                401,
            ),
            (
                "a token that the daemon does not know",
                format!(
                    "GET /v1/installation HTTP/1.1\r\n{host}Authorization: Bearer {}\r\n\r\n",
                    Token::from_bytes([9; 32]).as_str()
                ),
                401,
            ),
            (
                "a Host that is not the daemon's own",
                format!("GET /v1/installation HTTP/1.1\r\nHost: 127.0.0.1:1\r\n{token}\r\n"),
                403,
            ),
            (
                "a page of another origin",
                format!(
                    "GET /v1/installation HTTP/1.1\r\n{host}Origin: http://127.0.0.1:1\r\n{token}\r\n"
                ),
                403,
            ),
            (
                "a method that the API does not take",
                format!("DELETE /v1/installation HTTP/1.1\r\n{host}{token}\r\n"),
                405,
            ),
            (
                "the route that takes a code, and so no credential",
                format!(
                    "POST /v1/open HTTP/1.1\r\n{host}Content-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}"
                ),
                400,
            ),
        ] {
            let mut stream = connected(port);
            stream
                .write_all(request.as_bytes())
                .unwrap_or_else(|why| panic!("{case}: the request is not written: {why}"));
            let answer = rest_of(&stream).unwrap_or_else(|why| {
                panic!(
                    "{case}: the connection is still open {WAIT:?} after the request: the daemon closes a connection after a refusal of its door, so that a client without a credential keeps none (the module doc, The serving): {why}"
                )
            });
            let answered = read_answer(&answer).unwrap_or_else(|| {
                panic!(
                    "{case}: the answer does not read whole before the end of the connection: {}",
                    String::from_utf8_lossy(&answer)
                )
            });
            assert_eq!(
                answered.status,
                status,
                "{case}: {}",
                String::from_utf8_lossy(&answered.body)
            );
            assert!(
                says_close(&answer),
                "{case}: the answer says that the connection closes: {}",
                String::from_utf8_lossy(&answer)
            );
        }
        stop_serving(stop, &served);
    }

    /// The one answer that comes next on a kept connection: its head up to its end, and as many
    /// bytes of body as its length says, each read within [`WAIT`], a socket timeout.
    fn next_answer(mut stream: &TcpStream) -> Vec<u8> {
        let mut answer = Vec::new();
        let mut byte = [0_u8; 1];
        while !answer.ends_with(b"\r\n\r\n") {
            stream
                .read_exact(&mut byte)
                .unwrap_or_else(|why| panic!("the head of the answer does not come: {why}"));
            answer.push(byte[0]);
        }
        let length = String::from_utf8_lossy(&answer)
            .split("\r\n")
            .filter_map(|line| line.split_once(':'))
            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, value)| value.trim().parse::<usize>().ok())
            .unwrap_or_else(|| {
                panic!(
                    "the answer has no length: {}",
                    String::from_utf8_lossy(&answer)
                )
            });
        let mut body = vec![0; length];
        stream
            .read_exact(&mut body)
            .unwrap_or_else(|why| panic!("the body of the answer does not come: {why}"));
        answer.extend_from_slice(&body);
        answer
    }

    #[test]
    fn a_client_that_passed_the_door_keeps_its_connection() {
        let home = TestHome::new("kept").expect("a home of the test");
        let started = started(&home);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let port = started.port;
        let (stop, served) = serving(started);
        let ask = |last: &str| {
            format!(
                "GET /v1/installation HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\n{last}\r\n",
                file.token.as_str()
            )
        };
        let mut stream = connected(port);
        stream
            .write_all(ask("").as_bytes())
            .unwrap_or_else(|why| panic!("the first request is not written: {why}"));
        let first = next_answer(&stream);
        assert_eq!(
            read_answer(&first).map(|answered| answered.status),
            Some(200),
            "the first request is answered: {}",
            String::from_utf8_lossy(&first)
        );
        assert!(
            !says_close(&first),
            "an answer to a client that passed the door keeps its connection: {}",
            String::from_utf8_lossy(&first)
        );
        stream
            .write_all(ask("Connection: close\r\n").as_bytes())
            .unwrap_or_else(|why| panic!("the second request is not written: {why}"));
        let second = rest_of(&stream).unwrap_or_else(|why| {
            panic!("the connection is not closed after its last answer: {why}")
        });
        assert_eq!(
            read_answer(&second).map(|answered| answered.status),
            Some(200),
            "a client that passed the door asks again on the connection that it kept: {}",
            String::from_utf8_lossy(&second)
        );
        stop_serving(stop, &served);
    }

    /// While another program holds the port that the hooks of the form `http` name, each start
    /// binds the port of the start before, so the daemon stays where the web UI and telemetry found
    /// it, and each says that it could not bind the port of the hooks (`kept.rs`, The port).
    #[test]
    fn while_the_port_of_the_hooks_is_held_a_start_keeps_the_port_of_the_start_before() {
        let home = TestHome::new("hook-port-held").expect("a home of the test");
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let holder = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port of the test");
        let hooks = holder.local_addr().expect("its address").port();
        Keys::load(home.folder())
            .0
            .give(hook_key::Ask::Give, at, hooks, || Some([1; 32]))
            .expect("a key is kept");
        let line = format!(
            "the port {hooks} that the hooks of the form http of this home are sent to could not be bound"
        );
        let (diagnostics, said) = Diagnostics::new();
        let first = started_by(&home, diagnostics, 7);
        let (first_took, lines) = (first.took, said.taken());
        stop(first).expect("the daemon stops");
        assert!(
            matches!(first_took, Took::Kept(port) if port != hooks),
            "the first start binds the port that the start before kept: {first_took:?} {lines}"
        );
        assert!(lines.contains(&line), "the first start says it: {lines}");
        // The second start reads the port that the first kept, as a restart does.
        let (diagnostics, said) = Diagnostics::new();
        let second = start(
            &Config {
                home: home.folder().to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::new(SimulatedClock::new(at)),
            Arc::new(SeededEntropy::new(8)),
            diagnostics,
        )
        .unwrap_or_else(|why| panic!("the daemon of the test does not start again: {why}"));
        let (second_took, lines) = (second.took, said.taken());
        stop(second).expect("the daemon stops");
        assert_eq!(
            second_took,
            Took::Kept(first_took.port()),
            "while the port of the hooks is held, a start keeps the port of the start before: look at kept::bind in crates/hive/src/daemon/listen.rs: {lines}"
        );
        assert!(lines.contains(&line), "the second start says it: {lines}");
        assert!(
            lines.contains(&format!(
                "listens on 127.0.0.1:{}, the port of the start before, as the system did not let it bind the port that the hooks of the form http name, {hooks}",
                first_took.port()
            )),
            "the start names the port that it kept and the one that it could not bind: {lines}"
        );
        drop(holder);
    }

    /// A start of a home that holds the key of the hooks binds the port that the hooks of the form
    /// `http` name, which the file of the key keeps, before the port of the start before: where
    /// another program holds it, the start takes another and says so, and once it is free again, the
    /// next start binds it (`hook_key.rs`, The port of the hooks).
    #[test]
    fn a_start_binds_the_port_that_the_hooks_name_and_says_where_it_cannot() {
        let home = TestHome::new("hook-port").expect("a home of the test");
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let holder = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port of the test");
        let hooks = holder.local_addr().expect("its address").port();
        Keys::load(home.folder())
            .0
            .give(hook_key::Ask::Give, at, hooks, || Some([1; 32]))
            .expect("a key is kept");
        // Each start of the test keeps another port of the system as the port of the start before.
        let (diagnostics, said) = Diagnostics::new();
        let started = started_by(&home, diagnostics, 7);
        let (took, lines) = (started.took, said.taken());
        stop(started).expect("the daemon stops");
        assert_ne!(took.port(), hooks);
        assert!(
            lines.contains(&format!(
                "the port {hooks} that the hooks of the form http of this home are sent to could not be bound"
            )),
            "the start says that it could not bind the port of the hooks: {lines}"
        );
        drop(holder);
        let (diagnostics, said) = Diagnostics::new();
        let started = started_by(&home, diagnostics, 7);
        let (took, lines) = (started.took, said.taken());
        stop(started).expect("the daemon stops");
        assert_eq!(
            took,
            Took::Kept(hooks),
            "the start binds the port that the hooks name, not that of the start before: {lines}"
        );
        assert!(
            !lines.contains("could not be bound"),
            "a start that binds it says nothing of it: {lines}"
        );
    }

    /// A hook that the key of the hooks admitted keeps its connection, as one with a credential;
    /// a key that the daemon did not give closes it (`hook_key.rs`).
    #[test]
    fn a_hook_that_the_key_admitted_keeps_its_connection() {
        let home = TestHome::new("key-kept").expect("a home of the test");
        let started = started(&home);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let port = started.port;
        let (stop, served) = serving(started);
        let host = format!("Host: 127.0.0.1:{port}\r\n");
        let given = raw_answer(
            port,
            &format!(
                "POST /daemon/hook-key HTTP/1.1\r\n{host}Authorization: Bearer {}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}",
                file.token.as_str()
            ),
        );
        let given = read_answer(&given).expect("the key is given");
        assert_eq!(given.status, 200);
        let given: serde_json::Value = serde_json::from_slice(&given.body).expect("the key reads");
        let key = given["key"].as_str().expect("a key").to_owned();
        let hook = |bearer: &str, session: &str, last: &str| {
            let input = format!(
                r#"{{"hook_event_name":"SessionStart","session_id":"{session}","cwd":"/work/shop","source":"startup"}}"#
            );
            format!(
                "POST /hooks/claude-code HTTP/1.1\r\n{host}Authorization: Bearer {bearer}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{last}\r\n{input}",
                input.len()
            )
        };
        let mut stream = connected(port);
        stream
            .write_all(hook(&key, "one", "").as_bytes())
            .unwrap_or_else(|why| panic!("the first hook is not written: {why}"));
        let first = next_answer(&stream);
        assert_eq!(
            read_answer(&first).map(|answered| answered.status),
            Some(200),
            "{}",
            String::from_utf8_lossy(&first)
        );
        assert!(
            !says_close(&first),
            "a hook that the key admitted keeps its connection: look at crates/hive/src/daemon/listen.rs: {}",
            String::from_utf8_lossy(&first)
        );
        stream
            .write_all(hook(&key, "two", "Connection: close\r\n").as_bytes())
            .unwrap_or_else(|why| panic!("the second hook is not written: {why}"));
        let second = rest_of(&stream).unwrap_or_else(|why| {
            panic!("the connection is not closed after its last answer: {why}")
        });
        assert_eq!(
            read_answer(&second).map(|answered| answered.status),
            Some(200)
        );
        let nobody = Token::from_bytes([9; 32]);
        let mut stream = connected(port);
        stream
            .write_all(hook(nobody.as_str(), "three", "").as_bytes())
            .unwrap_or_else(|why| panic!("the hook is not written: {why}"));
        let refused = rest_of(&stream).unwrap_or_else(|why| {
            panic!("a key that the daemon did not give keeps its connection: {why}")
        });
        assert_eq!(
            read_answer(&refused).map(|answered| answered.status),
            Some(401)
        );
        assert!(says_close(&refused));
        stop_serving(stop, &served);
    }

    /// A file of the web UI goes out over the socket as it lies in the binary, with its type and
    /// the headers of a page, to a request without a credential, and with the proof of the nonce of
    /// the request where it had one, as every answer carries it.
    #[test]
    fn a_file_of_the_web_ui_is_sent_with_its_headers_over_the_socket() {
        static ASSETS: &[ui::Asset] = &[
            ui::Asset {
                path: "assets/index-1a2b3c.js",
                bytes: b"export const one = 1;\n",
                content_type: "text/javascript; charset=utf-8",
            },
            ui::Asset {
                path: "index.html",
                bytes: b"<!doctype html><title>Hive</title>\n",
                content_type: "text/html; charset=utf-8",
            },
        ];
        let home = TestHome::new("ui-socket").expect("a home of the test");
        let started = started(&home);
        started
            .hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .serving(ASSETS);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let nonce = Nonce::from_bytes([7; 16]);
        let proof = file.proof.prove(&nonce);
        let port = started.port;
        let (stop, served) = serving(started);
        // The page is at `/` and under `/ui/`, and every other file at its path.
        let paths = ASSETS.iter().flat_map(|asset| {
            let paths = if asset.path == "index.html" {
                vec!["/".to_owned(), "/ui/runs".to_owned()]
            } else {
                vec![format!("/{}", asset.path)]
            };
            paths.into_iter().map(move |path| (path, asset))
        });
        let mut sent = 0;
        for ((path, asset), nonced) in paths.flat_map(|each| [(each.clone(), true), (each, false)])
        {
            sent += 1;
            let more = if nonced {
                format!("{NONCE}: {}\r\n", nonce.text())
            } else {
                String::new()
            };
            let answer = raw_answer(
                port,
                &format!(
                    "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{more}Connection: close\r\n\r\n"
                ),
            );
            let proven = if nonced {
                vec![proof.clone()]
            } else {
                Vec::new()
            };
            assert_eq!(
                proofs_in(&answer),
                proven,
                "{path}, with a nonce: {nonced}, carries the proof of its nonce, and only then"
            );
            let text = String::from_utf8_lossy(&answer).into_owned();
            let answered =
                read_answer(&answer).unwrap_or_else(|| panic!("the answer reads: {text}"));
            assert_eq!(answered.status, 200, "{text}");
            assert_eq!(
                answered.body, asset.bytes,
                "{path} sends the bytes of its file"
            );
            let head = text
                .split("\r\n\r\n")
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            for (name, value) in ui::headers_of(asset) {
                let line = format!(
                    "\r\n{}: {}",
                    name.to_ascii_lowercase(),
                    value.to_ascii_lowercase()
                );
                assert!(
                    head.contains(&line),
                    "{path} carries {name}: {value}: {text}"
                );
            }
            // A cache keeps a file apart for each nonce, as its proof is of that nonce.
            assert!(
                head.split("\r\n").any(|line| line == "vary: hive-nonce"),
                "{path} varies by the nonce: {text}"
            );
        }
        assert_eq!(
            sent, 6,
            "the page at two paths and the script, each with a nonce and without"
        );
        stop_serving(stop, &served);
    }

    /// The hub of a daemon that starts has the rules for using the accounts of its home from the start.
    #[test]
    fn a_start_puts_the_rules_for_using_the_accounts_in_force() {
        let home = TestHome::new("using-start").expect("a home of the test");
        std::fs::write(
            home.folder().join("accounts.toml"),
            "[use]\nnew_sessions_until = \"50%\"\n\n[[account]]\nid = \"019af463-8f9b-7001-8203-040506070809\"\nname = \"first\"\nprovider = \"provider-a\"\nkind = \"subscription\"\n",
        )
        .expect("the accounts of the home");
        let started = started(&home);
        let using = (started.hub.lock().unwrap_or_else(PoisonError::into_inner))
            .using()
            .clone();
        assert_eq!(using, taking_work_until_half());
        let (stop, served) = serving(started);
        stop_serving(stop, &served);
    }

    /// The hub of a daemon that starts has the standing rules of the files of its home from the start
    /// on, and not from the first scan that finds a change.
    #[test]
    fn a_start_puts_the_standing_rules_of_the_home_in_force() {
        let home = TestHome::new("standing-start").expect("a home of the test");
        std::fs::write(
            home.folder().join("inbox.toml"),
            "[[rule]]\nname = \"never-quietly\"\nask = { consequences = [\"deletes\"] }\n",
        )
        .expect("the rules of the home");
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        kept::keep_a_port_of_the_system(home.folder(), at).expect("a port is kept");
        let started = start(
            &Config {
                home: home.folder().to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::new(SimulatedClock::new(at)),
            Arc::new(SeededEntropy::new(7)),
            Diagnostics::new().0,
        )
        .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"));
        let standing = started
            .hub
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .standing();
        assert_eq!(standing.names(), ["never-quietly"]);
        let (stop, served) = serving(started);
        stop_serving(stop, &served);
    }

    /// In the mode of development a page is `307` to the dev server, and that answer too carries
    /// the proof of the nonce of the request where it had one, as every answer carries it.
    #[test]
    fn the_answer_that_sends_a_page_to_the_dev_server_carries_the_proof_of_its_nonce() {
        let home = TestHome::new("ui-dev-proof").expect("a home of the test");
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        kept::keep_a_port_of_the_system(home.folder(), at).expect("a port is kept");
        let started = start(
            &Config {
                home: home.folder().to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: Some("http://localhost:5173".to_owned()),
            },
            Arc::new(SimulatedClock::new(at)),
            Arc::new(SeededEntropy::new(7)),
            Diagnostics::new().0,
        )
        .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"));
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let nonce = Nonce::from_bytes([3; 16]);
        let proof = file.proof.prove(&nonce);
        let port = started.port;
        let (stop, served) = serving(started);
        for (more, proven) in [
            (format!("{NONCE}: {}\r\n", nonce.text()), vec![proof]),
            (String::new(), Vec::new()),
        ] {
            let answer = raw_answer(
                port,
                &format!(
                    "GET /ui/runs?tab=tree HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{more}Connection: close\r\n\r\n"
                ),
            );
            let text = String::from_utf8_lossy(&answer).into_owned();
            let answered =
                read_answer(&answer).unwrap_or_else(|| panic!("the answer reads: {text}"));
            assert_eq!(
                answered.status, 307,
                "the page goes to the dev server: {text}"
            );
            assert!(
                text.to_ascii_lowercase()
                    .contains("\r\nlocation: http://localhost:5173/ui/runs?tab=tree\r\n"),
                "to the same path and query there: {text}"
            );
            assert_eq!(
                proofs_in(&answer),
                proven,
                "the proof of the nonce, where the request had one, and only then: {text}"
            );
        }
        stop_serving(stop, &served);
    }

    /// A connection that the listener takes sends without delay (`TCP_NODELAY`), so that a frame
    /// of the live stream does not wait on the acknowledgement of the one before it (the module
    /// doc, The serving).
    #[test]
    fn a_connection_that_the_listener_takes_sends_without_delay() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        runtime.block_on(async {
            let mut listening = Listening {
                listener: Some(
                    tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                        .await
                        .expect("a port that the system gives"),
                ),
                next: None,
                bounds: Bounds::DAEMON,
                connections: Arc::default(),
            };
            let address = listening
                .local_addr()
                .expect("the address of the listener");
            let ((taken, _), client) = tokio::join!(
                listening.accept(),
                tokio::net::TcpStream::connect(address)
            );
            let client = client.expect("a connection of the test");
            assert!(
                taken
                    .stream
                    .nodelay()
                    .expect("the option of the connection"),
                "a connection that the listener took sends with a delay, behind what its client has not acknowledged"
            );
            drop(client);
        });
    }

    /// A connection that the listener takes keeps its two ends, which the handler finds by the
    /// request, and which tell the process that holds the client's end (the module doc, The
    /// serving).
    #[test]
    fn a_connection_that_the_listener_takes_keeps_its_two_ends() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        runtime.block_on(async {
            let mut listening = Listening {
                listener: Some(
                    tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                        .await
                        .expect("a port that the system gives"),
                ),
                next: None,
                bounds: Bounds::DAEMON,
                connections: Arc::default(),
            };
            let address = listening.local_addr().expect("the address of the listener");
            let ((taken, _), client) =
                tokio::join!(listening.accept(), tokio::net::TcpStream::connect(address));
            let client = client.expect("a connection of the test");
            let kept = Connection {
                daemon: address,
                client: client.local_addr().expect("the end of the client"),
            };
            let accepted = accepted(&taken);
            assert_eq!(accepted.connection(), kept);
            assert!(
                accepted.stands(),
                "the daemon's end stands while the client holds its end"
            );
            assert_eq!(
                held_ids(kept),
                Some(vec![std::process::id()]),
                "this process holds the client's end"
            );
            assert!(
                connection(&axum::extract::Request::new(Body::empty())).is_none(),
                "a request that no listener took has no ends"
            );
            drop(taken);
            assert!(
                !accepted.stands(),
                "the daemon's end of a connection that it closed stands no more"
            );
            drop(client);
        });
    }

    /// A read of `wants` bodies, answered with how many it took as its status. It tells what is free in
    /// the room as each step asks for a body, and as the answer is made.
    struct Counting {
        wants: u16,
        took: u16,
        room: live::Room,
        steps: Arc<Mutex<Vec<(usize, usize)>>>,
        answers: Arc<Mutex<Vec<(usize, usize)>>>,
    }

    impl Counting {
        fn new(wants: u16, room: &live::Room) -> Self {
            Self {
                wants,
                took: 0,
                room: room.clone(),
                steps: Arc::default(),
                answers: Arc::default(),
            }
        }
    }

    impl Reading for Counting {
        fn next(&mut self) -> Option<BodyRef> {
            self.steps.lock().expect("the steps").push(self.room.free());
            self.wants = self.wants.checked_sub(1)?;
            let unknown = format!("sha256:{:064x}", self.wants);
            Some(BodyRef::try_from(unknown).expect("a reference"))
        }

        fn took(&mut self, _: BodyRef, _: Option<Vec<u8>>) {
            self.took += 1;
        }

        fn answer(self: Box<Self>) -> Answer {
            let free = self.room.free();
            self.answers.lock().expect("the answers").push(free);
            Answer {
                status: self.took,
                headers: Vec::new(),
                body: Vec::new(),
            }
        }
    }

    /// What `test` gives, with a hub whose writer reads and a room, on a clock that nothing holds up.
    fn reads<T>(test: impl AsyncFnOnce(Arc<Mutex<Hub<MemoryStore>>>, live::Room) -> T) -> T {
        let hub = crate::daemon::hub::inboxed::off_on_a_socket("41").hub;
        let ending = live::Growth::new(None).ending();
        let room = live::Room::new(ending, Diagnostics::new().0);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .expect("a runtime of the test");
        runtime.block_on(test(Arc::new(Mutex::new(hub)), room))
    }

    /// The status of an answer that a read gave.
    fn status(ran: Ran) -> u16 {
        let Ran::Gave(Beside::Whole(answer)) = ran else {
            panic!("a read is answered whole");
        };
        answer.status
    }

    /// The socket has every body of a long read read before its answer is made, however many steps that
    /// takes. The read holds one place among the requests with work from its first step to its answer,
    /// and each step has the one turn, which nothing holds once the bodies are read.
    #[test]
    fn a_read_of_many_bodies_is_read_to_its_end_before_it_is_answered() {
        reads(async |hub, room| {
            let read = Counting::new(200, &room);
            let (steps, answers) = (Arc::clone(&read.steps), Arc::clone(&read.answers));
            let ran = read_in_steps(&hub, Box::new(read), &room).await;
            assert_eq!(status(ran), 200, "one for each body");
            let held = live::WORKS_MOST - 1;
            let steps = steps.lock().expect("the steps");
            assert!(steps.iter().all(|free| *free == (held, 0)), "{steps:?}");
            assert_eq!(*answers.lock().expect("the answers"), [(held, 1)]);
            assert_eq!(
                room.free(),
                (live::WORKS_MOST, 1),
                "it gives back what it held"
            );
        });
    }

    /// A read hands no step while another one has the turn, and a read past the places of the requests
    /// with work hands none at all. Each is busy, and gives back what it held.
    #[test]
    fn a_read_waits_for_its_turn_and_one_past_the_places_is_busy_at_once() {
        reads(async |hub, room| {
            let turn = room.turn().await.expect("the one turn");
            let read = Counting::new(1, &room);
            let steps = Arc::clone(&read.steps);
            let ran = read_in_steps(&hub, Box::new(read), &room).await;
            assert!(matches!(ran, Ran::Busy), "its turn did not come");
            assert_eq!(room.free(), (live::WORKS_MOST, 0));
            let read = Counting::new(1, &room);
            let (ran, ()) = tokio::join!(read_in_steps(&hub, Box::new(read), &room), async move {
                drop(turn)
            });
            assert_eq!(status(ran), 1, "its turn came");
            let places: Vec<_> = (0..live::WORKS_MOST).map(|_| room.work_place()).collect();
            assert!(places.iter().all(Option::is_some));
            let read = Counting {
                steps: Arc::clone(&steps),
                ..Counting::new(1, &room)
            };
            let ran = read_in_steps(&hub, Box::new(read), &room).await;
            assert!(
                matches!(ran, Ran::Busy),
                "every place is held, and the turn is free"
            );
            assert_eq!(*steps.lock().expect("the steps"), [], "no step was handed");
        });
    }

    /// A client that goes while a step of its read is with the writer gives its place back at once, and the
    /// turn once the writer is done. So clients that go again and again leave no row of steps before a hook.
    #[test]
    fn a_read_whose_client_goes_keeps_the_turn_until_its_step_is_done() {
        /// A read of no body, whose one step says that it runs and then waits.
        struct Holds(tokio::sync::mpsc::UnboundedSender<()>, mpsc::Receiver<()>);
        impl Reading for Holds {
            fn next(&mut self) -> Option<BodyRef> {
                let _ = self.0.send(());
                let _ = self.1.recv_timeout(WAIT);
                None
            }
            fn took(&mut self, _: BodyRef, _: Option<Vec<u8>>) {}
            fn answer(self: Box<Self>) -> Answer {
                server::refuse(ErrorCode::Internal)
            }
        }
        reads(async |hub, room| {
            let (runs, mut running) = tokio::sync::mpsc::unbounded_channel();
            let (release, released) = mpsc::channel();
            tokio::select! {
                _ = read_in_steps(&hub, Box::new(Holds(runs, released)), &room) => {
                    panic!("the step waits")
                }
                began = running.recv() => began.expect("the step runs"),
            }
            assert_eq!(room.free(), (live::WORKS_MOST, 0), "the client went");
            release.send(()).expect("the step still waits");
            while room.free().1 == 0 {
                tokio::task::yield_now().await;
            }
        });
    }

    /// A question of the system that panics is one that the system did not answer, and what it was
    /// asked for is then refused as from a sender that nobody names (`inbox/sender.rs`).
    #[test]
    fn a_question_of_the_system_that_panics_is_unanswered() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime of the test");
        let told = runtime.block_on(async {
            (
                asked_of_the_system(|| holder::Whose::NoSession.into()).await,
                asked_of_the_system(|| panic!("the question of the test")).await,
            )
        });
        let unanswered = holder::Whose::Untold(holder::Untold::Unanswered);
        let expected = (holder::Whose::NoSession.into(), unanswered.into());
        assert_eq!(told, expected);
    }

    /// The system is asked a second time where the first answer names nobody and another may name one, and no
    /// third time. A program that ended sent the request also where its connection is gone by the second.
    #[test]
    fn a_question_that_named_nobody_is_asked_once_more() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use holder::Below;
        use holder::Untold::{AnotherUsers, Bare, Ended, Gone, Hidden, Refused, Unanswered};
        use holder::Whose::{NoSession, Unplaced, Untold};

        use crate::daemon::harness::Around;

        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime of the test");
        let unread = Unplaced(Gone, Around::Unread);
        let empty = Unplaced(Unanswered, Around::Empty);
        let below = |whose, below| holder::Told { whose, below };
        let [started, dark] = [Below::Harness(9), Below::Unshown].map(|of| below(NoSession, of));
        let ended = below(Untold(Ended), Below::Harness(9));
        // A holder whose program is put in place, and one of several that hide, below a harness.
        let not_yet = below(empty, Below::Unshown);
        let may_be = below(Untold(Hidden), Below::Harness(9));
        let of_whose = [
            ([Untold(Gone), NoSession], 2, NoSession),
            ([Untold(Gone), Untold(Ended)], 2, Untold(Ended)),
            ([Untold(Gone), Untold(Gone)], 2, Untold(Gone)),
            ([Untold(Ended), NoSession], 2, NoSession),
            ([Untold(Ended), Untold(Ended)], 2, Untold(Ended)),
            ([Untold(Ended), Untold(Gone)], 2, Untold(Ended)),
            ([Untold(Unanswered), unread], 2, unread),
            ([Untold(Refused), NoSession], 2, NoSession),
            ([Untold(Refused), Untold(Refused)], 2, Untold(Refused)),
            ([Untold(Hidden), NoSession], 2, NoSession),
            ([empty, NoSession], 2, NoSession),
            ([empty, empty], 2, empty),
            ([Unplaced(Gone, Around::Empty), NoSession], 2, NoSession),
            ([Untold(AnotherUsers), NoSession], 1, Untold(AnotherUsers)),
            ([Untold(Bare), NoSession], 1, Untold(Bare)),
            ([unread, NoSession], 1, unread),
            ([NoSession, unread], 1, NoSession),
        ]
        .map(|(answers, times, told)| (answers.map(holder::Told::from), times, told.into()));
        // The second answer is taken whole, with the harness that it names, and a program that the first one
        // named ran here though its connection is gone by the second.
        let whole = [
            ([Untold(Gone).into(), started], 2, started),
            ([Untold(Gone).into(), dark], 2, dark),
            ([started, NoSession.into()], 1, started),
            ([dark, NoSession.into()], 2, NoSession.into()),
            ([dark, started], 2, started),
            ([dark, dark], 2, dark),
            ([dark, Untold(Gone).into()], 2, dark),
            ([dark, Untold(Refused).into()], 2, dark),
            ([dark, Untold(Unanswered).into()], 2, dark),
            ([dark, Untold(Hidden).into()], 2, dark),
            ([not_yet, NoSession.into()], 2, NoSession.into()),
            ([not_yet, not_yet], 2, not_yet),
            ([not_yet, Untold(Gone).into()], 2, not_yet),
            ([not_yet, Untold(Hidden).into()], 2, not_yet),
            ([may_be, Untold(Hidden).into()], 2, Untold(Hidden).into()),
            ([may_be, Untold(Gone).into()], 2, Untold(Gone).into()),
            ([may_be, may_be], 2, may_be),
            (
                [Untold(Ended).into(), Untold(Hidden).into()],
                2,
                Untold(Ended).into(),
            ),
            ([ended, Untold(Gone).into()], 2, ended),
            ([ended, Untold(Refused).into()], 2, ended),
            (
                [Untold(Ended).into(), Untold(Refused).into()],
                2,
                Untold(Ended).into(),
            ),
            (
                [Untold(Gone).into(), Untold(Refused).into()],
                2,
                Untold(Refused).into(),
            ),
        ];
        for (answers, times, told) in of_whose.into_iter().chain(whole) {
            let asked = Arc::new(AtomicUsize::new(0));
            let count = Arc::clone(&asked);
            let asks = move || {
                let nth = count.fetch_add(1, Ordering::SeqCst);
                *answers.get(nth).expect("no third time")
            };
            let case = format!("{answers:?}");
            let said = runtime.block_on(asked_till_told(asks));
            assert_eq!(said, told, "{case}");
            assert_eq!(asked.load(Ordering::SeqCst), times, "{case}");
        }
    }

    /// A prompt into a session gets the question that an answer to its item gets: with the token it
    /// is refused to the processes of a session, to nobody that the system names, and where the
    /// process of the session is not known. The record of its keeper makes that known, and so
    /// makes what comes from that process the session's. With the credential of a page both are taken for
    /// a session that is not known, and refused to the same senders otherwise. An interrupt and a stop are refused to the same
    /// senders, and not for a session whose process is not known.
    #[test]
    fn a_prompt_and_an_answer_are_refused_to_a_session_that_the_record_of_its_keeper_names() {
        /// The answer to a command of a session that passes: this hub launches nothing.
        const PASSED: u16 = 501;

        let mine = std::process::id();
        let another = crate::daemon::harness::testing::Claude::start();
        let record = |id| {
            let start = crate::daemon::launched::keeper::start_of(id);
            crate::daemon::watch::record_of(id, Some(start.expect("the process runs")))
        };
        // The process that the hooks of the session name, the record of its keeper, whether the
        // listener knows the ends of the connection, and what the refusal says.
        let cases = [
            (Some(mine), None, true, Some("a process of a session")),
            (Some(mine), None, false, Some("names no process that sent")),
            (None, None, true, Some("does not know which process")),
            (
                None,
                Some(record(mine)),
                true,
                Some("a process of a session"),
            ),
            (None, Some(record(another.id())), true, None),
            // The same once more, where a launch is the first that asks for the records of the
            // keepers.
            (None, Some(record(another.id())), true, None),
        ]
        .map(|(process, record, known, says)| {
            let named = process.map(|id| id.to_string());
            let home = TestHome::new("prompt").expect("a home of the test");
            let (hubbed, session, item) =
                crate::daemon::hub::inboxed::asked_in_a_home(named.as_deref(), home.folder());
            let case = format!("{process:?}, record {}, known {known}", record.is_some());
            if let Some(record) = record {
                crate::daemon::watch::write_record(home.folder(), session, &record);
            }
            (case, hubbed, home, (session, item), known, says)
        });
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        runtime.block_on(async {
            let mut listening = Listening {
                listener: Some(
                    tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                        .await
                        .expect("a port that the system gives"),
                ),
                next: None,
                bounds: Bounds::DAEMON,
                connections: Arc::default(),
            };
            let address = listening.local_addr().expect("the address of the listener");
            let ((taken, _), client) =
                tokio::join!(listening.accept(), tokio::net::TcpStream::connect(address));
            let client = client.expect("a connection of the test");
            for (n, (case, hubbed, _home, (session, item), known, says)) in (0..).zip(cases) {
                let (token, page) = (hubbed.token.clone(), hubbed.page.clone());
                let hub = Arc::new(Mutex::new(hubbed.hub));
                let mut sent = 0_u8;
                let mut ask = |path: &str, bearer: &str, body: &serde_json::Value| {
                    sent += 1;
                    let command = format!("019af463-8f9b-7000-8000-0000000000{sent:02x}");
                    let mut request = axum::http::Request::builder()
                        .method("POST")
                        .uri(path)
                        .header("Host", format!("127.0.0.1:{PORT}"))
                        .header("Authorization", bearer)
                        .header("Hive-Command", command)
                        .body(Body::from(body.to_string()))
                        .expect("a request");
                    if known {
                        let ends = ConnectInfo(taken.pace.clone());
                        request.extensions_mut().insert(ends);
                    }
                    let hub = Arc::clone(&hub);
                    async move {
                        let proof = ProofKey::from_bytes([3; 32]);
                        let served =
                            answer(&hub, &proof, &Stop::default(), &None, ruling(), request).await;
                        let status = served.status().as_u16();
                        let body = axum::body::to_bytes(served.into_body(), usize::MAX)
                            .await
                            .expect("the body of the answer");
                        (status, String::from_utf8_lossy(&body).into_owned())
                    }
                };
                if n == 5 {
                    let (status, words) = ask("/v1/sessions", &token, &serde_json::json!({})).await;
                    assert_eq!(status, PASSED, "a launch alone, {case}: {words}");
                    continue;
                }
                let prompt = serde_json::json!({ "text": "Go on." });
                let choice = serde_json::json!({ "choice": 0 });
                let to = |command: &str| format!("/v1/sessions/{session}/{command}");
                for (what, path, body) in [
                    ("The prompt", to("prompt"), &prompt),
                    ("The answer", format!("/v1/inbox/{item}/answer"), &choice),
                ] {
                    let (status, words) = ask(&path, &token, body).await;
                    if let Some(says) = says {
                        assert_eq!(status, 422, "{what}, {case}: {words}");
                        let words = words.to_lowercase();
                        assert!(words.contains(says), "{what}, {case}: {words}");
                        assert!(words.contains(&what.to_lowercase()), "{case}: {words}");
                    } else {
                        let passed = if what == "The answer" { 202 } else { PASSED };
                        assert_eq!(status, passed, "{what}, {case}: {words}");
                    }
                    let (status, words) = ask(&path, &page, body).await;
                    let of_a_page = says.filter(|says| !says.contains("does not know"));
                    let passed = match (what, says) {
                        _ if of_a_page.is_some() => 422,
                        ("The answer", Some(_)) => 202,
                        // The one with the token was taken before, and an item is answered once.
                        ("The answer", None) => {
                            assert!(words.contains("no longer waits"), "{case}: {words}");
                            422
                        }
                        _ => PASSED,
                    };
                    assert_eq!(status, passed, "{what} of the page, {case}: {words}");
                    let says = of_a_page.map(|says| {
                        let nobodys = says.contains("names no process");
                        if nobodys { "Send it again." } else { says }
                    });
                    let says = says.unwrap_or_default();
                    assert!(words.contains(says), "{what} of the page, {case}: {words}");
                }
                for command in ["interrupt", "stop"] {
                    let (status, words) = ask(&to(command), &token, &serde_json::json!({})).await;
                    let refused = says.filter(|says| !says.contains("does not know"));
                    let passed = if refused.is_some() { 422 } else { PASSED };
                    assert_eq!(status, passed, "{command}, {case}: {words}");
                    let says = refused.unwrap_or_default();
                    assert!(words.contains(says), "{command}, {case}: {words}");
                }
                // The record of the keeper makes the session known for a launch as well.
                let body = serde_json::json!({});
                let (status, words) = ask("/v1/sessions", &token, &body).await;
                let passed = if says.is_some() { 422 } else { PASSED };
                assert_eq!(status, passed, "a launch, {case}: {words}");
            }
            drop(client);
            drop(taken);
        });
        drop(another);
    }

    /// A command of the inbox with the token of `api.json` is refused where it comes from the
    /// processes of a session, on whatever item, where the system names no process that sent it, and
    /// where the watch knows no process of the live session that asked (`inbox/sender.rs`). With the
    /// credential of a page it is refused to the first two, and taken for a session that is not known. A
    /// read is not asked about. A launch, an interrupt and a stop are refused to a session with either
    /// credential. So a session
    /// may not make itself a page either: the making of a one-time code and its use are refused to
    /// its processes and to a sender that the system does not name, a code whose use was refused still
    /// opens the person's page,
    /// and nothing is asked of a code that does not wait to be used. The way to a page is held so while
    /// steering is off too, since a page reads the conversations then as well.
    #[test]
    fn a_command_of_the_inbox_and_a_page_are_refused_to_the_processes_of_a_session() {
        let mine = std::process::id().to_string();
        // The process that the hooks of the session name, whether the system says that it is gone,
        // whether the session ended, whether the listener knows the ends of the connection, and what
        // the refusal says. The hubs are made ahead of the runtime, as the hub blocks where it
        // writes.
        let cases = [
            (
                Some(mine.as_str()),
                false,
                false,
                true,
                Some("a process of a session"),
            ),
            (
                Some("41"),
                true,
                false,
                false,
                Some("names no process that sent"),
            ),
            (
                None,
                false,
                false,
                true,
                Some("does not know which process"),
            ),
            // The session that asked is no more, so no process of it can answer. Its item went with
            // it.
            (None, false, true, true, None),
            // The end of a session that still runs takes nothing from the check.
            (
                Some(mine.as_str()),
                false,
                true,
                true,
                Some("a process of a session"),
            ),
            // The last process that its hooks named did not run, so no process of it is known, as of
            // a session on another system of this machine, whose ids name nothing here.
            (
                Some("41"),
                true,
                false,
                true,
                Some("does not know which process"),
            ),
            // The session runs as another process, and this one is no part of it.
            (Some("41"), false, false, true, None),
        ]
        .map(|(process, gone, ended, known, says)| {
            let (hubbed, item) =
                crate::daemon::hub::inboxed::asked_on_a_socket(process, gone, ended);
            let case = format!("{process:?}, gone {gone}, ended {ended}, known {known}");
            // The end of the session withdraws its item, whatever process its hooks named.
            (case, hubbed, item, known, says, ended)
        });
        let off = crate::daemon::hub::inboxed::off_on_a_socket(&mine);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        runtime.block_on(async {
            let mut listening = Listening {
                listener: Some(
                    tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                        .await
                        .expect("a port that the system gives"),
                ),
                next: None,
                bounds: Bounds::DAEMON,
                connections: Arc::default(),
            };
            let address = listening.local_addr().expect("the address of the listener");
            let ((taken, _), client) =
                tokio::join!(listening.accept(), tokio::net::TcpStream::connect(address));
            let client = client.expect("a connection of the test");
            let until = Timestamp::from_unix_millis(1_893_484_860_000).expect("a time");
            let commands = [
                ("/defer", serde_json::json!({ "until": until })),
                ("/answer", serde_json::json!({ "choice": 0 })),
            ];
            for (case, hubbed, item, known, says, went) in cases {
                let passed = if went { 422 } else { 202 };
                let (token, page) = (hubbed.token.clone(), hubbed.page.clone());
                let hub = Arc::new(Mutex::new(hubbed.hub));
                let mut sent = 0_u8;
                let mut ask = |method: &str, path: &str, bearer: &str, body: Vec<u8>, known| {
                    sent += 1;
                    let mut request = axum::http::Request::builder()
                        .method(method)
                        .uri(path)
                        .header("Host", format!("127.0.0.1:{PORT}"))
                        .header(
                            "Hive-Command",
                            format!("019af463-8f9b-7000-8000-0000000000{sent:02x}"),
                        )
                        .body(Body::from(body))
                        .expect("a request");
                    // A page hands its code in with no credential.
                    if !bearer.is_empty() {
                        let bearer = bearer.parse().expect("a header");
                        request.headers_mut().insert("Authorization", bearer);
                    }
                    if known {
                        let ends = ConnectInfo(taken.pace.clone());
                        request.extensions_mut().insert(ends);
                    }
                    let hub = Arc::clone(&hub);
                    async move {
                        let proof = ProofKey::from_bytes([3; 32]);
                        let served =
                            answer(&hub, &proof, &Stop::default(), &None, ruling(), request).await;
                        let status = served.status().as_u16();
                        let body = axum::body::to_bytes(served.into_body(), usize::MAX)
                            .await
                            .expect("the body of the answer");
                        (status, String::from_utf8_lossy(&body).into_owned())
                    }
                };
                let (status, listed) = ask("GET", "/v1/runs", &token, Vec::new(), known).await;
                assert_eq!(status, 200, "a read, {case}: {listed}");
                let of_a_session = says.is_some_and(|says| says.contains("a process of a session"));
                let nobodys = says.is_some_and(|says| says.contains("names no process"));
                for (command, body) in &commands {
                    let path = format!("/v1/inbox/{item}{command}");
                    let body = body.to_string().into_bytes();
                    let (status, words) = ask("POST", &path, &token, body.clone(), known).await;
                    let Some(says) = says else {
                        assert_eq!(status, passed, "{command}, {case}: {words}");
                        assert_eq!(words.contains("was withdrawn"), went, "{case}: {words}");
                        continue;
                    };
                    assert_eq!(status, 422, "{command}, {case}: {words}");
                    assert!(words.contains(says), "{command}, {case}: {words}");
                    let (status, words) = ask("POST", &path, &page, body, known).await;
                    if of_a_session || nobodys {
                        assert_eq!(status, 422, "{command} of the page, {case}: {words}");
                        let says = if nobodys { "Send it again." } else { says };
                        assert!(
                            words.contains(says),
                            "{command} of the page, {case}: {words}"
                        );
                        continue;
                    }
                    assert_eq!(status, passed, "{command} of the page, {case}: {words}");
                    assert_eq!(words.contains("was withdrawn"), went, "{case}: {words}");
                }
                // So is a confirmation of the standing rules, which answer for the person from then
                // on. The hub of the test has a sanitizer that passes no rules, so one that is taken
                // for the person's is refused for that.
                let hash = format!("sha256:{}", "ab".repeat(32));
                let body = serde_json::json!({ "rules": hash }).to_string();
                let of_a_page = if nobodys {
                    Some("Send it again.")
                } else {
                    says.filter(|_| of_a_session)
                };
                for (bearer, says) in [(&token, says), (&page, of_a_page)] {
                    let path = "/v1/inbox/rules/confirm";
                    let body = body.clone().into_bytes();
                    let (status, words) = ask("POST", path, bearer, body, known).await;
                    assert_eq!(status, 422, "a confirmation, {case}: {words}");
                    let says = says.unwrap_or("The sanitizer does not pass the standing rules");
                    assert!(words.contains(says), "a confirmation, {case}: {words}");
                }
                // And so is the word that a project moved or is gone. The hub of the test reads no
                // project files, so one that is taken for the person's is answered for that.
                let body = serde_json::json!({ "project": "019af463-8f9b-7002-8203-040506070809", "shown": hash, "said": "gone" });
                for (bearer, says) in [(&token, says), (&page, of_a_page)] {
                    let body = body.to_string().into_bytes();
                    let (status, words) =
                        ask("POST", "/v1/project-moves", bearer, body, known).await;
                    let refused = if says.is_some() { 422 } else { 500 };
                    assert_eq!(status, refused, "a move, {case}: {words}");
                    let says = says.unwrap_or("reads no project files");
                    assert!(words.contains(says), "a move, {case}: {words}");
                }
                // Whose it is comes before what it is about: a session is refused on an item that
                // no view holds as well.
                let no_item = format!(
                    "/v1/inbox/{}/answer",
                    NeedsYouId::new(until, [7; RANDOM_BYTES])
                );
                let body = commands[1].1.to_string().into_bytes();
                let (status, words) = ask("POST", &no_item, &token, body, known).await;
                let refused = if of_a_session || nobodys { 422 } else { 404 };
                assert_eq!(status, refused, "no item, {case}: {words}");
                // Whose a launch, an interrupt and a stop are is asked with the credential of a page as
                // well. A launch is refused while the process of a live session is not known.
                let one = "/v1/sessions/019af463-8f9b-7001-8203-040506070809";
                for (command, path) in [
                    ("launch", "/v1/sessions".to_owned()),
                    ("interrupt", format!("{one}/interrupt")),
                    ("stop", format!("{one}/stop")),
                ] {
                    for bearer in [&token, &page] {
                        let (_, words) = ask("POST", &path, bearer, Vec::new(), known).await;
                        let launch = command == "launch";
                        let refused = if of_a_session {
                            Some("comes from a process of a session, and only the person")
                        } else if nobodys {
                            let by_a_page = !launch && bearer == &page;
                            Some(if by_a_page {
                                "Send it again."
                            } else {
                                "names no process that sent the"
                            })
                        } else {
                            says.filter(|_| launch)
                        };
                        let whose = [
                            "a process of a session",
                            "names no process",
                            "does not know which process",
                        ];
                        match refused {
                            Some(says) => {
                                assert!(words.contains(says), "{command}, {case}: {words}");
                            }
                            None => assert!(
                                !whose.iter().any(|says| words.contains(says)),
                                "{command}, {case}: {words}"
                            ),
                        }
                    }
                }
                // The way to a page is refused to a process of a session, and to a sender that nobody
                // names, since a session may have left the connection to a child.
                let code = |words: &str| -> Vec<u8> {
                    let made: serde_json::Value = serde_json::from_str(words).expect("a code");
                    serde_json::json!({ "code": made["code"] })
                        .to_string()
                        .into_bytes()
                };
                let (status, words) = ask("POST", "/v1/codes", &token, Vec::new(), known).await;
                let no_way = if of_a_session {
                    Some("Run hive open in a terminal")
                } else {
                    nobodys.then_some("Run hive open again")
                };
                if let Some(says) = no_way {
                    assert_eq!(status, 403, "a code, {case}: {words}");
                    assert!(words.contains(says), "a code, {case}: {words}");
                } else {
                    assert_eq!(status, 201, "a code, {case}: {words}");
                }
                let (status, words) = ask("POST", "/v1/codes", &token, Vec::new(), false).await;
                assert_eq!(
                    status, 403,
                    "a code of one that nobody names, {case}: {words}"
                );
                assert!(words.contains("Run hive open again"), "{case}: {words}");
                let (status, words) = of_the_person(&hub, "/v1/codes", &token, b"");
                assert_eq!(status, 201, "a code of the person, {case}: {words}");
                let code = code(&words);
                let nobody = Some("Run hive open again");
                for (known, says) in [(false, nobody), (known, no_way)] {
                    let Some(says) = says else { continue };
                    let (status, words) = ask("POST", "/v1/open", "", code.clone(), known).await;
                    assert_eq!(status, 403, "the use of a code, {case}: {words}");
                    assert!(words.contains(says), "the use of a code, {case}: {words}");
                }
                let (status, words) = if no_way.is_some() {
                    of_the_person(&hub, "/v1/open", "", &code)
                } else {
                    ask("POST", "/v1/open", "", code.clone(), known).await
                };
                assert_eq!(
                    status, 200,
                    "a code whose use was refused opens, {case}: {words}"
                );
                // Nothing is asked of a code that does not wait to be used, by whoever hands it in.
                let (status, words) = ask("POST", "/v1/open", "", code, known).await;
                assert_eq!(status, 401, "a used code, {case}: {words}");
            }
            // While steering is off, a session gets no page either: it makes no code, it hands in none
            // that the person made, and the code still opens the person's page after that. It sets no budget
            // then, with the token or with the credential of a page.
            let (token, page) = (off.token.clone(), off.page.clone());
            let hub = Arc::new(Mutex::new(off.hub));
            let ask = |path: &str, bearer: &str, body: Vec<u8>, known: bool| {
                let mut request = axum::http::Request::builder()
                    .method("POST")
                    .uri(path)
                    .header("Host", format!("127.0.0.1:{PORT}"))
                    .header("Hive-Command", "019af463-8f9b-7000-8000-0000000000b1")
                    .body(Body::from(body))
                    .expect("a request");
                if !bearer.is_empty() {
                    let bearer = bearer.parse().expect("a header");
                    request.headers_mut().insert("Authorization", bearer);
                }
                if known {
                    let ends = ConnectInfo(taken.pace.clone());
                    request.extensions_mut().insert(ends);
                }
                let hub = Arc::clone(&hub);
                async move {
                    let proof = ProofKey::from_bytes([3; 32]);
                    let served =
                        answer(&hub, &proof, &Stop::default(), &None, ruling(), request).await;
                    let status = served.status().as_u16();
                    let body = axum::body::to_bytes(served.into_body(), usize::MAX)
                        .await
                        .expect("the body of the answer");
                    (status, String::from_utf8_lossy(&body).into_owned())
                }
            };
            let (status, words) = ask("/v1/codes", &token, Vec::new(), true).await;
            assert_eq!(status, 403, "a code of a session, steering is off: {words}");
            assert!(words.contains("a process of a session"), "{words}");
            let (status, words) = ask("/v1/codes", &token, Vec::new(), false).await;
            assert_eq!(status, 403, "a code of nobody, steering is off: {words}");
            let (status, words) = of_the_person(&hub, "/v1/codes", &token, b"");
            assert_eq!(
                status, 201,
                "a code of the person, steering is off: {words}"
            );
            let made: serde_json::Value = serde_json::from_str(&words).expect("a code");
            let code = serde_json::json!({ "code": made["code"] }).to_string();
            let (status, words) = ask("/v1/open", "", code.clone().into_bytes(), true).await;
            assert_eq!(
                status, 403,
                "the code in a session, steering is off: {words}"
            );
            let (status, words) = of_the_person(&hub, "/v1/open", "", code.as_bytes());
            assert_eq!(
                status, 200,
                "the page of the person, steering is off: {words}"
            );
            let project = hive_core::id::ProjectId::new(until, [7; RANDOM_BYTES]);
            let budget = serde_json::json!({
                "place": { "kind": "project", "project": project },
                "cap": 1,
                "unit": "money",
            });
            for (by, bearer) in [("the token", &token), ("a page", &page)] {
                let body = budget.to_string().into_bytes();
                let (status, words) = ask("/v1/budgets", bearer, body, true).await;
                assert_eq!(status, 422, "a budget of a session by {by}: {words}");
                assert!(words.contains("a process of a session"), "{by}: {words}");
            }
            // One whose sender the system does not name may be a session's, with a page as with the token.
            for (by, bearer) in [("the token", &token), ("a page", &page)] {
                let body = budget.to_string().into_bytes();
                let (status, words) = ask("/v1/budgets", bearer, body, false).await;
                assert_eq!(status, 422, "a budget of nobody by {by}: {words}");
                assert!(
                    words.contains("names no process that sent"),
                    "{by}: {words}"
                );
            }
            drop(client);
            drop(taken);
        });
    }

    /// What the hub says to a command with this path, credential and body that comes from the person, as
    /// the listener hands it on once it judged the sender. It is asked on a thread of its own, since a call
    /// of the hub may block and the caller stands in a runtime.
    fn of_the_person<S>(hub: &Mutex<Hub<S>>, path: &str, bearer: &str, body: &[u8]) -> (u16, String)
    where
        S: OwnReader + Send + 'static,
        S::Reader: Reader + Send + Sync + 'static,
    {
        let host = format!("127.0.0.1:{PORT}");
        let mut headers = vec![("Host", host.as_str())];
        if !bearer.is_empty() {
            headers.push(("Authorization", bearer));
        }
        let request = Request {
            method: "POST",
            path,
            query: "",
            headers: &headers,
            body,
        };
        let answer = thread::scope(|scope| {
            let asked = scope.spawn(|| lock(hub).handle(&request));
            asked.join().expect("the hub answers")
        });
        (
            answer.status,
            String::from_utf8_lossy(&answer.body).into_owned(),
        )
    }

    /// The connection of a request on a connection that the listener took, as the handler finds
    /// it.
    fn accepted(taken: &Paced) -> Accepted {
        let mut request = axum::extract::Request::new(Body::empty());
        request
            .extensions_mut()
            .insert(ConnectInfo(taken.pace.clone()));
        connection(&request).expect("the connection of the request")
    }

    /// The daemon asks the system once whose a request is where it names the program that sent it, and once
    /// more where it names nobody, as of a program that left its connection to a child under the look. A
    /// request for a page whose connection is gone at both looks is refused.
    #[test]
    fn a_request_that_nobody_is_seen_to_send_is_looked_at_twice() {
        let home = TestHome::new("looked-at-twice").expect("a home of the test");
        let started = started_reading(&home, Arc::new(ClaudeCode::observing()));
        let runtime = runtime_of_the_test();
        for (goes, status, looks) in [
            (false, StatusCode::CREATED, 1),
            (true, StatusCode::FORBIDDEN, 2),
        ] {
            let (client, taken) = runtime.block_on(async {
                let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0));
                let mut listening = Listening {
                    listener: Some(listener.await.expect("a port that the system gives")),
                    next: None,
                    bounds: Bounds::DAEMON,
                    connections: Arc::default(),
                };
                let address = listening.local_addr().expect("the address of the listener");
                let client = bound(0);
                client.connect(&address.into()).expect("the test listens");
                (client, listening.accept().await.0)
            });
            let accepted = accepted(&taken);
            let mut client = Some(client);
            if let Some(client) = client.take_if(|_| goes) {
                // It resets its end, so no row of the system names this process for it any more.
                client
                    .set_linger(Some(Duration::ZERO))
                    .expect("a linger of no time");
                drop(client);
                let gone = || held_ids(accepted.connection()).is_none();
                assert!(comes(gone), "nobody holds the end of the client");
            }
            let mut request = axum::extract::Request::builder()
                .method("POST")
                .uri("/v1/codes")
                .header("Host", format!("127.0.0.1:{}", started.port))
                .header(
                    "Authorization",
                    format!("Bearer {}", started.token.as_str()),
                )
                .body(Body::empty())
                .expect("a request of the test");
            request
                .extensions_mut()
                .insert(ConnectInfo(taken.pace.clone()));
            let (said, body) = ruled_answer(&runtime, &started, &None, ruling(), request)
                .recv_timeout(WAIT)
                .expect("the request is answered");
            assert_eq!(said, status, "the client went: {goes}: {body}");
            let looked = accepted.slot.looks.load(Ordering::SeqCst);
            assert_eq!(looked, looks, "the client went: {goes}");
            drop((client, taken));
        }
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
    }

    /// The ids of the processes that hold the client's end of `connection`, where the system names
    /// them.
    fn held_ids(connection: Connection) -> Option<Vec<u32>> {
        match holder::holders(connection) {
            Holders::Held(held) => Some(held.iter().map(|holder| holder.id).collect()),
            _ => None,
        }
    }

    /// A socket of a client bound to the port `port` of the loopback address, or to one that the
    /// system gives where it is 0.
    fn bound(port: u16) -> socket2::Socket {
        let socket = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None)
            .expect("a socket of the test");
        socket
            .bind(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)).into())
            .expect("the port is free");
        socket
    }

    /// A client that resets its end frees its port at once, and a later connection from that port
    /// has the two ends of the first, so the system names the processes of the later one. The
    /// daemon's own end of the first stands no more, so whose it is is untold (`holder.rs`, The
    /// daemon's own end).
    #[test]
    fn a_later_connection_from_the_port_of_a_reset_one_is_not_taken_for_it() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        runtime.block_on(async {
            let mut listening = Listening {
                listener: Some(
                    tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                        .await
                        .expect("a port that the system gives"),
                ),
                next: None,
                bounds: Bounds::DAEMON,
                connections: Arc::default(),
            };
            let address = listening.local_addr().expect("the address of the listener");
            let first = bound(0);
            let port = first
                .local_addr()
                .ok()
                .and_then(|end| end.as_socket())
                .expect("the end of the client")
                .port();
            first
                .connect(&address.into())
                .expect("a connection of the test");
            let (mut taken, _) = listening.accept().await;
            let accepted = accepted(&taken);
            let kept = accepted.connection();
            assert_eq!(kept.client.port(), port);
            let session = SessionId::new(
                Timestamp::from_unix_millis(1_893_484_800_000).expect("a time"),
                [1; RANDOM_BYTES],
            );
            let mine = vec![(
                session,
                crate::daemon::watch::Held::Under(
                    crate::daemon::sources::process(std::process::id()).expect("this process runs"),
                ),
            )];
            assert_eq!(
                holder::whose(&accepted, mine.clone()),
                holder::Whose::Session(session, std::process::id()),
                "the connection of this process, held as a harness"
            );
            first
                .set_linger(Some(Duration::ZERO))
                .expect("a linger of no time");
            drop(first);
            let mut byte = [0_u8; 1];
            let read = std::future::poll_fn(|cx| {
                Pin::new(&mut taken).poll_read(cx, &mut ReadBuf::new(&mut byte))
            })
            .await;
            assert_eq!(
                read.map_err(|error| error.kind()),
                Err(io::ErrorKind::ConnectionReset),
                "the daemon's end reads the reset"
            );
            let later = bound(port);
            later
                .connect(&address.into())
                .expect("a later connection from the port of the first");
            assert_eq!(
                held_ids(kept),
                Some(vec![std::process::id()]),
                "the system names the holder of the later connection, which has the two ends of the first"
            );
            assert!(
                !accepted.stands(),
                "the daemon's end of the first stands no more"
            );
            assert_eq!(
                holder::whose(&accepted, mine),
                holder::Whose::Untold(holder::Untold::Gone),
                "the holder of the later connection is not taken for that of the first"
            );
            drop(later);
            drop(taken);
        });
    }

    /// The handing ahead of an end goes on to a segment of the spool only within the budget of the
    /// end (the review of #463, L2 and L3): with its budget passed it reads no segment, and a
    /// segment whose lock a writer holds through its budget ends it. Either way it is cut and hands
    /// nothing, so that the end waits behind the hooks of the spool, and every hook stays for a
    /// pass.
    #[test]
    fn the_handing_ahead_of_an_end_reads_no_segment_past_its_budget_and_waits_for_no_writer() {
        let home = TestHome::new("segment-budget").expect("a home of the test");
        let started = started_reading(&home, Arc::new(ClaudeCode::observing()));
        spooled_at(
            &home,
            &stamp_at(1),
            &of_worker_named("SubagentStart", "s", "w1"),
        );
        let drain = drain_of(&home, &started);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let end = End {
            stamp: stamp_at(2),
            whose: Whose::Session(Some("s".to_owned())),
            budget: WAIT,
        };
        // A budget that has passed is one whose deadline was seen to pass.
        let handed = |budget: Duration, passed: bool| {
            // The deadline in an array: a future that gives a future is a mistake that clippy
            // names, and this one is meant.
            let [mut within] = runtime.block_on(async {
                let mut within = Deadline::after(budget);
                if passed {
                    (&mut within).await;
                }
                [within]
            });
            let _entered = runtime.enter();
            let mut hands = HandsAhead {
                drain: &drain,
                end: &end,
                within: &mut within,
                runtime: Some(runtime.handle().clone()),
                flying: Flying::of(&drain.flight),
                waits: Vec::new(),
            };
            spool::hand_until(home.folder(), &end.stamp, &mut hands)
                .map(|(handed, given)| (handed.cut(), given.len()))
                .map_err(|error| error.to_string())
        };
        let locks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        spool::testing::on_segment_locked(Some(Box::new({
            let locks = Arc::clone(&locks);
            move |_: &Path| {
                locks.fetch_add(1, Ordering::SeqCst);
            }
        })));
        let passed = handed(Duration::ZERO, true);
        spool::testing::on_segment_locked(None);
        assert_eq!(
            (passed, locks.load(Ordering::SeqCst)),
            (Ok((true, 0)), 0),
            "with its budget passed, the handing locks and reads no segment"
        );
        let folder = home.folder().join(spool::SPOOL).join("claude-code");
        let segment = fs::read_dir(&folder)
            .expect("the folder lists")
            .map(|file| file.expect("a file").path())
            .find(|path| {
                path.extension()
                    .is_some_and(|ending| ending == spool::SEGMENT)
            })
            .expect("the handing renamed open.log to a segment");
        let writer = spool::Handle::new(
            fs::OpenOptions::new()
                .read(true)
                .append(true)
                .open(&segment)
                .expect("a writer opens the segment"),
        );
        assert!(spool::locked(&writer, spool::Lock::Shared, true).expect("the writer locks"));
        assert_eq!(
            handed(Duration::from_millis(50), false),
            Ok((true, 0)),
            "a writer that holds a segment through the budget ends the handing"
        );
        let mark = |file: PathBuf| {
            let mut missed = drain.missed.lock().unwrap_or_else(PoisonError::into_inner);
            missed.insert(file, MISSES);
        };
        mark(segment);
        assert_eq!(
            handed(WAIT, false),
            Ok((false, 0)),
            "one that the passes marked is left to them, and waited for by nobody"
        );
        drop(writer);
        assert_eq!(
            spool::waiting(home.folder()).map(|hooks| hooks.len()).ok(),
            Some(1),
            "the hook stays for a pass"
        );
        spooled_at(&home, &stamp_at(2), &session_start("s"));
        mark(folder.join(spool::OPEN));
        spool::testing::refuse_seals(u32::MAX);
        let every_session = handed(Duration::from_millis(50), false);
        spool::testing::refuse_seals(0);
        assert_eq!(
            every_session,
            Ok((true, 0)),
            "the file that every session writes to is never passed over"
        );
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
    }

    /// A receiver of telemetry of the tests whose parts are the lines of a body: it notes each part
    /// that reaches it, and at the part `hold` counts a job of the hub in flight, as a hook that
    /// comes while the part is written, until the test lets it go.
    struct Parted {
        notes: Notes,
        flight: Arc<Flight>,
        held: Arc<Mutex<Option<HubJob>>>,
    }

    impl Receiver for Parted {
        fn harness(&self) -> &str {
            "claude-code"
        }

        fn takes(&self, _: Signal, _: &str) -> Result<(), NotReceived> {
            Ok(())
        }

        fn parts(&self, body: &[u8], _: usize) -> Vec<Vec<u8>> {
            body.split(|byte| *byte == b'\n')
                .map(<[u8]>::to_vec)
                .collect()
        }

        fn receive(&self, body: &[u8], _: &Cx<'_>) -> Result<Received, NotReceived> {
            self.notes
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(body.to_vec());
            if body == b"refuse" {
                return Err(NotReceived::Body("a part that the test refuses".to_owned()));
            }
            if body == b"hold" {
                *self.held.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some(self.flight.flying(long_ago()));
            }
            Ok(Received {
                observed: Observed::default(),
                said: Vec::new(),
                said_once: Vec::new(),
            })
        }
    }

    /// A time an hour before the clock of [`hub_over`], so that a job of the hub handed then
    /// leaves no quiet to wait for once it is answered.
    fn long_ago() -> Timestamp {
        Timestamp::from_unix_millis(1_893_456_000_000 - 3_600_000).expect("a time")
    }

    /// The hub `hub` with a keeper over its store whose queue holds `queue` jobs, and a [`Parted`]
    /// receiver of telemetry: the keeper and what stops it, the flight of the jobs of the hub, the
    /// notes of the parts that reach the receiver, and the job that its part `hold` holds.
    #[allow(
        clippy::type_complexity,
        reason = "what a test of the parts takes apart"
    )]
    fn parted(
        hub: &Arc<Mutex<Hub<MemoryStore>>>,
        queue: NonZeroUsize,
    ) -> (
        crate::daemon::keep::InMemory,
        crate::daemon::keep::InMemoryRunning,
        Arc<Flight>,
        Notes,
        Arc<Mutex<Option<HubJob>>>,
    ) {
        let (keeper, running) = hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .hand_over(|store| {
                let (keeper, running) = crate::daemon::keep::InMemory::start(store, queue)?;
                Ok((keeper.clone(), (keeper, running)))
            })
            .expect("the keeper starts");
        let flight = hub.lock().unwrap_or_else(PoisonError::into_inner).flight();
        let (notes, held) = (Notes::default(), Arc::new(Mutex::new(None)));
        hub.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .receiving(Arc::new(Parted {
                notes: Arc::clone(&notes),
                flight: Arc::clone(&flight),
                held: Arc::clone(&held),
            }));
        (keeper, running, flight, notes, held)
    }

    /// The body `body` of logs of Claude Code posted to `hub` with `token`, as the hub hands it to
    /// be taken in its parts.
    fn telemetering(
        hub: &Arc<Mutex<Hub<MemoryStore>>>,
        token: &Token,
        body: &[u8],
    ) -> Telemetering {
        let (host, bearer) = (
            format!("127.0.0.1:{PORT}"),
            format!("Bearer {}", token.as_str()),
        );
        let served = hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .serve(&Request {
                method: "POST",
                path: "/telemetry/claude-code/v1/logs",
                query: "",
                headers: &[
                    ("Host", &host),
                    ("Authorization", &bearer),
                    ("Content-Type", "application/json"),
                ],
                body,
            });
        let Served::Telemetry(telemetering) = served else {
            panic!("the hub hands the body to be taken in parts: {served:?}");
        };
        *telemetering
    }

    /// A runtime of a test of the parts, whose time is enabled.
    fn runtime_of_parts() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test")
    }

    /// A body of telemetry gives way to the jobs of the hub before each of its parts, by the pace
    /// of the parts (`served.rs`, The pace): its first part is handed only once the job of the hub
    /// that the writer holds is answered, and its second only once the job that came while the
    /// first was written is answered. The body is answered once both are kept.
    #[test]
    fn a_body_of_telemetry_gives_way_to_the_jobs_of_the_hub_before_each_part() {
        let (hub, token) = hub_over(MemoryStore::new);
        let (_, running, flight, notes, held) = parted(&hub, QUEUE_OF_JOBS);
        let noted = || notes.lock().unwrap_or_else(PoisonError::into_inner).clone();
        // A job of the hub that the writer holds, as a hook in flight.
        let aloft = flight.flying(long_ago());
        let telemetering = telemetering(&hub, &token, b"hold\nnext");
        let runtime = runtime_of_parts();
        let task = runtime.spawn(told_in_parts(Arc::clone(&hub), telemetering));
        assert!(
            comes(|| flight.watching() > 0),
            "the body gives way to the job of the hub before its first part"
        );
        assert!(
            noted().is_empty(),
            "no part is handed while the job is in flight"
        );
        drop(aloft);
        assert!(
            comes(|| noted().len() == 1 && flight.watching() > 0),
            "once the job is answered, the first part is taken, and the body gives way again to the job that came while it was written: {:?}",
            noted()
        );
        assert_eq!(
            noted(),
            [b"hold".to_vec()],
            "the second part waits for the job"
        );
        drop(held.lock().unwrap_or_else(PoisonError::into_inner).take());
        let answer = runtime
            .block_on(task)
            .expect("the task of the body ends")
            .expect("the body is answered");
        assert_eq!(
            answer.status, 200,
            "the body is answered once its parts are kept"
        );
        assert_eq!(noted(), [b"hold".to_vec(), b"next".to_vec()]);
        running.stop().expect("the keeper stops");
    }

    /// A part that is not taken ends the body with its answer, and no part after it is handed, so
    /// that the exporter is not answered `200` for a body of which a part was not written.
    #[test]
    fn a_part_that_is_not_taken_ends_the_body_with_its_answer() {
        let (hub, token) = hub_over(MemoryStore::new);
        let (_, running, _, notes, _) = parted(&hub, QUEUE_OF_JOBS);
        let telemetering = telemetering(&hub, &token, b"one\nrefuse\nthree");
        let answer = runtime_of_parts()
            .block_on(told_in_parts(Arc::clone(&hub), telemetering))
            .expect("the body is answered");
        assert_eq!(answer.status, 400, "the answer of the part not taken");
        assert_eq!(
            *notes.lock().unwrap_or_else(PoisonError::into_inner),
            [b"one".to_vec(), b"refuse".to_vec()],
            "no part after it is handed"
        );
        running.stop().expect("the keeper stops");
    }

    /// A part that the keeper does not take, as its queue is full, ends the body with the answer
    /// `503`, and no part after it is handed, so that the exporter sends the whole body again and
    /// is not answered `200` for a body of which a part was not written.
    #[test]
    fn a_part_that_a_full_queue_refuses_ends_the_body_with_503() {
        let (hub, token) = hub_over(MemoryStore::new);
        let (keeper, running, flight, notes, held) = parted(&hub, NonZeroUsize::MIN);
        let noted = || notes.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let telemetering = telemetering(&hub, &token, b"hold\nnext\nthree");
        let runtime = runtime_of_parts();
        let task = runtime.spawn(told_in_parts(Arc::clone(&hub), telemetering));
        assert!(
            comes(|| noted().len() == 1 && flight.watching() > 0),
            "the first part is taken, and the body gives way before its second: {:?}",
            noted()
        );
        // A job holds the thread of the keeper, and another fills its queue of one.
        let (began, beginning) = mpsc::channel::<()>();
        let (release, released) = mpsc::channel::<()>();
        keeper
            .try_run(
                move |_| {
                    let _ = began.send(());
                    let _ = released.recv_timeout(WAIT);
                    Ok(())
                },
                |_: Result<(), StoreError>| {},
            )
            .expect("the keeper takes the job that holds it");
        beginning
            .recv_timeout(WAIT)
            .expect("the keeper runs the job that holds it");
        keeper
            .try_run(|_| Ok(()), |_: Result<(), StoreError>| {})
            .expect("the second job waits in the queue of one");
        drop(held.lock().unwrap_or_else(PoisonError::into_inner).take());
        let answer = runtime
            .block_on(task)
            .expect("the task of the body ends")
            .expect("the body is answered");
        assert_eq!(
            answer.status, 503,
            "the answer of the part that the keeper did not take"
        );
        assert_eq!(noted(), [b"hold".to_vec()], "no part after it is handed");
        drop(release);
        running.stop().expect("the keeper stops");
    }

    /// Once the stop of the daemon begins ([`stop_begins`]), a body of telemetry gives way no
    /// more: the parts that are left are handed while a job of the hub is still in flight, and the
    /// body is answered within the grace of the stop, not once its bound of giving way passed.
    #[test]
    fn a_body_of_telemetry_gives_way_no_more_once_the_daemon_stops() {
        let (hub, token) = hub_over(MemoryStore::new);
        let (_, running, flight, notes, _) = parted(&hub, QUEUE_OF_JOBS);
        let noted = || notes.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let ending = hub.lock().unwrap_or_else(PoisonError::into_inner).ending();
        // A job of the hub that the writer holds, as a hook in flight, through the stop.
        let aloft = flight.flying(long_ago());
        let telemetering = telemetering(&hub, &token, b"one\ntwo");
        let runtime = runtime_of_parts();
        let task = runtime.spawn(told_in_parts(Arc::clone(&hub), telemetering));
        assert!(
            comes(|| flight.watching() > 0),
            "the body gives way to the job of the hub before its first part"
        );
        assert!(noted().is_empty(), "no part is handed before the stop");
        stop_begins(&ending, &flight);
        // Half the bound of giving way, which only a body that still gives way reaches.
        let answered = runtime.block_on(async {
            tokio::select! {
                answered = task => Some(answered),
                () = Deadline::after(GIVES_WAY_MOST / 2) => None,
            }
        });
        let answer = answered
            .expect("the body is answered before its bound of giving way passed")
            .expect("the task of the body ends")
            .expect("the body is answered");
        assert_eq!(
            answer.status, 200,
            "the body is answered once its parts are kept"
        );
        assert_eq!(noted(), [b"one".to_vec(), b"two".to_vec()]);
        drop(aloft);
        running.stop().expect("the keeper stops");
    }

    /// The stop of the serving begins the stop of the parts ([`stop_begins`]), which wakes a body
    /// of telemetry that gives way: a body posted while a job of the hub is in flight, which it
    /// waits for, is handed in its parts once the daemon is asked to stop, while that job is still
    /// in flight, and answered within the grace of the stop. A stop that only ended the live
    /// streams would leave the body asleep past the grace, which is shorter than its bound of
    /// giving way, and the daemon would end with the body unanswered.
    #[test]
    fn the_stop_of_the_serving_wakes_a_body_of_telemetry_that_gives_way() {
        assert!(
            Bounds::DAEMON.grace < GIVES_WAY_MOST,
            "only a body that the stop woke is answered within the grace"
        );
        let home = TestHome::new("stop-wakes-a-body").expect("a home of the test");
        let started = started(&home);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let port = started.port;
        let (flight, notes) = {
            let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
            let flight = hub.flight();
            let notes = Notes::default();
            hub.receiving(Arc::new(Parted {
                notes: Arc::clone(&notes),
                flight: Arc::clone(&flight),
                held: Arc::default(),
            }));
            (flight, notes)
        };
        let noted = || notes.lock().unwrap_or_else(PoisonError::into_inner).clone();
        // A job of the hub that the writer holds, as a hook in flight, through the stop.
        let aloft = flight.flying(long_ago());
        let (stop, served) = serving(started);
        let token = file.token.as_str().to_owned();
        let posting = thread::spawn(move || {
            let mut stream = connected(port);
            stream.set_write_timeout(Some(WAIT)).expect("a timeout");
            let body = b"one\ntwo";
            stream
                .write_all(
                    format!(
                        "POST /telemetry/claude-code/v1/logs HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                        body.len()
                    )
                    .as_bytes(),
                )
                .and_then(|()| stream.write_all(body))
                .expect("the body is written");
            read_answer(&next_answer(&stream)).map(|answered| answered.status)
        });
        assert!(
            comes(|| flight.watching() > 0),
            "the body gives way to the job of the hub before its first part"
        );
        assert!(noted().is_empty(), "no part is handed before the stop");
        let _ = stop.send(());
        let status = posting.join().ok().flatten();
        assert_eq!(
            status,
            Some(200),
            "the body is answered once its parts are kept, within the grace of the stop"
        );
        assert_eq!(noted(), [b"one".to_vec(), b"two".to_vec()]);
        served
            .recv_timeout(WAIT)
            .expect("the serving ends")
            .expect("the serving ends well");
        drop(aloft);
    }
}
