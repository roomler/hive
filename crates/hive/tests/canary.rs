//! The canary suite of the vault (decision T180 (2), ticket #29): values planted in the vault of
//! a node reach a session's shell, and appear in nothing that Hive stores, logs or sends, also
//! after a forced crash of the daemon in the middle of a session.
//!
//! The program `hive` of this build serves as the daemon of a home of the test, whose vault keeps
//! its values in its encrypted file (`vault.toml` names no store of the system), so that no test
//! touches a store of the system. `hive secrets add` stores two canary values of the test kit
//! (`hive_testkit::canary`). Two sessions of the fake harness then play the case `allowed-by-hook`
//! of Claude Code (`hive_testkit::fake::claude::case`): a prompt, one call of `Bash` that a hook
//! allows, and the end of the session. Each is played as the program of the fake plays a case
//! (`fake/claude/play.rs`), in this process: every point runs the hooks of a settings file that
//! `hive setup claude` would write for the home, which run `hive hook claude-code` as the harness
//! runs a command hook, and every point writes the lines of the transcript of the session into a
//! folder that the daemon's importer of transcripts follows. What the call prints is planted
//! where the harness puts the output of a call: the answer of `PostToolUse`, the batch of the
//! call and the lines of the transcript.
//!
//! - **The session with a grant.** The test makes a grant to the helper for the session, as the
//!   launcher of B32 will, and the token stands in the environment of the session alone. Its
//!   call runs `hive secrets helper` with that environment, as the agent's own shell can (the
//!   vault page, How a secret is delivered), and the value that the helper prints is the output
//!   of the call. The daemon is killed hard while the call runs, before its `PostToolUse`
//!   reaches it: the rest of the session's hooks go to the spool, and a daemon started again on
//!   the same home takes them from there.
//! - **The session without a grant.** No token stands in its environment, and the helper gives
//!   it nothing. The second value reaches it another way: the person pastes it into the prompt,
//!   and the call prints the `.env` file of its workspace, which holds it.
//!
//! The person turned the setting steer on while the first daemon ran, so the second one serves the
//! inbox. A file of the home declares two standing rules, one that answers and one that asks, and each
//! holds a value in a pattern, as a person writes who copies a command. The surfaces of the inbox, of
//! its rules and of its items are asked with that, on the API and with `hive steer rules` and
//! `hive answer`. The rule file is the person's own, and the one file of the home that holds a value.
//!
//! The telemetry of the second session is posted as Claude Code posts it with the text of its
//! prompts logged, so the receiver of telemetry is given the value as well. The export of
//! telemetry runs to a collector of the test on the loopback address.
//!
//! The workspace becomes a repository whose instruction file holds a value (`Place::repository`). The optimizer
//! reads that file and proposes a change of it, so its events, the routes of the proposals and
//! `hive proposals` are searched as well.
//!
//! The daemon keeps the input of a hook that ended a turn until its session ends (`ends.rs`), and
//! says of some words of a sender that it does not know them (`skips.rs`). So the last words of the
//! model in the second session hold its value, and the record of the ends is searched while that
//! session stands. The value then comes as the name of a point of a hook, as the name of an event
//! and the `query_source` of a request of telemetry, and as a parameter that a route refuses and
//! quotes back to its own sender, which is the one answer that is not searched.
//!
//! Whatever gives an answer out of what Hive keeps is asked at the end, by the two tables that name
//! it, so that a new one is searched or the suite fails:
//!
//! - **Every route that reads** (`ROUTES` of `hive-api`), with the ids of the suite's own runs,
//!   agents, sessions, items, events and handles, head and body. The live stream is read from the
//!   first event on, and stays open while one more session puts its value into a call that it asks the
//!   person for, into the words of a task of its list and into its status line. A route that the
//!   daemon may not serve yet stands in [`UNSERVED`] with its reason, and is searched as the others
//!   are once it is served. A list without an item shows nothing of a leak, so each holds one, or
//!   stands in [`EMPTY`] with its reason. The home names an account for that.
//! - **Every command of `hive` that reads** (`COMMANDS` of `cli/mod.rs`), its two outputs, and again
//!   with `--json` where it has that. A look reads, and is run as it is. [`FORMS`] says of each form of
//!   every other command what it is run with, or why it is not: it writes, starts a daemon, or draws
//!   on a terminal. A row may stand there before its command does. The archives of
//!   the tools that Hive replaces are planted for the commands that read them ([`Place::archives`]).
//!   What the hooks of the sessions print is read from the files in which the harness writes how each
//!   of its hooks ended.
//! - **The conversation of every session.** The daemon reads it from the harness's own file, where the
//!   values stand in plain. Its page, its live stream from the first line on and `hive transcript`
//!   hold the handle in the place of the value. Where the vault does not open, each says so and gives
//!   no word of the conversation. The title of a session stands in the same file, one that the harness
//!   made and one that the session was given. Each holds a value, and the route that gives them is
//!   asked here, once the daemon serves it.
//!
//! The daemons and the commands of the suite are given a user's folder of the test ([`shield`]), and
//! the commands no program of the machine, so that neither reads what the person who runs the suite
//! has.
//!
//! A value that was cut is found as well, from its marker and eight characters on
//! (`Canary::search`).
//!
//! Two shorter tests hold what a daemon leaves behind that ends while it holds a value itself:
//!
//! - **A kill while it takes a value.** Hooks of a call whose output is the value come to the
//!   daemon on several connections, one after the other, and one more hook stands on a connection
//!   of its own with its last byte unsent ([`Held`]). It is longer than the system keeps of a
//!   connection that nobody reads, which the test first shows of the system that it runs on, so the
//!   daemon holds what it read of it. The daemon is killed among them. No file of the home holds
//!   the value at the kill, the spool among them, since no shim ran, nor after a daemon started
//!   again on the same home.
//! - **A panic of a thread that holds a value.** A process of this binary serves as `hive daemon`
//!   does, through the same function (`listen.rs`, `run`), reads the value through the vault, and
//!   two of its threads panic with it: one whose message shows what it holds, and one that expects
//!   a result that gives the value back. The report names both panics, each with its backtrace, and
//!   holds no value.
//!
//! A dump of the memory of a crashed process is the system's own to make: neither test makes one,
//! and UTF-16, in which such a dump may hold a text, is not among the forms that the search knows.
//!
//! So nothing that the suite searches holds either value or the token of the grant, in any form
//! that the kit searches (`Canary::search`): no file of the home and no name of one, once the
//! daemon is killed and once it stopped (the store, the log, every event in it, the spool, the
//! import's progress, the vault's own files, the logs of the home), no file of the user's folder,
//! no answer of the API to a request that reads, no line of the standard error of either daemon
//! (where a panic would be reported, which is the crash report of the daemon), no output of a
//! command or a hook, and no post of the export. While no daemon runs, the hooks of the session
//! wait in the spool as the harness gave them (`spool.rs`, The appended file), so the search at the
//! crash leaves the spool out, and the search after the drain does not. That window is accepted
//! (decision T191): what the spool keeps, and what its drain sets aside, is readable by its owner
//! alone on the three systems, which the suite holds by the judge of the vault (`vault/files.rs`).
//! The suite also holds that the values reached what it searches: the transcripts of the harness hold
//! them, the spool held the hooks, the log holds the end of each call, and the answer of the receiver
//! of telemetry was a success.
//!
//! Two more tests hold single doors of the sanitizer (`docs/concepts/sanitizer.md`) with values that
//! JSON writes with an escape: one with a quotation mark, one with a backslash and one with a letter
//! past ASCII.
//!
//! - **The names in events.** An event holds names that a harness gives, and a name can be a value:
//!   the folder of a session, its model, the type of a worker, a tool of an MCP server, a skill, a
//!   slash command and the error of a turn, from a hook, the folder and the model from the status
//!   line, the model from telemetry, and the model again from a transcript of a session of its own,
//!   of which the import reads the requests. The log holds the handle in the place of each.
//! - **The hook that the spool sets aside** holds the handle as well.
//!
//! No test calls a model or a network, and the values and the token are invented. No assertion
//! prints a value or a token: a place is named by its file, and a found value by its number and
//! its form, and the output of a command or a daemon and the target of a request that an assertion
//! shows have every value and the token put out of sight. The token is searched in every form of the
//! values, whole or cut.
//!
//! # What the suite does not hold
//!
//! - **What is asked in another way**: a path of the daemon outside `/v1`, the answer to a request
//!   that writes, but for those that the suite sends itself, and an answer that says what is wrong
//!   with a request.
//! - **What a search of bytes does not see**: a text in UTF-16, the rows that the store compresses
//!   once their run is folded, and the arguments and the environment of a process that Hive starts.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, BufRead as _, BufReader, Read as _, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hive::cli::words::{Command as Form, Kind, Run as Runs, Value as Takes};
use hive::cli::{COMMANDS, detect, secrets};
use hive::daemon::ends::FOLDER as ENDS;
use hive::daemon::home::{HOME_VAR, others_may_write, read_api_file};
use hive::daemon::hub::HOOK_MOST;
use hive::daemon::kept::listen_on;
use hive::daemon::listen::{self, Config};
use hive::daemon::paths::STEER_ON;
use hive::daemon::sources::{SystemClock, SystemEntropy, pause};
use hive::daemon::spool::waiting;
use hive::daemon::taken::TAKEN;
use hive::vault::By;
use hive::vault::files::HomeFiles;
use hive_api::contract::resource::Resource;
use hive_api::contract::routes::{Answer, Method, ROUTES};
use hive_claude::setup::{Entries, Form as Written, plan};
use hive_core::handle::Handle;
use hive_core::id::{AgentId, ProjectId, RunId, SessionId};
use hive_core::time::Timestamp;
use hive_testkit::canary::{Canary, Found, forms_of};
use hive_testkit::fake::claude::case::{Beat, Case, Run, Start, transcript_in};
use hive_testkit::fake::claude::hooks::{Hooks, Log};
use hive_testkit::fake::claude::settings::Settings;
use hive_testkit::fake::claude::transcript::Transcripts;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use hive_vault::backends::Secret;
use hive_vault::folder::Files as _;
use hive_vault::scope::{Line, Step, Tree, UseOf};
use serde_json::{Value, json};
use socket2::SockRef;

/// The bound of each wait of the suite: a start or a stop of the daemon, the drain of the spool,
/// the export of the runs. A start of a debug build takes seconds on a loaded runner; only a
/// failure reaches the bound.
const WAIT: Duration = Duration::from_secs(90);

/// The pause between two looks at what a wait waits for.
const TICK: Duration = Duration::from_millis(50);

/// The handle of the value that the session with a grant reads through the helper.
const GRANTED: &str = "vault:acme/reports-db";

/// The handle of the value that reaches the session without a grant another way.
const PASTED: &str = "vault:acme/tracker-api";

/// The handles of the values of [`Canary::escaped`], in their order.
const ESCAPED: [&str; 3] = [
    "vault:acme/quoted",
    "vault:acme/slashed",
    "vault:acme/accented",
];

/// The kinds of the events that hold a name which a harness gives.
const NAMED: [&str; 9] = [
    "agent.started",
    "model_request.failed",
    "permission.decided",
    "session.reported",
    "session.status_read",
    "skill.loaded",
    "tool.called",
    "tool.finished",
    "workspace.recorded",
];

/// The counts that a request of telemetry names for its event to be written.
const TOKENS: [&str; 4] = [
    "input_tokens",
    "output_tokens",
    "cache_read_tokens",
    "cache_creation_tokens",
];

/// The variable of the token of a grant, which the launcher puts into a session's environment.
const GRANT_VAR: &str = "HIVE_VAULT_GRANT";

/// The harness's ids of the two sessions.
const WITH_GRANT: &str = "019af463-8f9b-7005-8203-0a0b0c0d0e01";
const WITHOUT_GRANT: &str = "019af463-8f9b-7005-8203-0a0b0c0d0e02";

/// The harness's id of a session that runs after the telemetry is posted, with no value.
const AFTER_TELEMETRY: &str = "019af463-8f9b-7005-8203-0a0b0c0d0e03";

/// The harness's id of the session that starts in the workspace once it is a repository, with no value.
const IN_A_REPOSITORY: &str = "019af463-8f9b-7005-8203-0a0b0c0d0e05";

/// The harness's id of the session that asks the person for a call that holds a value.
const ASKS: &str = "019af463-8f9b-7005-8203-0a0b0c0d0e04";

/// What the call of [`ASKS`] writes, as its case gives it.
const CASE_NOTE: &str = "A note on the orders.";

/// The routes that read and that the daemon may not serve yet, by their ids, each with the reason. One
/// that it serves is searched as every other route is.
const UNSERVED: &[(&str, &str)] = &[
    (
        "titles.list",
        "the daemon of this build reads no title of a session",
    ),
    (
        "project-moves.list",
        "the daemon of this build keeps no place of a project",
    ),
    (
        "rotations.get",
        "the daemon of this build says nothing of a rotation",
    ),
    (
        "caps.list",
        "the daemon of this build lists no cap that stands",
    ),
    (
        "templates.list",
        "the daemon of this build carries no template out",
    ),
    (
        "kept-tasks.words",
        "the daemon of this build keeps no task of its own",
    ),
    (
        "unknown-events.list",
        "the daemon of this build lists no lost event",
    ),
];

/// The routes whose list may hold no item, by their ids, each with the reason. Every other list that
/// is served holds one, but for those of [`UNSERVED`].
const EMPTY: &[(&str, &str)] = &[(
    "findings.list",
    "the daemon of this build runs no pass of the analyser",
)];

/// What the suite does with one form of a command of `hive`.
enum Asks {
    /// It reads: it is run with each of these lines, in which `{run}` stands for each run of the
    /// suite in turn, and so on ([`Ids`]).
    With(&'static [&'static str]),
    /// It reads what this resource gives: it is run as [`Asks::With`] says once the daemon serves that.
    Once(Resource, &'static [&'static str]),
    /// It is not run, for this reason.
    Left(&'static str),
}

/// The forms of the commands of `hive` ([`forms`]), and what the suite does with each. A look that needs
/// no word stands here only where more than its name is run.
const FORMS: &[(&str, Asks)] = &[
    ("tree", Asks::With(&["tree {run}", "tree {run} --mermaid"])),
    ("why", Asks::With(&["why {session}"])),
    (
        "cost",
        Asks::With(&[
            "cost",
            "cost --by project,run,agent,session,tier,role,account,node,model,harness,day",
        ]),
    ),
    // With `--follow` it does not end: [`Place::followed`].
    ("events", Asks::With(&["events --limit 1000"])),
    ("secrets [list]", Asks::With(&["secrets", "secrets list"])),
    ("secrets add", Asks::Left(WRITES_THE_VAULT)),
    ("secrets rotated", Asks::Left(WRITES_THE_VAULT)),
    ("secrets scope", Asks::Left(WRITES_THE_VAULT)),
    ("secrets remove", Asks::Left(WRITES_THE_VAULT)),
    ("secrets check", Asks::With(&["secrets check"])),
    (
        "secrets helper",
        Asks::Left("it gives a session with a grant the value, which the suite holds by itself"),
    ),
    (
        "steer launch",
        Asks::Left("it starts a session of a harness"),
    ),
    ("steer prompt", Asks::Left("it gives a session a prompt")),
    (
        "steer on",
        Asks::Left("it turns the setting steer, and asks for the person"),
    ),
    ("steer off", Asks::Left("it turns the setting steer")),
    ("steer stop", Asks::Left("it stops a session")),
    ("steer pause", Asks::Left("it interrupts a turn")),
    // With a session it asks the person at a terminal, and without one it lists.
    ("steer over", Asks::With(&["steer over"])),
    ("steer budget", Asks::With(&["steer budget"])),
    (
        "steer budget set",
        Asks::Left("it sets a cap on what may be spent"),
    ),
    ("steer budget remove", Asks::Left("it takes a cap away")),
    // With `--confirm` it writes, so that is not run.
    ("steer rules", Asks::Once(Resource::Inbox, &["steer rules"])),
    (
        "project moves",
        Asks::Once(Resource::ProjectMoves, &["project moves"]),
    ),
    (
        "proposals look",
        Asks::Left("it asks git, and no command of the suite finds a program"),
    ),
    (
        "proposals list",
        Asks::With(&["proposals list", "proposals list --all"]),
    ),
    ("proposals show", Asks::With(&["proposals show {proposal}"])),
    ("proposals sets", Asks::With(&["proposals sets"])),
    (
        "proposals accept",
        Asks::Left("it makes a commit, once the person says so"),
    ),
    (
        "proposals reject",
        Asks::Left("it records what the person says"),
    ),
    ("answer", Asks::Once(Resource::Inbox, &["answer {item}"])),
    (
        "rotate",
        Asks::Left("it gives the work of an agent to its next session"),
    ),
    (
        "transcript",
        Asks::Left("the suite runs it beside the routes of the conversation"),
    ),
    (
        "daemon",
        Asks::Left("it is the daemon, whose errors the suite searches"),
    ),
    ("daemon start", Asks::Left("it starts a daemon")),
    ("daemon stop", Asks::Left("it stops the daemon")),
    ("daemon restart", Asks::Left("it starts a daemon")),
    ("daemon status", Asks::With(&["daemon status"])),
    (
        "daemon install",
        Asks::Left("it writes the entries of the start at logon"),
    ),
    (
        "daemon uninstall",
        Asks::Left("it writes the entries of the start at logon"),
    ),
    (
        "tui",
        Asks::Left("it draws on a terminal what the routes give, which the suite searches"),
    ),
    ("open", Asks::With(&["open --print"])),
    (
        "router report",
        Asks::With(&[
            "router report",
            "router report --by rule",
            "router report --by role",
            "router report --by project",
            "router report --by session",
        ]),
    ),
    ("detect <run>", Asks::With(&["detect {run} --all"])),
    ("detect rate", Asks::Left("it writes a rating")),
    ("detect ratings", Asks::With(&["detect ratings"])),
    ("jobs run", Asks::Left("it starts a job of the daemon")),
    (
        "project show",
        Asks::Left("it prints what the project files say, and no file holds a value of the vault"),
    ),
    ("rules", Asks::With(&["rules"])),
    ("sanitize", Asks::With(&["sanitize {brief}"])),
    ("check", Asks::With(&["check"])),
    ("db check", Asks::With(&["db check"])),
    // With no terminal it lists the lost events and asks nothing.
    ("db accept", Asks::With(&["db accept"])),
    (
        "db backup",
        Asks::Left("it writes a copy of the store, which the suite searches in the home"),
    ),
    (
        "import transcripts",
        Asks::With(&["import transcripts {projects} --no-wait"]),
    ),
    ("import check", Asks::With(&["import check {projects}"])),
    (
        "import archive handoffs",
        Asks::With(&["import archive handoffs {handoffs}"]),
    ),
    (
        "import archive coordinator",
        Asks::With(&["import archive coordinator {coordinator}"]),
    ),
    (
        "import archive registry",
        Asks::With(&["import archive registry {registry}"]),
    ),
    ("completions bash", Asks::With(&["completions bash"])),
    ("completions zsh", Asks::With(&["completions zsh"])),
    ("completions fish", Asks::With(&["completions fish"])),
    (
        "completions powershell",
        Asks::With(&["completions powershell"]),
    ),
    (
        "hook",
        Asks::Left("the sessions run it, and the suite searches what the harness writes of each"),
    ),
    (
        "statusline",
        Asks::Left("the suite runs it with a reading of a session that stands"),
    ),
    ("setup", Asks::Left(WRITES_THE_SETTINGS)),
    ("setup claude", Asks::Left(WRITES_THE_SETTINGS)),
    (
        "selftest",
        Asks::Left("it sets up a whole Hive and starts its daemon"),
    ),
    (
        "telemetry headers",
        Asks::With(&["telemetry headers --port {port}"]),
    ),
    ("doctor", Asks::With(&["doctor"])),
];

/// The accounts of the home of the suite.
const ACCOUNTS: &str = "[[account]]
id = \"019af463-8f9b-7001-8203-0a0b0c0d0e01\"
name = \"shop-subscription\"
provider = \"anthropic\"
kind = \"subscription\"
";

const WRITES_THE_VAULT: &str =
    "it writes the vault, and the suite searches what the two adds print";
const WRITES_THE_SETTINGS: &str = "it writes the settings of the person";

/// The command and the output of the call of the case, as the case gives them.
const CASE_COMMAND: &str = "cargo test";
const CASE_OUTPUT: &str = "test result: ok";

/// The last words of the model in the case.
const CASE_LAST: &str = "Done.";

/// The prompt of the case.
const CASE_PROMPT: &str = "Run the tests of the shop.";

/// The most bytes of the hook that is begun ([`Held`]) that the test sends at once, and that the
/// system keeps on the side of the test. Windows takes one write of any length on a connection
/// that nobody reads, and macOS lets the buffer of a sender grow to half of [`HOOK_MOST`].
const PIECE: usize = 64 * 1024;

/// How long a connection that nobody reads takes nothing before the test holds that it is full.
const FULL: Duration = Duration::from_secs(1);

/// The thread of [`the_child_that_panics`] that panics last.
const LAST: &str = "last";

/// The variable that tells [`the_child_that_panics`] that it is the child.
const PANICS_VAR: &str = "HIVE_CANARY_PANICS";

/// A harness that no adapter of this build reads, as one whose adapter a later build left out:
/// the daemon answers its hooks `404`, and the drain of the spool sets each aside in the folder
/// of the unread (`spool.rs`, The drain).
const RETIRED: &str = "retired-harness";

/// The binary under test.
fn hive() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_hive"))
}

/// Gives `command` a user's folder of the test under `root`, and no profile of a harness, so that it
/// reads nothing that the person who runs the suite has.
fn shield(command: &mut Command, root: &Path) {
    let user = root.join("user");
    command
        .env("HOME", &user)
        .env("USERPROFILE", &user)
        .env_remove("CLAUDE_CONFIG_DIR");
}

/// The folders of the suite, in one folder of the kit that goes with the test.
struct Place {
    _made: Home,
    root: PathBuf,
    /// The home of Hive.
    home: PathBuf,
    /// The folder of the transcripts that the importer follows.
    projects: PathBuf,
    /// The workspace of the sessions.
    work: PathBuf,
}

impl Place {
    fn new() -> Self {
        let made = Home::new("canary").unwrap_or_else(|why| panic!("a folder of the test: {why}"));
        let root = made.folder().to_path_buf();
        let home = root.join("home");
        let projects = root.join("projects");
        let work = root.join("work").join("shop");
        for folder in [
            &home,
            &projects,
            &work,
            &root.join("user"),
            &root.join("no-programs"),
        ] {
            fs::create_dir_all(folder).unwrap_or_else(|why| panic!("a folder is made: {why}"));
        }
        // No store of the system: every value goes into the encrypted file of the vault.
        // The account is the item of the list of the accounts.
        for (file, text) in [
            (home.join("vault.toml"), "system = \"none\"\n"),
            (home.join("accounts.toml"), ACCOUNTS),
        ] {
            fs::write(&file, text)
                .unwrap_or_else(|why| panic!("{} is written: {why}", file.display()));
        }
        Self {
            _made: made,
            root,
            home,
            projects,
            work,
        }
    }

    /// The folder of the archive `kind` of a tool that Hive replaces.
    fn archive(&self, kind: &str) -> PathBuf {
        self.root.join("archives").join(kind)
    }

    /// Writes a small archive of each kind that `hive import archive` reads, with `value` in the text
    /// of a document, in the name of a file, in the command line of a session and as an entry that has
    /// not the form of its archive, which the error of a reader of JSON quotes.
    fn archives(&self, value: &str) {
        let key = format!("# The till\nSession `{WITH_GRANT}`\n\n## Goal\nThe key is {value}.\n");
        let state = json!({
            "hub": { "sessionId": WITH_GRANT },
            "workers": [{ "id": "W-1", "generations": [{ "n": 1, "sessionId": WITHOUT_GRANT }] }],
        });
        let entry = json!({
            "session_id": WITHOUT_GRANT,
            "source": "resume",
            "continues": WITH_GRANT,
            "claude_cmdline": format!("claude --key {value}"),
        });
        let torn = json!(value);
        for (kind, file, text) in [
            ("handoffs", "shop/2026-03-01-1015-till.md".to_owned(), &key),
            ("handoffs", format!("shop/2026-03-02-0900-{value}.md"), &key),
            (
                "coordinator",
                "shop/state.json".to_owned(),
                &state.to_string(),
            ),
            ("coordinator", "shop/workers/W-1/brief.md".to_owned(), &key),
            (
                "coordinator",
                format!("shop/workers/W-1/mailbox/{value}.md"),
                &key,
            ),
            (
                "registry",
                format!("{WITHOUT_GRANT}.json"),
                &entry.to_string(),
            ),
            (
                "registry",
                format!("{AFTER_TELEMETRY}.json"),
                &torn.to_string(),
            ),
        ] {
            let path = self.archive(kind).join(file);
            let folder = path.parent().expect("a file of an archive has a folder");
            fs::create_dir_all(folder).unwrap_or_else(|why| panic!("a folder is made: {why}"));
            // The path may hold the value, so no failure shows it.
            fs::write(&path, text).unwrap_or_else(|why| panic!("a file of {kind}: {why}"));
        }
    }

    /// Makes the workspace a repository whose instruction file names a file that was renamed, for the pass of the
    /// optimizer. It holds `value` as well, too far from that line for a diff to show it, and so does a line
    /// that names another renamed file, of which nothing is proposed.
    fn repository(&self, value: &str) {
        let write = |path: &str, text: &str| {
            let path = self.work.join(path);
            fs::create_dir_all(path.parent().expect("a folder"))
                .unwrap_or_else(|why| panic!("a folder is made: {why}"));
            fs::write(path, text).unwrap_or_else(|why| panic!("a file of the workspace: {why}"));
        };
        let git = |words: &[&str]| {
            let mut git = Command::new("git");
            shield(&mut git, &self.root);
            for (name, _) in std::env::vars_os() {
                if name.to_string_lossy().to_uppercase().starts_with("GIT_") {
                    git.env_remove(name);
                }
            }
            let ran = git.args(words).current_dir(&self.work).output();
            let ran = ran.unwrap_or_else(|why| panic!("git starts: {why}"));
            assert!(ran.status.success(), "git {}", words[0]);
        };
        write(
            ".hive/project.toml",
            "id = \"019af463-8f9b-7001-8203-0a0b0c0d0e0f\"\nname = \"shop\"\n",
        );
        write("src/list.rs", "pub fn sort() {}\n");
        write("src/till.rs", "pub fn open() {}\n");
        let more = "- Say what you ran.\n- Say what you left.\n- Ask before you push.\n- Test before you ask.\n";
        write(
            "AGENTS.md",
            &format!(
                "# Shop\n\n- Read `src/list.rs` before you sort the items.\n{more}- The key of the till is {value}.\n- Read `src/till.rs` before you open the till.\n"
            ),
        );
        git(&["init", "-q", "-b", "main"]);
        // The repository says who makes its commits: nothing is proposed that git could not commit.
        git(&["config", "user.name", "Ada"]);
        git(&["config", "user.email", "ada@example.com"]);
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "The shop"]);
        git(&["mv", "src/list.rs", "src/items.rs"]);
        git(&["mv", "src/till.rs", "src/drawer.rs"]);
        git(&["commit", "-q", "-m", "Other names"]);
    }

    /// The folder of the configuration of the harness for the session `id`.
    fn profile(&self, id: &str) -> PathBuf {
        self.root.join(format!("profile-{id}"))
    }

    /// `hive <words>` in the home of the place, with `input` on its standard input and the
    /// variables of `env` beside those of the test, but no token of a grant unless `env` names
    /// one.
    fn run(&self, words: &[&str], input: &[u8], env: &[(&str, &str)]) -> Output {
        let mut command = self.command(words);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (name, value) in env {
            command.env(name, value);
        }
        let mut child = command
            .spawn()
            .unwrap_or_else(|why| panic!("the binary runs: {why}"));
        let mut stdin = child.stdin.take().expect("the input is piped");
        // A command that ends before it reads closes the pipe, and the write then fails.
        let _ = stdin.write_all(input);
        drop(stdin);
        child
            .wait_with_output()
            .unwrap_or_else(|why| panic!("the binary ends: {why}"))
    }

    /// `hive <words>` in the home of the place and in its workspace, shielded ([`shield`]), with no
    /// program of the machine on its path and no token of a grant.
    fn command(&self, words: &[&str]) -> Command {
        let mut command = Command::new(hive());
        shield(&mut command, &self.root);
        command
            .args(words)
            .current_dir(&self.work)
            .env("PATH", self.root.join("no-programs"))
            .env(HOME_VAR, &self.home)
            .env_remove(GRANT_VAR);
        command
    }

    /// The two outputs of `hive <words>`, a command that goes on until it is stopped, once its
    /// standard output holds `lines` lines: the test then ends the one process that it started.
    fn followed(&self, words: &[&str], lines: usize) -> (Vec<u8>, Vec<u8>) {
        let [output, errors] = ["followed.out", "followed.err"].map(|name| self.root.join(name));
        let file = |path: &Path| {
            File::create(path).unwrap_or_else(|why| panic!("{}: {why}", path.display()))
        };
        let mut child = self
            .command(words)
            .stdin(Stdio::null())
            .stdout(file(&output))
            .stderr(file(&errors))
            .spawn()
            .unwrap_or_else(|why| panic!("the binary runs: {why}"));
        let read = |path: &Path| fs::read(path).unwrap_or_default();
        let deadline = Deadline::after(WAIT);
        let (printed, came) = loop {
            let printed = read(&output);
            let came = printed.iter().filter(|byte| **byte == b'\n').count();
            let goes_on = matches!(child.try_wait(), Ok(None));
            if came >= lines || !goes_on || deadline.passed() {
                break (printed, came);
            }
            pause(TICK);
        };
        let _ = child.kill();
        let _ = child.wait();
        assert!(
            came >= lines,
            "hive {words:?} printed {came} of {lines} lines within {WAIT:?}; its standard error:\n{}",
            shown(&read(&errors))
        );
        (printed, read(&errors))
    }
}

/// A daemon of the binary on the home of a place, which the test may kill.
struct Running {
    child: Child,
    /// The file of its standard error.
    errors: PathBuf,
}

impl Running {
    /// Starts `hive daemon --until-stdin-ends` on the home of `place`, its standard error to the
    /// file `errors` of the place, and waits until it serves: until `api.json` of the home reads
    /// and names a token other than `before`, which a daemon killed before it left there.
    fn start(place: &Place, name: &str, before: Option<&str>) -> Self {
        let mut daemon = Command::new(hive());
        daemon
            .args(["daemon", "--until-stdin-ends"])
            .stdout(Stdio::null());
        Self::served(daemon, place, name, before)
    }

    /// Starts `daemon`, a command that serves on the home of `place` until its standard input
    /// ends, as [`Running::start`] starts the binary.
    fn served(mut daemon: Command, place: &Place, name: &str, before: Option<&str>) -> Self {
        let errors = place.root.join(name);
        let err = File::create(&errors).unwrap_or_else(|why| panic!("{name} is made: {why}"));
        shield(&mut daemon, &place.root);
        let child = daemon
            .env(HOME_VAR, &place.home)
            .env_remove(GRANT_VAR)
            .stdin(Stdio::piped())
            .stderr(err)
            .spawn()
            .unwrap_or_else(|why| panic!("the daemon starts: {why}"));
        let mut running = Self { child, errors };
        let deadline = Deadline::after(WAIT);
        loop {
            if let Ok(api) = read_api_file(&place.home)
                && Some(api.token.as_str()) != before
            {
                return running;
            }
            if let Ok(Some(status)) = running.child.try_wait() {
                panic!(
                    "the daemon ended with {status} before it served; its standard error:\n{}",
                    shown(running.said().as_bytes())
                );
            }
            assert!(
                !deadline.passed(),
                "the daemon did not serve within {WAIT:?}"
            );
            pause(TICK);
        }
    }

    /// What it wrote on its standard error.
    fn said(&self) -> String {
        fs::read_to_string(&self.errors).unwrap_or_default()
    }

    /// Kills it at once, as a crash ends it: no stop, no clean end of its parts or its store. It
    /// kills the one process that the test started, by its handle.
    ///
    /// Its standard input stays open until it is gone. A wait for a child closes that input first,
    /// and a daemon that the system is still ending, as macOS does for a while after the kill,
    /// would take the end of its input for the word to stop, and remove its `api.json`.
    fn crash(&mut self) {
        let input = self.child.stdin.take();
        self.child
            .kill()
            .unwrap_or_else(|why| panic!("the daemon is killed: {why}"));
        self.child
            .wait()
            .unwrap_or_else(|why| panic!("the killed daemon is reaped: {why}"));
        drop(input);
    }

    /// Stops it as its program is stopped: its standard input ends, and it ends by itself within
    /// [`WAIT`], or the test kills it and fails.
    fn stop(&mut self) {
        drop(self.child.stdin.take());
        let deadline = Deadline::after(WAIT);
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    assert!(
                        status.success(),
                        "the daemon ends by itself with {status}; its standard error:\n{}",
                        shown(self.said().as_bytes())
                    );
                    return;
                }
                Ok(None) if !deadline.passed() => pause(TICK),
                _ => {
                    self.crash();
                    panic!("the daemon did not stop within {WAIT:?}");
                }
            }
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// The connection on which the daemon of `home` was sent a request with the token of its
/// `api.json`.
fn sent(home: &Path, method: &str, target: &str, body: &[u8]) -> TcpStream {
    let api = read_api_file(home).unwrap_or_else(|why| panic!("api.json reads: {why}"));
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, api.port));
    let named = shown(target.as_bytes());
    let mut stream = TcpStream::connect_timeout(&address, WAIT)
        .unwrap_or_else(|why| panic!("{method} {named}: no connection: {why}"));
    stream
        .set_read_timeout(Some(WAIT))
        .and_then(|()| stream.set_write_timeout(Some(WAIT)))
        .unwrap_or_else(|why| panic!("the timeouts of the connection: {why}"));
    let head = format!(
        "{method} {target} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        api.token.as_str(),
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(body))
        .unwrap_or_else(|why| panic!("{method} {named}: not sent: {why}"));
    stream
}

/// The answer of the daemon to one request.
struct Answered {
    status: u16,
    /// The status line and the headers.
    head: Vec<u8>,
    body: Vec<u8>,
}

/// The status and the body of the answer of the daemon of `home` to a request ([`answer`]).
fn ask(home: &Path, method: &str, target: &str, body: &[u8]) -> (u16, Vec<u8>) {
    let Answered { status, body, .. } = answer(home, method, target, body);
    (status, body)
}

/// The answer of the daemon of `home` to a request ([`sent`]).
fn answer(home: &Path, method: &str, target: &str, body: &[u8]) -> Answered {
    let mut stream = sent(home, method, target, body);
    let named = shown(target.as_bytes());
    let mut answer = Vec::new();
    stream
        .read_to_end(&mut answer)
        .unwrap_or_else(|why| panic!("{method} {named}: no whole answer: {why}"));
    let split = answer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap_or_else(|| panic!("{method} {named}: no head"));
    let body = answer.split_off(split + 4);
    Answered {
        status: status(&answer),
        head: answer,
        body,
    }
}

/// The status of the head of an answer.
fn status(head: &[u8]) -> u16 {
    String::from_utf8_lossy(head)
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .expect("the head of an answer names a status")
}

/// A live stream of the daemon, read as it comes.
struct Live {
    target: String,
    reader: BufReader<TcpStream>,
    status: u16,
    head: Vec<u8>,
    /// What came of its body, without the sizes of its chunks, so that no value is cut by one.
    came: Vec<u8>,
    /// How much of it came before the test last waited for a word.
    waited: usize,
}

impl Live {
    /// Opens the stream `target` of the daemon of `home`, and reads the head of its answer.
    fn open(home: &Path, target: &str) -> Self {
        let mut reader = BufReader::new(sent(home, "GET", target, b""));
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let read = reader
                .read_until(b'\n', &mut head)
                .unwrap_or_else(|why| panic!("GET {target}: no head: {why}"));
            assert!(read > 0, "GET {target}: the connection ended in its head");
        }
        Self {
            target: target.to_owned(),
            reader,
            status: status(&head),
            head,
            came: Vec::new(),
            waited: 0,
        }
    }

    /// Reads on, within [`WAIT`], until what came since the word waited for before holds `word`.
    fn until(&mut self, word: &str) {
        let target = &self.target;
        let head = String::from_utf8_lossy(&self.head).to_ascii_lowercase();
        assert!(
            self.status == 200 && head.contains("transfer-encoding: chunked"),
            "GET {target} is a stream in chunks: {}",
            self.status
        );
        let deadline = Deadline::after(WAIT);
        while !contains(&self.came[self.waited..], word.as_bytes()) {
            assert!(
                !deadline.passed(),
                "GET {target} gives {word} within {WAIT:?}"
            );
            let mut size = String::new();
            self.reader
                .read_line(&mut size)
                .unwrap_or_else(|why| panic!("GET {target}: no chunk before {word}: {why}"));
            let size = usize::from_str_radix(size.trim(), 16)
                .unwrap_or_else(|why| panic!("GET {target}: the size of a chunk: {why}"));
            assert!(size > 0, "GET {target} ended before {word}");
            let mut chunk = vec![0; size + 2];
            self.reader
                .read_exact(&mut chunk)
                .unwrap_or_else(|why| panic!("GET {target}: half a chunk: {why}"));
            self.came.extend_from_slice(&chunk[..size]);
        }
        self.waited = self.came.len();
    }
}

/// What the routes and the commands that read are asked for: the ids of the suite's own runs, agents
/// and so on, by the names that stand in braces in a path and in [`FORMS`].
struct Ids {
    /// The resources that the daemon serves, as it says itself.
    serves: BTreeSet<Resource>,
    of: BTreeMap<&'static str, BTreeSet<String>>,
}

impl Ids {
    /// The ids that stand in the events `logged`, and the handles, the folders of the transcripts
    /// and of the archives, and the port of the suite. The use of the grant names a run, an agent and
    /// a session that the test made up for it ([`use_of`]), and of those the daemon knows nothing more.
    fn of(place: &Place, logged: &[Value]) -> Self {
        let named = |name: &str| -> BTreeSet<String> {
            logged
                .iter()
                .filter(|event| name == "id" || event["kind"] != "secret.used")
                .filter_map(|event| event[name].as_str().map(str::to_owned))
                .collect()
        };
        let api = read_api_file(&place.home).unwrap_or_else(|why| panic!("api.json: {why}"));
        let told = |target: &str| -> Value {
            let (status, body) = ask(&place.home, "GET", target, b"");
            assert_eq!(status, 200, "GET {target}");
            serde_json::from_slice(&body).expect("an answer of JSON")
        };
        let serves: BTreeSet<Resource> =
            serde_json::from_value(told("/v1/installation")["serves"].clone())
                .expect("the resources of the installation");
        let items = if serves.contains(&Resource::Inbox) {
            let inbox = told("/v1/inbox?limit=1000");
            let items = inbox["items"].as_array().expect("the items of the inbox");
            let id = |item: &Value| item["item"].as_str().map(str::to_owned);
            items.iter().filter_map(id).collect()
        } else {
            BTreeSet::new()
        };
        let proposals = told("/v1/proposals?limit=100");
        let proposals = proposals["items"].as_array().expect("the proposals");
        let proposal = |item: &Value| item["proposal"].as_str().map(str::to_owned);
        let proposals = proposals.iter().filter_map(proposal).collect();
        let archive = |kind: &str| [place.archive(kind).display().to_string()].into();
        // A file of an archive that holds the value.
        let brief = place
            .archive("coordinator")
            .join("shop/workers/W-1/brief.md");
        let of = BTreeMap::from([
            ("run", named("run")),
            ("agent", named("agent")),
            ("session", named("session")),
            ("event", named("id")),
            ("item", items),
            ("proposal", proposals),
            ("handle", [GRANTED, PASTED].map(segment).into()),
            ("projects", [place.projects.display().to_string()].into()),
            ("handoffs", archive("handoffs")),
            ("coordinator", archive("coordinator")),
            ("registry", archive("registry")),
            ("brief", [brief.display().to_string()].into()),
            ("port", [api.port.to_string()].into()),
        ]);
        Self { serves, of }
    }

    /// Every value of `name`, of which the suite has one at least.
    fn named(&self, name: &str) -> &BTreeSet<String> {
        self.of
            .get(name)
            .filter(|values| !values.is_empty())
            .unwrap_or_else(|| panic!("the suite has a value for {{{name}}}"))
    }

    /// `line`, whose parts `between` stands between, once for each value of the names in braces.
    fn filled(&self, line: &str, between: char) -> Vec<Vec<String>> {
        line.split(between).fold(vec![Vec::new()], |lines, part| {
            let values: BTreeSet<String> = part
                .strip_prefix('{')
                .and_then(|part| part.strip_suffix('}'))
                .map_or_else(|| [part.to_owned()].into(), |name| self.named(name).clone());
            lines
                .iter()
                .flat_map(|line| {
                    values
                        .iter()
                        .map(move |value| [line.as_slice(), std::slice::from_ref(value)].concat())
                })
                .collect()
        })
    }
}

/// Every form in which a command of `commands` is run, by its words after `before`, with its row of the
/// table. A command that takes one of a few words first has a form for each, and one that reads its
/// own words has those of its usage.
fn forms(commands: &'static [Form], before: &str) -> Vec<(String, &'static Form)> {
    let mut found = Vec::new();
    for command in commands {
        let name = format!("{before}{}", command.name);
        let usage = match name.as_str() {
            "detect" => Some(detect::USAGE),
            "secrets" => Some(secrets::words::USAGE),
            _ => None,
        };
        let first = command.words.iter().find(|word| word.name.starts_with('<'));
        if let Some(usage) = usage {
            let start = format!("hive {name} ");
            found.extend(
                usage
                    .split(&start)
                    .skip(1)
                    .filter_map(|form| form.split_whitespace().next())
                    .map(|word| (format!("{name} {word}"), command)),
            );
        } else if let Some((first, Takes::OneOf(words))) = first.map(|first| (first, first.value)) {
            if !first.required {
                found.push((name.clone(), command));
            }
            found.extend(words.iter().map(|word| (format!("{name} {word}"), command)));
        } else if !matches!(command.run, Runs::Group) {
            found.push((name.clone(), command));
        }
        found.extend(forms(command.subcommands, &format!("{name} ")));
    }
    found
}

/// Where the hooks of a test reach the daemon of a home.
#[derive(Clone)]
struct Door {
    address: SocketAddr,
    token: String,
}

impl Door {
    fn of(home: &Path) -> Self {
        let api = read_api_file(home).unwrap_or_else(|why| panic!("api.json reads: {why}"));
        Self {
            address: SocketAddr::from((Ipv4Addr::LOCALHOST, api.port)),
            token: api.token.as_str().to_owned(),
        }
    }

    /// The head of a hook of `length` bytes.
    fn head(&self, length: usize) -> String {
        format!(
            "POST /hooks/claude-code HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n",
            self.address, self.token
        )
    }

    fn connected(&self) -> io::Result<TcpStream> {
        let stream = TcpStream::connect_timeout(&self.address, WAIT)?;
        stream.set_read_timeout(Some(WAIT))?;
        stream.set_write_timeout(Some(WAIT))?;
        Ok(stream)
    }
}

/// The hooks that hold a value on their way into a daemon ([`Flight::begin`]), until the daemon is
/// killed.
struct Flight {
    /// The connections that post one whole hook after the other.
    posting: Vec<JoinHandle<()>>,
    /// How many of their hooks the daemon answered `200`.
    answered: Arc<AtomicUsize>,
}

impl Flight {
    /// Posts `hook` to the daemon of `home` on three connections, again and again, each as the end
    /// of another call.
    fn begin(home: &Path, hook: &str) -> Self {
        let door = Door::of(home);
        let answered = Arc::new(AtomicUsize::new(0));
        let hook: Value = serde_json::from_str(hook).expect("the input of a hook");
        let posting = (0..3)
            .map(|connection| {
                let (door, answered) = (door.clone(), Arc::clone(&answered));
                let mut hook = hook.clone();
                thread::spawn(move || {
                    for call in 0.. {
                        hook["tool_use_id"] = json!(format!("call-{connection}-{call}"));
                        let body = hook.to_string();
                        let mut answer = Vec::new();
                        let asked = door.connected().and_then(|mut stream| {
                            stream.write_all(door.head(body.len()).as_bytes())?;
                            stream.write_all(body.as_bytes())?;
                            stream.read_to_end(&mut answer)
                        });
                        // The daemon is killed: nobody answers any more.
                        if asked.is_err() || answer.is_empty() {
                            return;
                        }
                        if answer.starts_with(b"HTTP/1.1 200 ") {
                            answered.fetch_add(1, Ordering::SeqCst);
                        }
                    }
                })
            })
            .collect();
        Self { posting, answered }
    }

    /// Waits within [`WAIT`] until the daemon answered `at_least` hooks.
    fn until_answered(&self, at_least: usize) {
        let deadline = Deadline::after(WAIT);
        while self.answered.load(Ordering::SeqCst) < at_least {
            assert!(
                !deadline.passed(),
                "the daemon answered {at_least} hooks within {WAIT:?}"
            );
            pause(TICK);
        }
    }

    /// Ends the hooks once the daemon is killed.
    fn end(self) {
        for posting in self.posting {
            posting.join().expect("the connections end with the daemon");
        }
    }
}

/// The connection of a hook of [`HOOK_MOST`] bytes, filled with a value, whose last byte is not
/// sent: the daemon holds what it read of it and waits for the rest.
struct Held(TcpStream);

impl Held {
    /// Begins the hook at the daemon of `home`. It is sent once the daemon has read a part of it,
    /// as it is longer than what the system keeps of a connection that nobody reads, which the same
    /// bytes on such a connection show first.
    fn begin(home: &Path, value: &str) -> Self {
        let door = Door::of(home);
        let head = door.head(HOOK_MOST);
        let start = r#"{"hook_event_name":"PostToolUse","tool_response":{"stdout":""#;
        let filled = start
            .bytes()
            .chain(value.bytes().chain(*b" ").cycle())
            .take(HOOK_MOST - 1)
            .collect::<Vec<u8>>();

        let deaf = listen_on(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .unwrap_or_else(|why| panic!("a listener as the daemon's: {why}"));
        let address = deaf.local_addr().expect("the address of a listener");
        let unread = TcpStream::connect_timeout(&address, WAIT)
            .unwrap_or_else(|why| panic!("a connection that nobody reads: {why}"));
        let _accepted = deaf.accept().expect("the end that does not read");
        unread
            .set_write_timeout(Some(FULL))
            .unwrap_or_else(|why| panic!("the timeout of the connection: {why}"));
        assert!(
            Self::sent(&unread, &head, &filled).is_err(),
            "the system keeps the whole hook of a connection that nobody reads, so a hook that is sent does not say that the daemon read a part of it"
        );

        let begun = door
            .connected()
            .unwrap_or_else(|why| panic!("a connection: {why}"));
        Self::sent(&begun, &head, &filled)
            .unwrap_or_else(|why| panic!("the daemon reads the hook that is begun: {why}"));
        Self(begun)
    }

    /// Sends `head` and `body` in pieces of [`PIECE`] bytes, of which the system keeps about one on
    /// this side.
    fn sent(mut stream: &TcpStream, head: &str, body: &[u8]) -> io::Result<()> {
        SockRef::from(stream).set_send_buffer_size(PIECE)?;
        stream.write_all(head.as_bytes())?;
        body.chunks(PIECE)
            .try_for_each(|piece| stream.write_all(piece))
    }

    /// Holds that the daemon still waits for the rest of the hook: it neither answered it nor
    /// closed the connection, as it does with a body that does not end in time.
    fn still_waits(&self) {
        self.0
            .set_nonblocking(true)
            .unwrap_or_else(|why| panic!("the connection does not block: {why}"));
        let looked = self.0.peek(&mut [0]);
        assert!(
            matches!(&looked, Err(why) if why.kind() == io::ErrorKind::WouldBlock),
            "the hook that was begun is still under way at the kill: {looked:?}"
        );
        self.0
            .set_nonblocking(false)
            .unwrap_or_else(|why| panic!("the connection blocks again: {why}"));
    }

    /// Ends the connection once the daemon is killed: the hook had no answer.
    fn end(mut self) {
        let mut answer = Vec::new();
        // A killed daemon closes the connection or resets it.
        let _ = self.0.read_to_end(&mut answer);
        assert!(answer.is_empty(), "the hook that was begun had an answer");
    }
}

/// Every event of the log of the daemon of `home`, page after page, with the bodies of the pages
/// as the API gave them.
fn events(home: &Path) -> (Vec<Value>, Vec<u8>) {
    let mut events = Vec::new();
    let mut said = Vec::new();
    let mut target = "/v1/events?limit=1000".to_owned();
    loop {
        let (status, body) = ask(home, "GET", &target, b"");
        assert_eq!(status, 200, "GET {target}");
        let page: Value = serde_json::from_slice(&body).expect("a page of events");
        said.extend_from_slice(&body);
        events.extend(
            page["items"]
                .as_array()
                .expect("the items of a page")
                .iter()
                .map(|item| item["event"].clone()),
        );
        match page["next"].as_str() {
            Some(next) => target = format!("/v1/events?limit=1000&after={next}"),
            None => return (events, said),
        }
    }
}

/// How many events of `kind` the log holds.
fn count(events: &[Value], kind: &str) -> usize {
    events.iter().filter(|event| event["kind"] == kind).count()
}

/// Waits within [`WAIT`] until the log of the daemon of `home` holds `at_least` events of `kind`.
fn until_logged(home: &Path, kind: &str, at_least: usize) {
    let deadline = Deadline::after(WAIT);
    loop {
        if count(&events(home).0, kind) >= at_least {
            return;
        }
        assert!(
            !deadline.passed(),
            "the log holds {at_least} events {kind} within {WAIT:?}"
        );
        pause(TICK);
    }
}

/// The places where the values were looked for, and what was found: a test fails on the first
/// place that holds a value or the token, and names the place, never what it found.
struct Search<'a> {
    canary: &'a Canary,
    token: String,
    searched: usize,
}

impl Search<'_> {
    /// Looks for every value in every form, and for the token, in `bytes`.
    fn bytes(&mut self, place: &str, bytes: &[u8]) {
        self.searched += 1;
        let found = self.canary.search(place, bytes);
        assert!(found.is_empty(), "a planted value was found: {found:?}");
        for (form, encoded) in forms_of(beginning(&self.token)) {
            assert!(
                !contains(bytes, &encoded),
                "the token of the grant was found in {place}, {form}"
            );
        }
    }

    /// Asks the daemon of `home` every route that reads, with each of `ids`, and looks through each
    /// answer, but for the conversation of a session and its title ([`Search::conversations`]). A route
    /// that is not served stands in [`UNSERVED`], and one whose list holds nothing to search in
    /// [`EMPTY`]. It gives what does not hold, a line for each.
    fn routes(&mut self, home: &Path, ids: &Ids) -> Vec<String> {
        let mut wrong = Vec::new();
        let reads = ROUTES.iter().filter(|route| {
            let of_a_conversation = match route.resource {
                Resource::Transcripts => true,
                Resource::Titles => ids.serves.contains(&Resource::Titles),
                _ => false,
            };
            route.method == Method::Get && !of_a_conversation
        });
        for route in reads {
            let of_the_route = format!("GET {}", route.path);
            let stands_in = |table: &[(&str, &str)]| {
                table
                    .iter()
                    .any(|(id, why)| *id == route.id && !why.is_empty())
            };
            let coming = stands_in(UNSERVED);
            let (paths, status) = if coming && !ids.serves.contains(&route.resource) {
                (vec![route.example_path()], 501)
            } else {
                let paths = ids.filled(route.path, '/');
                (paths.iter().map(|parts| parts.join("/")).collect(), 200)
            };
            for mut target in paths {
                if route.query.params.iter().any(|param| param.name == "limit") {
                    target.push_str("?limit=200");
                }
                // The live stream of the events is read while they come, before this.
                let answered = if matches!(route.answer, Answer::Stream(_)) {
                    let live = Live::open(home, &target);
                    Answered {
                        status: live.status,
                        head: live.head,
                        body: live.came,
                    }
                } else {
                    answer(home, "GET", &target, b"")
                };
                self.bytes(&format!("the head of {of_the_route}"), &answered.head);
                self.bytes(&of_the_route, &answered.body);
                if answered.status != status {
                    wrong.push(format!(
                        "GET {target} answers {} and not {status}",
                        answered.status
                    ));
                }
                let page: Value = serde_json::from_slice(&answered.body).unwrap_or_default();
                if !page["next"].is_null() && route.id != "events.list" {
                    wrong.push(format!("{of_the_route} has a further page, not searched"));
                }
                let nothing = |list: &str| page[list].as_array().is_some_and(Vec::is_empty);
                if (nothing("items") || nothing("rows")) && !coming && !stands_in(EMPTY) {
                    wrong.push(format!(
                        "{of_the_route} gives a list without an item, which shows nothing"
                    ));
                }
            }
        }
        wrong
    }

    /// Runs every command of `hive` that reads in `place`, with each of `ids`, and looks through its
    /// two outputs, as [`FORMS`] says. It gives what does not hold, a line for each.
    fn commands(&mut self, place: &Place, ids: &Ids) -> Vec<String> {
        let mut wrong = Vec::new();
        for (form, command) in forms(COMMANDS, "") {
            let json = command.all_words().any(|word| word.name == "--json");
            let itself = [form.as_str()];
            let needs = command.words.iter().any(|word| word.required);
            let lines: &[&str] = match FORMS.iter().find(|(name, _)| *name == form) {
                Some((_, Asks::With(lines))) => lines,
                Some((_, Asks::Once(resource, lines))) if ids.serves.contains(resource) => lines,
                Some((_, Asks::Once(..))) => continue,
                Some((_, Asks::Left(why))) if !why.is_empty() => continue,
                None if command.kind == Kind::Look && !needs => &itself,
                _ => {
                    wrong.push(format!(
                        "hive {form} is new: FORMS says how the suite runs it, or why it does not"
                    ));
                    continue;
                }
            };
            for line in lines.iter().flat_map(|line| ids.filled(line, ' ')) {
                let words: Vec<&str> = line.iter().map(String::as_str).collect();
                let clashes = command.clashes.iter().any(|(one, other)| {
                    (*one == "--json" && words.contains(other))
                        || (*other == "--json" && words.contains(one))
                });
                let as_json = [words.as_slice(), &["--json"]].concat();
                let as_json = (json && !clashes).then_some(as_json);
                for words in [Some(words), as_json].into_iter().flatten() {
                    let ran = place.run(&words, b"", &[]);
                    self.bytes(&format!("the output of hive {form}"), &ran.stdout);
                    self.bytes(&format!("the errors of hive {form}"), &ran.stderr);
                    // The doctor ends with 1 where a check fails, as here, where nothing is set up.
                    let code = ran.status.code();
                    let ended = code == Some(0) || (form == "doctor" && code == Some(1));
                    if !ended || ran.stdout.is_empty() {
                        wrong.push(format!(
                            "hive {} ends with {code:?} and prints {} bytes: {}",
                            words.join(" "),
                            ran.stdout.len(),
                            shown(&ran.stderr)
                        ));
                    }
                }
            }
        }
        wrong
    }

    /// Reads the conversation of each session of `ids` as a page, as a live stream and with
    /// `hive transcript`, with the vault of `place` open and then with one that does not open, and looks
    /// through each answer, and the titles of all of them with each. `masked` is what the open vault
    /// leaves of the line that holds a value.
    fn conversations(&mut self, place: &Place, ids: &Ids, masked: &str) {
        let home = place.home.as_path();
        let mut asked = |target: &str| -> Value {
            let answered = answer(home, "GET", target, b"");
            self.bytes(&format!("the head of GET {target}"), &answered.head);
            self.bytes(&format!("GET {target}"), &answered.body);
            assert_eq!(answered.status, 200, "GET {target}");
            serde_json::from_slice(&answered.body).expect("an answer of JSON")
        };
        let mut streams = Vec::new();
        let mut from_the_first = Vec::new();
        let mut printed = Vec::new();
        let mut pages = 0;
        for session in ids.named("session") {
            let target = format!("/v1/transcripts/{session}");
            let deadline = Deadline::after(WAIT);
            let whole = loop {
                let whole = asked(&format!("{target}?limit=200"));
                if whole["unread"].is_null() {
                    break whole;
                }
                assert!(
                    !deadline.passed(),
                    "the conversation of {session} is found within {WAIT:?}"
                );
                pause(TICK);
            };
            pages += usize::from(contains(whole.to_string().as_bytes(), masked.as_bytes()));
            // The stream goes on after a cursor: that of the end of the page of the first line.
            let mut first = asked(&format!("{target}?limit=1"));
            while let Some(older) = first["older"].as_str() {
                first = asked(&format!("{target}?limit=1&before={older}"));
            }
            let from = first["newer"].as_str().expect("the end of the first page");
            let stream = format!("{target}/live?after={from}");
            streams.push(Live::open(home, &stream));
            from_the_first.push((session, stream));
            let items = whole["items"].as_array().map_or(0, Vec::len);
            for more in [&[][..], &["--json"]] {
                let words = [
                    &["transcript", session.as_str(), "--limit", "200"][..],
                    more,
                ]
                .concat();
                let ran = place.run(&words, b"", &[]);
                assert!(
                    ran.status.success(),
                    "hive transcript: {}",
                    shown(&ran.stderr)
                );
                printed.extend([ran.stdout, ran.stderr]);
                let words = [words.as_slice(), &["--follow"]].concat();
                let (output, errors) = place.followed(&words, items);
                printed.extend([output, errors]);
            }
        }
        for live in &mut streams {
            live.until("event: transcript_caught_up");
        }
        let sessions: Vec<&str> = ids.named("session").iter().map(String::as_str).collect();
        let titles = ids
            .serves
            .contains(&Resource::Titles)
            .then(|| format!("/v1/titles?session={}", sessions.join(",")));
        if let Some(titles) = &titles {
            let titled = asked(titles);
            let items = titled["items"].as_array().expect("the titles");
            for by in ["given", "harness"] {
                assert!(
                    items.iter().any(|item| item["by"] == by
                        && contains(item["title"].to_string().as_bytes(), masked.as_bytes())),
                    "a title by {by} is given, with the handle of its value"
                );
            }
        }
        let gives = |bytes: &Vec<u8>| contains(bytes, masked.as_bytes());
        assert!(
            pages > 0 && streams.iter().any(|live| gives(&live.came)) && printed.iter().any(gives),
            "a page, a stream and the command give the line of the value with its handle"
        );

        // The settings of the vault do not read, so the vault does not open.
        let settings = home.join("vault.toml");
        let before = fs::read(&settings).unwrap_or_else(|why| panic!("vault.toml reads: {why}"));
        let set = |bytes: &[u8]| {
            fs::write(&settings, bytes)
                .unwrap_or_else(|why| panic!("vault.toml is written: {why}"));
        };
        set(b"this is no setting\n");
        for (session, stream) in from_the_first {
            let target = format!("/v1/transcripts/{session}");
            let closed = asked(&format!("{target}?limit=200"));
            assert_eq!(closed["unread"]["why"], "unmasked", "GET {target}");
            assert_eq!(closed["items"], json!([]), "GET {target}");
            let mut live = Live::open(home, &stream);
            live.until("event: transcript_unread");
            assert!(
                !contains(&live.came, b"event: transcript_appended"),
                "GET {target}/live gives no line"
            );
            streams.push(live);
            let ran = place.run(&["transcript", session.as_str()], b"", &[]);
            assert!(
                !ran.status.success(),
                "hive transcript gives no conversation"
            );
            printed.extend([ran.stdout, ran.stderr]);
        }
        if let Some(titles) = &titles {
            assert_eq!(asked(titles)["items"], json!([]), "GET {titles}");
        }
        set(&before);
        for live in &streams {
            self.bytes("the head of the stream of a conversation", &live.head);
            self.bytes("the stream of a conversation", &live.came);
        }
        for bytes in &printed {
            self.bytes("an output of hive transcript", bytes);
        }
    }

    /// Looks through what the harness wrote of the sessions `ids`: how each hook ended, with what it
    /// printed.
    fn harness(&mut self, place: &Place, ids: &[&str]) {
        for id in ids {
            let profile = place.profile(id);
            let written = debug_file(&profile, id);
            let hooks =
                fs::read(&written).unwrap_or_else(|why| panic!("{}: {why}", written.display()));
            assert!(
                contains(&hooks, b"finished with status 0; stdout: "),
                "the harness wrote what the hooks of {id} printed"
            );
            self.tree(&profile, &[]);
        }
    }

    /// Waits until the record of the ends in `home` holds an end of the session `id`, and looks for
    /// every value in every form, and for the token, in what it holds. A file of another session may
    /// go while it looks, as that session ended.
    fn kept_end(&mut self, home: &Path, id: &str) {
        let folder = home.join(TAKEN).join(ENDS);
        let deadline = Deadline::after(WAIT);
        loop {
            let kept: Vec<Vec<u8>> = files(&folder)
                .iter()
                .filter_map(|file| fs::read(file).ok())
                .collect();
            for end in &kept {
                self.bytes("the record of the ends of turns", end);
            }
            if kept.iter().any(|end| contains(end, id.as_bytes())) {
                return;
            }
            assert!(
                !deadline.passed(),
                "the record of the ends holds the end of a turn within {WAIT:?}"
            );
            pause(TICK);
        }
    }

    /// Looks for every value in every form, and for the token, in the name and the bytes of every
    /// file under `root` but those of `allowed`, and in the names of its folders.
    fn tree(&mut self, root: &Path, allowed: &[PathBuf]) {
        // The names come first: what is found in a file is told by the name of the file.
        for path in folders(root).into_iter().chain(files(root)) {
            if !allowed.iter().any(|allowed| path.starts_with(allowed)) {
                let name = path.strip_prefix(root).unwrap_or(&path).to_string_lossy();
                self.bytes("the name of a file or a folder", name.as_bytes());
            }
        }
        let found = self
            .canary
            .search_tree(root, allowed)
            .unwrap_or_else(|why| panic!("every file under {} reads: {why}", root.display()));
        assert!(found.is_empty(), "a planted value was found: {found:?}");
        for file in files(root) {
            if allowed.iter().any(|allowed| file.starts_with(allowed)) {
                continue;
            }
            self.searched += 1;
            let bytes = fs::read(&file).unwrap_or_else(|why| panic!("{}: {why}", file.display()));
            for (form, encoded) in forms_of(beginning(&self.token)) {
                assert!(
                    !contains(&bytes, &encoded),
                    "the token of the grant was found in {}, {form}",
                    file.display()
                );
            }
        }
    }
}

/// As much of the beginning of a token as tells it from every other text, so that one that was cut is
/// found: each form of it begins the same form of the whole token.
fn beginning(token: &str) -> &[u8] {
    &token.as_bytes()[..token.len().min(16)]
}

/// The token of the grant of the suite, once it is made, for [`shown`].
static TOKEN: OnceLock<String> = OnceLock::new();

/// `bytes` as the words of an assertion that fails may show them: every value of the suite in
/// every form, and the token of its grant in every form, out of sight (the module doc).
fn shown(bytes: &[u8]) -> String {
    let mut text = Canary::new(191, 1).redacted(Canary::new(180, 2).redacted(bytes).as_bytes());
    if let Some(token) = TOKEN.get() {
        for part in [token.as_bytes(), beginning(token)] {
            for (form, encoded) in forms_of(part) {
                text = text.replace(
                    String::from_utf8_lossy(&encoded).as_ref(),
                    &format!("<the token, {form}>"),
                );
            }
        }
    }
    text
}

/// Whether `needle` stands in `haystack`.
fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

/// `root` and every folder under it.
fn folders(root: &Path) -> Vec<PathBuf> {
    let mut found = vec![root.to_path_buf()];
    let mut at = 0;
    while let Some(folder) = found.get(at).cloned() {
        at += 1;
        for entry in
            fs::read_dir(&folder).unwrap_or_else(|why| panic!("{}: {why}", folder.display()))
        {
            let path = entry.expect("an entry of a folder").path();
            if path.is_dir() {
                found.push(path);
            }
        }
    }
    found
}

/// Every file under `root`.
fn files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in
            fs::read_dir(&folder).unwrap_or_else(|why| panic!("{}: {why}", folder.display()))
        {
            let path = entry.expect("an entry of a folder").path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files
}

/// A collector of OTLP over HTTP on the loopback address, for the export of the daemon: it
/// answers every post `200` with an empty object of JSON and keeps every request whole.
struct Collector {
    address: SocketAddr,
    taken: Arc<Mutex<Vec<u8>>>,
    ended: Arc<AtomicBool>,
    accepting: Option<JoinHandle<()>>,
}

impl Collector {
    fn start() -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap_or_else(|why| panic!("a port of the loopback address: {why}"));
        let address = listener
            .local_addr()
            .unwrap_or_else(|why| panic!("the address of the collector: {why}"));
        let taken = Arc::new(Mutex::new(Vec::new()));
        let ended = Arc::new(AtomicBool::new(false));
        let accepting = {
            let taken = Arc::clone(&taken);
            let ended = Arc::clone(&ended);
            thread::spawn(move || {
                for stream in listener.incoming() {
                    if ended.load(Ordering::SeqCst) {
                        return;
                    }
                    if let Ok(stream) = stream
                        && let Some(request) = request(&stream)
                    {
                        taken
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .extend_from_slice(&request);
                        let mut stream = &stream;
                        let _ = stream.write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                        );
                        let _ = stream.shutdown(Shutdown::Write);
                    }
                }
            })
        };
        Self {
            address,
            taken,
            ended,
            accepting: Some(accepting),
        }
    }

    /// Every request that it took, whole.
    fn taken(&self) -> Vec<u8> {
        self.taken
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Drop for Collector {
    fn drop(&mut self) {
        self.ended.store(true, Ordering::SeqCst);
        // A connection wakes the loop of the accepts, which then ends.
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_secs(5));
        if let Some(accepting) = self.accepting.take() {
            let _ = accepting.join();
        }
    }
}

/// One request read whole from `stream`: its head and the body that its length names.
fn request(stream: &TcpStream) -> Option<Vec<u8>> {
    stream.set_read_timeout(Some(WAIT)).ok()?;
    let mut reader = BufReader::new(stream);
    let mut whole = Vec::new();
    let mut length = 0_usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        whole.extend_from_slice(line.as_bytes());
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().ok()?;
        }
        if line == "\r\n" {
            break;
        }
    }
    let mut body = vec![0_u8; length];
    reader.read_exact(&mut body).ok()?;
    whole.extend_from_slice(&body);
    Some(whole)
}

/// The file in which the harness writes how each hook of the session `id` ended.
fn debug_file(profile: &Path, id: &str) -> PathBuf {
    profile.join("debug").join(format!("{id}.txt"))
}

/// A session of the fake harness: a case of Claude Code, `allowed-by-hook` but for [`ASKS`], its
/// hooks those that setup writes for the home, its environment `env`, its transcript under the
/// folder that the importer follows.
struct Session {
    beats: Vec<Beat>,
    hooks: Hooks,
    transcripts: Transcripts,
    transcript: PathBuf,
}

impl Session {
    fn new(place: &Place, id: &str, env: &[(&str, &str)]) -> Self {
        Self::of(place, id, Case::AllowedByHook, env)
    }

    /// A session that plays `case`.
    fn of(place: &Place, id: &str, case: Case, env: &[(&str, &str)]) -> Self {
        let config = place.profile(id);
        fs::create_dir_all(&config).unwrap_or_else(|why| panic!("the profile is made: {why}"));
        let entries = Entries {
            binary: hive().display().to_string(),
            status_line: format!("{} statusline --profile canary", hive().display()),
            home: Some(place.home.display().to_string()),
            form: Written::Command,
        };
        let planned =
            plan(None, &entries).unwrap_or_else(|why| panic!("setup plans the hooks: {why:?}"));
        fs::write(config.join("settings.json"), planned.after)
            .unwrap_or_else(|why| panic!("settings.json is written: {why}"));
        let mut settings =
            Settings::of(&config).unwrap_or_else(|why| panic!("the settings read: {why}"));
        // No case of the suite updates its status line: the suite runs that command itself.
        settings.status_line = None;
        // The harness ends a hook of `SessionEnd` that names no time of its own after 1.5 seconds,
        // and a shim that starts later on a loaded runner would then leave the session without its
        // end. The time that a hook has is no part of this suite, so these name the most they may.
        for handler in settings
            .hooks
            .get_mut("SessionEnd")
            .into_iter()
            .flatten()
            .flat_map(|group| &mut group.hooks)
        {
            handler.timeout_ms = Some(60_000);
        }
        for (name, value) in env {
            settings.env.insert((*name).to_owned(), (*value).to_owned());
        }
        let cwd = place.work.display().to_string();
        let mut run = Run::at(id, Start::New, false, &cwd, &config.display().to_string());
        run.transcript = transcript_in(&place.projects, &run.cwd, id);
        let log = Log::at(debug_file(&config, id));
        let transcripts = Transcripts::new(log.clone(), true, &run);
        let hooks = Hooks::new(settings, &run.cwd, run.headless, log);
        Self {
            beats: case.beats(&run),
            hooks,
            transcripts,
            transcript: PathBuf::from(&run.transcript),
        }
    }

    /// Puts `to` in the place of `from` in the input of every point still to come.
    fn plant(&mut self, from: &str, to: &str) {
        let mut planted = 0;
        for beat in &mut self.beats {
            let fired = match beat {
                Beat::Fire(fired) => std::slice::from_mut(fired),
                Beat::Together { fired, .. } => fired.as_mut_slice(),
                Beat::Status { .. } | Beat::Trust | Beat::Gone | Beat::Teardown => &mut [],
            };
            for one in fired {
                if one.input.contains(from) {
                    one.input = one.input.replace(from, to);
                    planted += 1;
                }
            }
        }
        assert!(planted > 0, "the case holds `{from}`");
    }

    /// Fires the hook after a call of `TaskCreate`, which put a task of these words into the list of
    /// the session, in the turn that runs.
    fn keeps_a_task(&mut self, words: &str) {
        let after = self.before("PostToolUse");
        let mut fired = self.beats[after]
            .fired()
            .iter()
            .find(|fired| fired.point == "PostToolUse")
            .expect("the point of the beat")
            .clone();
        let task = json!({ "subject": words, "description": words });
        let mut input: Value = serde_json::from_str(&fired.input).expect("an input of JSON");
        input["tool_name"] = json!("TaskCreate");
        input["tool_use_id"] = json!("toolu_canary_task");
        input["tool_response"] = json!({ "task": { "id": "1", "subject": words } });
        input["tool_input"] = task;
        fired.matched = Some("TaskCreate".to_owned());
        fired.input = input.to_string();
        self.hooks.fire(&fired);
    }

    /// Whether a beat still to come holds the point `point`.
    fn before(&self, point: &str) -> usize {
        self.beats
            .iter()
            .position(|beat| beat.fired().iter().any(|fired| fired.point == point))
            .unwrap_or_else(|| panic!("the case fires {point}"))
    }

    /// Plays the first `count` beats still to come, as the program of the fake plays a case: the
    /// lines of the transcript of each point first, then its hooks.
    fn play(&mut self, count: usize) {
        let beats: Vec<Beat> = self.beats.drain(..count).collect();
        for beat in &beats {
            for fired in beat.fired() {
                self.transcripts.point(fired.point, &fired.input);
            }
            match beat {
                Beat::Fire(fired) => self.hooks.fire(fired),
                Beat::Together { fired, arrival } => self.hooks.together(fired, arrival),
                Beat::Status { input, then } => self.hooks.status(input, *then),
                Beat::Trust => {}
                Beat::Gone => self.hooks.gone(),
                Beat::Teardown => self.hooks.teardown(),
            }
        }
    }

    /// Plays every beat still to come, and ends the session: it waits for the hooks that run in
    /// the background, as an interactive session does at its end.
    fn end(mut self) -> PathBuf {
        let count = self.beats.len();
        self.play(count);
        self.hooks.end();
        self.transcript
    }
}

/// The use of the session with a grant, as the launcher would name it.
fn use_of(node: hive_core::id::NodeId) -> UseOf {
    let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
    UseOf {
        node,
        tree: Tree {
            run: Some(RunId::new(at, [7; 10])),
            agent: Some(AgentId::new(at, [8; 10])),
            session: Some(SessionId::new(at, [9; 10])),
        },
        line: Line(vec![Step {
            project: ProjectId::new(at, [1; 10]),
            sealed: false,
            limit: None,
        }]),
        role: Some("builder".parse().expect("a role")),
        actor: None,
    }
}

/// The telemetry of a session as Claude Code posts it where the text of its prompts is logged
/// (`OTEL_LOG_USER_PROMPTS`): the prompt, and the result of its call. With them come an event and
/// the source of a request that the adapter does not know, each by the name `unknown`.
fn telemetry(session: &str, prompt: &str, unknown: &str) -> String {
    let nanos = 1_893_456_100_u64 * 1_000_000_000;
    let text = |key: &str, value: &str| json!({ "key": key, "value": { "stringValue": value } });
    let record = |attributes: Vec<Value>| json!({ "timeUnixNano": nanos.to_string(), "attributes": attributes });
    let prompt_id = format!("{session}-prompt");
    json!({ "resourceLogs": [{ "scopeLogs": [{ "logRecords": [
        record(vec![
            text("event.name", "user_prompt"),
            text("session.id", session),
            text("prompt.id", &prompt_id),
            text("prompt_length", &prompt.len().to_string()),
            text("prompt", prompt),
        ]),
        record(vec![
            text("event.name", "tool_result"),
            text("session.id", session),
            text("prompt.id", &prompt_id),
            text("tool_name", "Bash"),
            text("success", "true"),
            text("duration_ms", "12"),
        ]),
        record(vec![
            text("event.name", unknown),
            text("session.id", session),
        ]),
        record(vec![
            text("event.name", "api_request"),
            text("session.id", session),
            text("prompt.id", &prompt_id),
            text("request_id", "canary-request"),
            text("query_source", unknown),
            text("model", "a-model"),
        ]),
    ] }] }] })
    .to_string()
}

/// The runs of the status line of the session `id`, whose reading holds `words` where the person
/// names the session and a style.
fn reading(place: &Place, id: &str, words: &str) -> Vec<Output> {
    let input = json!({
        "session_id": id,
        "session_name": words,
        "cwd": place.work.display().to_string(),
        "version": "2.1.347",
        "output_style": { "name": words },
        "model": { "id": "an-invented-model", "display_name": words },
        "cost": { "total_cost_usd": 0.25 },
    });
    handed_in(place, id, &input)
}

/// The runs of the status line with `input`, a reading of the session that the harness names `id`.
/// The command waits a moment for the daemon and no longer, and a reading that the daemon did not
/// take is gone, so it runs until the log holds one of this session, as the harness runs it at each
/// update.
fn handed_in(place: &Place, id: &str, input: &Value) -> Vec<Output> {
    let input = input.to_string();
    let deadline = Deadline::after(WAIT);
    let mut runs = Vec::new();
    while !has_a_reading(&events(&place.home).0, id) {
        assert!(
            !deadline.passed(),
            "the daemon takes a reading of the status line of {id} within {WAIT:?}"
        );
        let ran = place.run(
            &["statusline", "--profile", "canary"],
            input.as_bytes(),
            &[],
        );
        assert!(
            ran.status.success(),
            "the status line never fails the harness"
        );
        runs.push(ran);
        pause(TICK);
    }
    runs
}

/// Whether `events` hold a reading of the status line of the session that the harness names `id`.
fn has_a_reading(events: &[Value], id: &str) -> bool {
    let started = (events.iter())
        .find(|event| event["kind"] == "session.started" && event["data"]["harness_id"] == id);
    started.is_some_and(|started| {
        (events.iter()).any(|event| {
            event["kind"] == "session.status_read" && event["session"] == started["session"]
        })
    })
}

/// The text of a value, which a canary value always is.
fn text(value: &[u8]) -> String {
    String::from_utf8(value.to_vec()).expect("a canary value is text")
}

#[test]
fn no_planted_value_reaches_what_hive_keeps_also_after_a_forced_crash() {
    let canary = Canary::new(180, 2);
    let (granted, pasted) = (text(&canary.values()[0]), text(&canary.values()[1]));
    let place = Place::new();
    let collector = Collector::start();
    fs::write(
        place.home.join("export.toml"),
        format!(
            "endpoint = \"http://{}\"\nsettle = 1\ninterval = 1\nlate = 1\n",
            collector.address
        ),
    )
    .unwrap_or_else(|why| panic!("export.toml is written: {why}"));
    // What the commands printed and the API answered, searched at the end.
    let mut said: Vec<(String, Vec<u8>)> = Vec::new();

    let mut first = Running::start(&place, "daemon-1.err", None);
    for (handle, value, more) in [
        (GRANTED, &granted, &["--delivery", "helper"][..]),
        (PASTED, &pasted, &[][..]),
    ] {
        let mut words = vec!["secrets", "add", handle, "--everywhere"];
        words.extend_from_slice(more);
        let added = place.run(&words, value.as_bytes(), &[]);
        assert!(
            added.status.success(),
            "hive secrets add {handle}: {}",
            shown(&added.stderr)
        );
        said.push((format!("the output of the add of {handle}"), added.stdout));
        said.push((format!("the errors of the add of {handle}"), added.stderr));
    }

    // The standing rules of the person, and the setting steer, which the next start of the daemon reads.
    let rules = place.home.join("inbox.toml");
    let declared = format!(
        "# {pasted}\n[[rule]]\nname = \"the-tracker\"\nyes = {{ classes = [\"execute\"], patterns = [\"curl -H TRACKER_API_KEY={pasted}*\"] }}\n\n[[rule]]\nname = \"never-quietly\"\nask = {{ patterns = [\"* TRACKER_API_KEY={pasted}*\"] }}\n"
    );
    fs::write(&rules, declared).unwrap_or_else(|why| panic!("the rules are written: {why}"));
    let (status, body) = ask(&place.home, "POST", STEER_ON, b"");
    assert_eq!(
        status,
        200,
        "the setting steer is turned on: {}",
        shown(&body)
    );
    said.push(("the answer to the turn of steer".to_owned(), body));

    // The grant of the session with a grant, as the launcher of B32 makes it; the fake stands in
    // for the launcher, and the token goes into the environment of that session alone.
    let node = hive::vault::node(&place.home).unwrap_or_else(|why| panic!("the node: {why}"));
    let vault = hive::vault::open(&place.home, By::Person)
        .unwrap_or_else(|why| panic!("the vault of the home opens: {why}"));
    let handle = Handle::try_from(GRANTED.to_owned()).expect("a handle");
    let (_, token) = vault
        .grant(&use_of(node), std::slice::from_ref(&handle))
        .unwrap_or_else(|why| panic!("a grant is made: {}", hive::vault::said(&why)))
        .after(|_| Ok::<(), ()>(()))
        .expect("no event to write")
        .expect("the scope lets the use through");
    let token = token.expose(str::to_owned);
    let _ = TOKEN.set(token.clone());
    drop(vault);
    let mut search = Search {
        canary: &canary,
        token: token.clone(),
        searched: 0,
    };

    // The session with a grant plays up to its call, whose shell reads the value through the
    // helper with the token of its environment.
    let shell = format!("hive secrets helper {GRANTED}");
    let mut with_grant = Session::new(&place, WITH_GRANT, &[(GRANT_VAR, token.as_str())]);
    with_grant.plant(CASE_COMMAND, &shell);
    let call = with_grant.before("PostToolUse");
    with_grant.play(call);
    let printed = place.run(&["secrets", "helper", GRANTED], b"", &[(GRANT_VAR, &token)]);
    assert!(
        printed.status.success(),
        "the helper of a session with a grant: {}",
        shown(&printed.stderr)
    );
    assert!(
        printed.stdout.trim_ascii() == granted.as_bytes(),
        "the shell of the session with a grant prints the value of its handle"
    );
    said.push((
        "the errors of the helper".to_owned(),
        printed.stderr.clone(),
    ));

    // A crash in the middle of the session: the call ran, and its end has not reached the daemon.
    first.crash();
    let output = String::from_utf8(printed.stdout.trim_ascii().to_vec()).expect("text");
    with_grant.plant(CASE_OUTPUT, &output);
    let transcript_with_grant = with_grant.end();
    assert!(
        !waiting(&place.home)
            .unwrap_or_else(|why| panic!("the spool reads: {why}"))
            .is_empty(),
        "the hooks of the session after the crash wait in the spool"
    );
    assert!(
        owners_alone(&place.home.join("spool")) > 0,
        "the spool that holds the hooks is judged"
    );
    search.bytes(
        "the errors of the daemon that crashed",
        first.said().as_bytes(),
    );
    search.tree(&place.home, &[place.home.join("spool"), rules.clone()]);

    // A daemon started again on the same home takes the spool.
    let api = read_api_file(&place.home).unwrap_or_else(|why| panic!("api.json reads: {why}"));
    let mut second = Running::start(&place, "daemon-2.err", Some(api.token.as_str()));
    // The end of the call and of the session, which waited in the spool, are in the log.
    until_logged(&place.home, "tool.finished", 1);
    until_logged(&place.home, "session.ended", 1);
    // The grants of a daemon before end at its start: the token admits nothing now.
    let after = place.run(&["secrets", "helper", GRANTED], b"", &[(GRANT_VAR, &token)]);
    assert!(
        !after.status.success(),
        "a grant of a daemon before admits nothing"
    );
    assert!(after.stdout.is_empty(), "a refused use gives no value");
    said.push((
        "the errors of a helper after the restart".to_owned(),
        after.stderr,
    ));

    // The session without a grant: no token in its environment, so the helper gives it nothing,
    // not even the value that the grant of the other session names; its value comes in a prompt
    // and in a file of its workspace.
    let refused = place.run(&["secrets", "helper", GRANTED], b"", &[]);
    assert!(
        !refused.status.success(),
        "the helper without a token reads nothing"
    );
    assert!(refused.stdout.is_empty(), "no value without a grant");
    said.push((
        "the errors of the helper without a token".to_owned(),
        refused.stderr,
    ));
    let line = format!("TRACKER_API_KEY={pasted}");
    fs::write(place.work.join(".env"), format!("{line}\n"))
        .unwrap_or_else(|why| panic!(".env is written: {why}"));
    let prompt = format!("Run the tests of the shop with {line}.");
    let mut without_grant = Session::new(&place, WITHOUT_GRANT, &[]);
    without_grant.plant(CASE_PROMPT, &prompt);
    without_grant.plant(CASE_COMMAND, "cat .env");
    without_grant.plant(CASE_OUTPUT, &line);
    without_grant.plant(CASE_LAST, &format!("The key is {line}."));
    // Its turn ends with the value in the last words of the model, and the session goes on.
    let last = without_grant.before("SessionEnd");
    without_grant.play(last);
    search.kept_end(&place.home, WITHOUT_GRANT);
    let transcript_without_grant = without_grant.end();
    until_logged(&place.home, "tool.finished", 2);
    until_logged(&place.home, "session.ended", 2);

    // The harness writes the title of a session into its transcript: the name that it was given, or
    // one that it made of its words.
    let title = format!("Try {line}");
    for (transcript, record) in [
        (
            &transcript_with_grant,
            json!({ "type": "agent-name", "agentName": title, "sessionId": WITH_GRANT }),
        ),
        (
            &transcript_without_grant,
            json!({ "type": "ai-title", "aiTitle": title, "sessionId": WITHOUT_GRANT }),
        ),
    ] {
        let mut lines = fs::read(transcript).unwrap_or_else(|why| panic!("a transcript: {why}"));
        lines.extend_from_slice(format!("{record}\n").as_bytes());
        fs::write(transcript, lines).unwrap_or_else(|why| panic!("a transcript: {why}"));
    }

    // The transcripts that the harness wrote hold the values: the import reads them.
    for (transcript, value, who) in [
        (&transcript_with_grant, &granted, "with"),
        (&transcript_without_grant, &pasted, "without"),
    ] {
        let lines = fs::read(transcript)
            .unwrap_or_else(|why| panic!("the transcript of the session {who} a grant: {why}"));
        assert!(
            contains(&lines, value.as_bytes()),
            "the transcript of the session {who} a grant holds what its shell printed"
        );
    }
    let imported = place.run(
        &[
            "import",
            "transcripts",
            place.projects.to_str().expect("UTF-8"),
        ],
        b"",
        &[],
    );
    assert!(
        imported.status.success(),
        "hive import transcripts: {}",
        shown(&imported.stderr)
    );
    said.push(("the output of the import".to_owned(), imported.stdout));
    said.push(("the errors of the import".to_owned(), imported.stderr));

    // The telemetry of the session without a grant, with the text of its prompt.
    let (status, body) = ask(
        &place.home,
        "POST",
        "/telemetry/claude-code/v1/logs",
        telemetry(WITHOUT_GRANT, &prompt, &pasted).as_bytes(),
    );
    assert!(
        (200..300).contains(&status),
        "the receiver of telemetry takes the logs: {status}"
    );
    said.push(("the answer of the receiver of telemetry".to_owned(), body));
    // The value as a word that the daemon does not know: the point of a hook, and a parameter that
    // a route quotes back to its own sender alone.
    let unknown = json!({ "hook_event_name": pasted, "session_id": WITHOUT_GRANT }).to_string();
    let hooked = place.run(&["hook", "claude-code"], unknown.as_bytes(), &[]);
    said.push((
        "the output of a hook at an unknown point".to_owned(),
        hooked.stdout,
    ));
    said.push((
        "the errors of a hook at an unknown point".to_owned(),
        hooked.stderr,
    ));
    let (status, _) = ask(
        &place.home,
        "GET",
        &format!("/v1/events?after={}%20", segment(&pasted)),
        b"",
    );
    assert!((400..500).contains(&status), "no event has such an id");
    // A session after the telemetry, whose run the export sends after the receiver took the
    // prompt, so that what the export sends after it is searched as well.
    let after_telemetry = Session::new(&place, AFTER_TELEMETRY, &[]);
    drop(after_telemetry.end());
    until_logged(&place.home, "session.ended", 3);

    // The optimizer reads the instruction file of a repository in which a session started, and proposes a change
    // of it in the log.
    place.repository(&pasted);
    drop(Session::new(&place, IN_A_REPOSITORY, &[]).end());
    until_logged(&place.home, "session.ended", 4);
    let jobs = place.home.join("jobs.toml");
    fs::write(jobs, "[proposals]\non = true\n")
        .unwrap_or_else(|why| panic!("jobs.toml is written: {why}"));
    let started = place.run(&["jobs", "run", "proposals"], b"", &[]);
    assert!(
        started.status.success(),
        "hive jobs run: {}",
        shown(&started.stderr)
    );
    until_logged(&place.home, "analysis.proposal_made", 1);

    // The live stream gives what the log holds after its first event, and then each event as it
    // comes: those of a session that asks the person for a call which writes the value.
    let (status, first_event) = ask(&place.home, "GET", "/v1/events?limit=1", b"");
    assert_eq!(status, 200, "the first event of the log");
    let first_event: Value = serde_json::from_slice(&first_event).expect("a page of one event");
    let from = first_event["items"][0]["cursor"]
        .as_str()
        .expect("the cursor of the first event")
        .to_owned();
    let mut live = Live::open(&place.home, &format!("/v1/events/live?after={from}"));
    live.until("event: caught_up");
    assert!(
        contains(&live.came, b"session.ended"),
        "the stream gives what the log held"
    );
    let mut asks = Session::of(&place, ASKS, Case::Allowed, &[]);
    asks.plant(CASE_NOTE, &format!("The key is {line}."));
    let answered = asks.before("PostToolUse");
    asks.play(answered);
    live.until("permission.requested");
    asks.keeps_a_task(&format!("Try {line}"));
    live.until("task.created");
    for ran in reading(&place, ASKS, &line) {
        said.push(("the output of the status line".to_owned(), ran.stdout));
        said.push(("the errors of the status line".to_owned(), ran.stderr));
    }
    live.until("session.status_read");
    search.bytes("the head of the live stream", &live.head);
    search.bytes("the live stream", &live.came);
    drop(live);

    let (logged, pages) = events(&place.home);
    assert_eq!(count(&logged, "secret.stored"), 2, "two values stored");
    assert_eq!(count(&logged, "secret.used"), 1, "one use, by the grant");
    assert!(
        count(&logged, "import.progressed") >= 1,
        "the import read the transcripts"
    );
    said.push(("every event of the log".to_owned(), pages));
    place.archives(&pasted);
    let ids = Ids::of(&place, &logged);
    for of in [Resource::Secrets, Resource::Inbox] {
        assert!(
            ids.serves.contains(&of),
            "GET /v1/installation names {of:?}"
        );
    }
    let mut wrong = search.routes(&place.home, &ids);
    wrong.extend(search.commands(&place, &ids));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    for more in [&[][..], &["--json"]] {
        let words = [&["events", "--follow", "--after", &from][..], more].concat();
        let (output, errors) = place.followed(&words, logged.len() - 1);
        search.bytes("the output of hive events --follow", &output);
        search.bytes("the errors of hive events --follow", &errors);
    }
    drop(asks.end());
    // The daemon gives a conversation to no process of a session that runs, and the test is one while
    // it plays a session.
    until_logged(&place.home, "session.ended", 5);
    search.conversations(&place, &ids, &format!("TRACKER_API_KEY={PASTED}"));

    // The export sends the runs of the log to the collector.
    let runs: Vec<String> = logged
        .iter()
        .filter(|event| event["kind"] == "run.started")
        .filter_map(|event| event["run"].as_str().map(str::to_owned))
        .collect();
    assert!(!runs.is_empty(), "the sessions opened runs");
    let deadline = Deadline::after(WAIT);
    while !runs
        .iter()
        .all(|run| contains(&collector.taken(), run.as_bytes()))
    {
        assert!(
            !deadline.passed(),
            "the export sent every run within {WAIT:?}"
        );
        pause(TICK);
    }

    second.stop();
    let errors = second.said();
    search.bytes("the errors of the daemon started again", errors.as_bytes());
    for unknown in [
        "does not read its point, which is none that Hive knows",
        "does not read an event, which is none that Hive knows",
        "holds requests of a query_source that the adapter does not know",
    ] {
        assert!(
            errors.contains(unknown),
            "the daemon says that a word came that it does not know: {unknown}"
        );
    }
    search.bytes("what the export sent", &collector.taken());
    for (place, bytes) in &said {
        search.bytes(place, bytes);
    }
    search.tree(&place.home, &[rules]);
    search.tree(&place.root.join("user"), &[]);
    search.harness(&place, &[WITH_GRANT, WITHOUT_GRANT, AFTER_TELEMETRY, ASKS]);
    owners_alone(&place.home.join("spool"));
    assert!(search.searched > 10, "the suite searched its places");
}

/// A daemon killed while it takes hooks that hold a value leaves the value nowhere: in no file of
/// the home, the spool and the journal of the store among them, and not on its standard error,
/// also once a daemon started again on the same home has opened its store.
#[test]
fn no_planted_value_stays_of_a_daemon_killed_while_it_takes_one() {
    let canary = Canary::new(180, 2);
    let value = text(&canary.values()[0]);
    let place = Place::new();
    let mut first = Running::start(&place, "daemon-1.err", None);
    let added = place.run(
        &["secrets", "add", GRANTED, "--everywhere"],
        value.as_bytes(),
        &[],
    );
    assert!(
        added.status.success(),
        "hive secrets add {GRANTED}: {}",
        shown(&added.stderr)
    );

    // The session plays up to its call, and the end of the call comes again and again, each time
    // as the end of another call, with the value as its output.
    let mut session = Session::new(&place, WITH_GRANT, &[]);
    session.plant(CASE_OUTPUT, &value);
    let call = session.before("PostToolUse");
    let hook = session.beats[call]
        .fired()
        .iter()
        .find(|fired| fired.point == "PostToolUse")
        .map(|fired| fired.input.clone())
        .expect("the end of the call");
    assert!(contains(hook.as_bytes(), value.as_bytes()));
    session.play(call);
    let flight = Flight::begin(&place.home, &hook);
    flight.until_answered(30);
    let held = Held::begin(&place.home, &value);
    held.still_waits();
    first.crash();
    held.end();
    flight.end();

    let mut search = Search {
        canary: &canary,
        token: "an-invented-token-of-no-grant".to_owned(),
        searched: 0,
    };
    search.bytes("the errors of the killed daemon", first.said().as_bytes());
    search.tree(&place.home, &[]);

    let api = read_api_file(&place.home).unwrap_or_else(|why| panic!("api.json reads: {why}"));
    let mut second = Running::start(&place, "daemon-2.err", Some(api.token.as_str()));
    let (logged, pages) = events(&place.home);
    assert!(
        count(&logged, "tool.finished") >= 1,
        "the log holds the end of a call that the killed daemon took"
    );
    second.stop();
    search.bytes("every event of the log", &pages);
    search.bytes(
        "the errors of the daemon started again",
        second.said().as_bytes(),
    );
    search.tree(&place.home, &[]);
}

/// Panics with a message that shows the value that it holds. A frame of its own in the backtrace.
#[inline(never)]
fn shows(value: Secret) {
    panic!("a step ends while it holds {value:?}");
}

/// Panics as it expects a step that fails and gives its value back. A frame of its own in the
/// backtrace.
#[inline(never)]
fn expects(value: Secret) {
    gives_back(value).expect("a step that gives its value back");
}

/// A step that fails and gives its value back.
fn gives_back(value: Secret) -> Result<(), Secret> {
    Err(value)
}

/// What the process of [`a_panic_of_a_thread_that_holds_a_value_is_said_without_it`] does: nothing
/// in a run of the tests. It is the daemon of its home until its standard input ends, by the
/// function that `hive daemon` runs, so its panics are said as that function has them said. Once it
/// serves, two of its threads panic, each with the value of [`GRANTED`] in its hands, and then one
/// that holds none, whose line comes once the report of the two is written.
#[test]
fn the_child_that_panics() {
    if std::env::var_os(PANICS_VAR).is_none() {
        return;
    }
    let home = PathBuf::from(std::env::var_os(HOME_VAR).expect("the home of the child"));
    let config = Config {
        home: home.clone(),
        until_stdin_ends: true,
        detached: false,
        dev: None,
    };
    let panics = thread::spawn(move || {
        let deadline = Deadline::after(WAIT);
        while read_api_file(&home).is_err() {
            assert!(!deadline.passed(), "the child serves within {WAIT:?}");
            pause(TICK);
        }
        let vault = hive::vault::open(&home, By::Helper)
            .unwrap_or_else(|why| panic!("the vault of the home opens: {why}"));
        let handle = Handle::try_from(GRANTED.to_owned()).expect("a handle");
        for (name, end) in [
            ("shows", shows as fn(Secret)),
            ("expects", expects),
            (LAST, |_| panic!("the report of the others is written")),
        ] {
            let value = vault
                .helper(&handle)
                .unwrap_or_else(|why| panic!("the value reads: {}", hive::vault::said(&why)));
            let ended = thread::Builder::new()
                .name(name.to_owned())
                .spawn(move || end(value))
                .unwrap_or_else(|why| panic!("a thread starts: {why}"))
                .join();
            assert!(ended.is_err(), "the thread {name} panics");
        }
    });
    listen::run(&config, Arc::new(SystemClock), Arc::new(SystemEntropy))
        .unwrap_or_else(|why| panic!("the child serves: {why}"));
    panics.join().expect("the threads of the child panic");
}

/// Whether a backtrace in `report` has the frame of the function `name`, which panicked as `said`
/// says: by its name, as in `12: canary::shows`, which may stand without its path, or by the line
/// of its panic, as a build that measures its coverage gives some functions another name.
fn has_frame(report: &str, name: &str, said: &str) -> bool {
    let line = said
        .split_once("canary.rs:")
        .and_then(|(_, place)| place.split_once(':'))
        .map(|(line, _)| format!("canary.rs:{line}"))
        .unwrap_or_else(|| panic!("the panic of {name} is said with its place"));
    report.lines().map(str::trim_start).any(|frame| {
        let named = frame.split_once(": ").is_some_and(|(at, path)| {
            at.parse::<usize>().is_ok() && path.rsplit("::").next() == Some(name)
        });
        named || (frame.starts_with("at ") && frame.contains(&line))
    })
}

/// The report of a panic of a thread that holds a value, as the daemon says a panic, holds the
/// value in no form, with the backtrace that the environment asks for.
#[test]
fn a_panic_of_a_thread_that_holds_a_value_is_said_without_it() {
    let canary = Canary::new(180, 2);
    let place = Place::new();
    let mut daemon = Running::start(&place, "daemon-1.err", None);
    let added = place.run(
        &[
            "secrets",
            "add",
            GRANTED,
            "--everywhere",
            "--delivery",
            "helper",
        ],
        &canary.values()[0],
        &[],
    );
    assert!(
        added.status.success(),
        "hive secrets add {GRANTED}: {}",
        shown(&added.stderr)
    );
    daemon.stop();

    let this = std::env::current_exe().unwrap_or_else(|why| panic!("this binary: {why}"));
    let output = place.root.join("child.out");
    let out = File::create(&output).unwrap_or_else(|why| panic!("child.out is made: {why}"));
    let mut child = Command::new(this);
    child
        .args(["--exact", "the_child_that_panics", "--nocapture"])
        .env(PANICS_VAR, "1")
        .env("RUST_BACKTRACE", "1")
        .stdout(out);
    let mut child = Running::served(child, &place, "child.err", None);
    let panicked = |name: &str| format!("hive daemon: the thread {name} panicked at ");
    let deadline = Deadline::after(WAIT);
    while !child.said().contains(&panicked(LAST)) {
        assert!(
            !deadline.passed(),
            "the panics are said as the daemon says them within {WAIT:?}; the standard error of the child:\n{}",
            shown(child.said().as_bytes())
        );
        pause(TICK);
    }
    child.stop();
    let report = child.said();
    for name in ["shows", "expects"] {
        let said = report
            .lines()
            .find(|line| line.starts_with(&panicked(name)));
        assert!(
            said.is_some_and(|said| has_frame(&report, name, said)),
            "the panic of the thread {name} is said, with its backtrace:\n{}",
            shown(report.as_bytes())
        );
    }
    let mut search = Search {
        canary: &canary,
        token: "an-invented-token-of-no-grant".to_owned(),
        searched: 0,
    };
    search.bytes("the report of the panics", report.as_bytes());
    let output = fs::read(&output).unwrap_or_else(|why| panic!("child.out reads: {why}"));
    search.bytes("the output of the child", &output);
    search.tree(&place.home, &[]);
}

/// What the spool keeps while no daemon runs, and what its drain sets aside, is readable by its
/// owner alone on the three systems (decision T191): the appended file of a harness, and a hook
/// that the daemon refused in the folder of the unread.
#[test]
fn what_the_spool_keeps_and_sets_aside_is_readable_by_its_owner_alone() {
    let place = Place::new();
    let mut daemon = set_aside(&place, br#"{"hook_event_name":"Stop"}"#, || ());
    assert!(
        owners_alone(&place.home.join("spool").join(RETIRED)) > 0,
        "the folder of the unread holds the hook that was set aside"
    );
    daemon.stop();
}

/// No value of the vault stands in a hook that the spool sets aside: a value that the shell of a
/// session printed gives way to its handle, also where it stands in JSON inside a string.
#[test]
fn no_planted_value_stands_in_a_hook_that_the_spool_sets_aside() {
    let canary = Canary::escaped(191);
    let place = Place::new();
    let printed: Vec<String> = canary.values().iter().map(|value| text(value)).collect();
    let body = json!({
        "hook_event_name": "PostToolUse",
        "tool_name": "Bash",
        "tool_input": { "command": CASE_COMMAND },
        "tool_response": { "stdout": printed.join(" "), "stderr": json!(printed).to_string() },
    })
    .to_string();
    assert_eq!(canary.search("the hook", body.as_bytes()).len(), 6);
    let stores = || guarded(&place, &canary);
    let mut daemon = set_aside(&place, body.as_bytes(), stores);
    daemon.stop();
    let found = canary
        .search_tree(&place.home, &[])
        .unwrap_or_else(|why| panic!("every file of the home reads: {why}"));
    assert!(found.is_empty(), "a planted value was found: {found:?}");
    let unread = files(&place.home.join("spool").join(RETIRED).join("unread"));
    let aside = fs::read(&unread[0]).unwrap_or_else(|why| panic!("what was set aside: {why}"));
    for handle in ESCAPED {
        assert!(contains(&aside, handle.as_bytes()), "it names {handle}");
    }
}

/// Stores the values of `canary` in the vault of the place, each under its handle of [`ESCAPED`].
fn guarded(place: &Place, canary: &Canary) {
    for (handle, value) in ESCAPED.iter().zip(canary.values()) {
        let added = place.run(&["secrets", "add", handle, "--everywhere"], value, &[]);
        assert!(
            added.status.success(),
            "hive secrets add {handle}: {}",
            canary.redacted(&added.stderr)
        );
    }
}

/// No value of the vault stands in a name that an event holds, whichever source gave it: the log
/// holds the handle there. Each value stands in each name in a session of its own.
#[test]
fn no_planted_value_stands_in_the_names_of_events() {
    let canary = Canary::escaped(1120);
    let place = Place::new();
    let mut daemon = Running::start(&place, "daemon-1.err", None);
    guarded(&place, &canary);
    let mut said: Vec<(String, Vec<u8>)> = Vec::new();
    for (n, value) in canary.values().iter().enumerate() {
        let name = text(value);
        let session = format!("019af463-8f9b-7005-8203-0a0b0c0d1e0{n}");
        let folder = format!("/srv/{name}/src");
        let hook = |point: &str, more: Value| {
            let mut hook = json!({
                "hook_event_name": point,
                "session_id": session,
                "cwd": folder,
                "prompt_id": format!("{session}-prompt"),
            });
            let hook = hook.as_object_mut().expect("an object");
            hook.extend(more.as_object().expect("an object").clone());
            json!(hook).to_string()
        };
        for body in [
            hook(
                "SessionStart",
                json!({ "source": "startup", "model": name }),
            ),
            hook(
                "UserPromptExpansion",
                json!({ "expansion_type": "slash_command", "command_name": name }),
            ),
            hook(
                "UserPromptSubmit",
                json!({ "prompt": format!("/{name} now") }),
            ),
            hook(
                "SubagentStart",
                json!({ "agent_id": "a1", "agent_type": name }),
            ),
            hook(
                "PreToolUse",
                json!({ "tool_name": format!("mcp__docs__{name}"), "tool_use_id": "t1", "tool_input": {} }),
            ),
            hook(
                "PostToolUse",
                json!({ "tool_name": format!("mcp__docs__{name}"), "tool_use_id": "t1", "tool_input": {}, "tool_response": {} }),
            ),
            hook(
                "PreToolUse",
                json!({ "tool_name": "Skill", "tool_use_id": "t2", "tool_input": { "skill": name } }),
            ),
            hook(
                "PostToolUse",
                json!({ "tool_name": "Skill", "tool_use_id": "t2", "tool_input": { "skill": name }, "tool_response": { "success": true } }),
            ),
            hook(
                "SubagentStop",
                json!({ "agent_id": "a1", "agent_type": name }),
            ),
            hook("StopFailure", json!({ "error": name })),
        ] {
            let (status, answer) = ask(&place.home, "POST", "/hooks/claude-code", body.as_bytes());
            assert_eq!(status, 200, "a hook of the session {n}");
            said.push(("the answer to a hook".to_owned(), answer));
        }
        let line = json!({
            "session_id": session,
            "cwd": folder,
            "model": { "id": name, "display_name": name },
            "workspace": { "current_dir": folder, "project_dir": folder },
        });
        for shown in handed_in(&place, &session, &line) {
            said.push(("the output of the status line".to_owned(), shown.stdout));
            said.push(("the errors of the status line".to_owned(), shown.stderr));
        }
        let logs = telemetry(&session, "a prompt", &name)
            .replace("a-model", &json_text(&name))
            .replace("canary-request", &format!("{session}-side"));
        // The event of a request names its model, and is written where the request names its tokens.
        let mut logs: Value = serde_json::from_str(&logs).expect("the telemetry is JSON");
        let request = &mut logs["resourceLogs"][0]["scopeLogs"][0]["logRecords"][3]["attributes"];
        let request = request.as_array_mut().expect("the request of a model");
        request.extend(TOKENS.map(|key| json!({ "key": key, "value": { "stringValue": "12" } })));
        let logs = logs.to_string();
        let (status, answer) = ask(
            &place.home,
            "POST",
            "/telemetry/claude-code/v1/logs",
            logs.as_bytes(),
        );
        assert!(
            (200..300).contains(&status),
            "the telemetry of the session {n}"
        );
        said.push(("the answer of the receiver of telemetry".to_owned(), answer));
        let body = hook("SessionEnd", json!({ "reason": "other" }));
        let (status, _) = ask(&place.home, "POST", "/hooks/claude-code", body.as_bytes());
        assert_eq!(status, 200, "the end of the session {n}");
        transcribed(&place, n, &name);
    }
    until_logged(&place.home, "session.ended", canary.values().len());
    let projects = place.projects.to_str().expect("UTF-8");
    let imported = place.run(&["import", "transcripts", projects], b"", &[]);
    assert!(
        imported.status.success(),
        "hive import transcripts: {}",
        canary.redacted(&imported.stderr)
    );
    said.push(("the output of the import".to_owned(), imported.stdout));
    said.push(("the errors of the import".to_owned(), imported.stderr));
    let (logged, pages) = events(&place.home);
    for (handle, value) in ESCAPED.iter().zip(canary.values()) {
        let kinds: Vec<&str> = logged
            .iter()
            .filter(|event| event["data"].to_string().contains(handle))
            .filter_map(|event| event["kind"].as_str())
            .collect();
        for kind in NAMED {
            assert!(
                kinds.contains(&kind),
                "an event {kind} names {handle}, and these do: {kinds:?}; the log: {}",
                canary.redacted(&pages)
            );
        }
        for source in ["transcript_import", "telemetry"] {
            let read: Vec<&str> = logged
                .iter()
                .filter(|event| event["source"] == source)
                .filter(|event| event["data"].to_string().contains(handle))
                .filter_map(|event| event["kind"].as_str())
                .collect();
            assert!(
                read.contains(&"model_request.completed"),
                "a request of the source {source} names {handle} as its model, and these events do: {read:?}"
            );
        }
        assert!(
            !contains(&pages, value),
            "the log holds the value of {handle}"
        );
    }
    daemon.stop();
    said.push(("every event of the log".to_owned(), pages));
    said.push((
        "the errors of the daemon".to_owned(),
        daemon.said().into_bytes(),
    ));
    for (place, bytes) in &said {
        let found = canary.search(place, bytes);
        assert!(found.is_empty(), "a planted value was found: {found:?}");
    }
    let found = canary
        .search_tree(&place.home, &[])
        .unwrap_or_else(|why| panic!("every file of the home reads: {why}"));
    assert!(found.is_empty(), "a planted value was found: {found:?}");
}

/// Writes the transcript of the session `n` of its own, in a folder, with a model and with a tool that
/// each hold `name`, below the folder that the importer follows.
fn transcribed(place: &Place, n: usize, name: &str) {
    let session = format!("019af463-8f9b-7005-8203-0a0b0c0d2e0{n}");
    let line = |at: usize, kind: &str, message: Value| {
        let line = json!({
            "type": kind,
            "uuid": format!("019af463-8f9b-7005-8203-0a0b0c0d3e{n}{at}"),
            "parentUuid": null,
            "isSidechain": false,
            "sessionId": session,
            "promptId": format!("{session}-prompt"),
            "requestId": format!("{session}-request"),
            "cwd": format!("/srv/{name}/src"),
            "timestamp": format!("2030-01-07T08:00:0{at}.000Z"),
            "userType": "external",
            "entrypoint": "cli",
            "version": "2.1.332",
            "message": message,
        });
        format!("{line}\n")
    };
    let call = json!({ "type": "tool_use", "id": "t1", "name": format!("mcp__docs__{name}"), "input": {} });
    let lines = [
        line(1, "user", json!({ "role": "user", "content": "a prompt" })),
        line(
            2,
            "assistant",
            json!({
                "id": format!("{session}-message"),
                "type": "message",
                "role": "assistant",
                "model": name,
                "content": [call],
                "stop_reason": "tool_use",
                "usage": { "input_tokens": 3, "output_tokens": 5 },
            }),
        ),
        line(
            3,
            "user",
            json!({ "role": "user", "content": [{ "type": "tool_result", "tool_use_id": "t1", "content": "done" }] }),
        ),
    ];
    let folder = place.projects.join("shop");
    fs::create_dir_all(&folder).unwrap_or_else(|why| panic!("a folder is made: {why}"));
    fs::write(folder.join(format!("{session}.jsonl")), lines.concat())
        .unwrap_or_else(|why| panic!("a transcript is written: {why}"));
}

/// `text` as a string of JSON holds it, without its quotation marks.
fn json_text(text: &str) -> String {
    let whole = json!(text).to_string();
    whole[1..whole.len() - 1].to_owned()
}

/// Spools `body` as a hook of [`RETIRED`] through the shim while no daemon runs, as the harness
/// runs it, once a daemon that started, stood through `before_it_stops` and stopped left the seed of
/// the stamps, and holds the appended file of the harness readable by its owner alone. Then starts a
/// daemon, whose drain refuses the hook and sets it aside, and gives it once the drain is done with
/// the folder of the harness: the hook stands in the folder of the unread under its own name, not
/// under the name of its writing (`<name>.new`), and no segment is left beside it.
fn set_aside(place: &Place, body: &[u8], before_it_stops: impl FnOnce()) -> Running {
    let mut first = Running::start(place, "daemon-1.err", None);
    before_it_stops();
    let before = read_api_file(&place.home)
        .map(|api| api.token.as_str().to_owned())
        .ok();
    first.stop();
    let shim = place.run(&["hook", RETIRED], body, &[]);
    assert!(
        shim.status.success() && shim.stdout.is_empty(),
        "the shim ends with 0 and answers nothing while no daemon runs"
    );
    let folder = place.home.join("spool").join(RETIRED);
    assert!(
        owners_alone(&folder) > 0,
        "the shim kept the hook in the appended file of the harness"
    );
    let second = Running::start(place, "daemon-2.err", before.as_deref());
    let unread = folder.join("unread");
    let settled = || {
        unread.is_dir()
            && !files(&unread).is_empty()
            && files(&folder).iter().all(|file| {
                file.starts_with(&unread) && file.extension().is_none_or(|ending| ending != "new")
            })
    };
    let deadline = Deadline::after(WAIT);
    while !settled() {
        assert!(
            !deadline.passed(),
            "the drain set the refused hook aside within {WAIT:?}"
        );
        pause(TICK);
    }
    second
}

/// Holds every file under `root` readable by its owner alone, as the vault judges a file that
/// holds a secret (decision T179, `vault/files.rs`): on the systems that have file modes no bit
/// of its group or of others, on macOS no entry of an access list beside the mode that lets
/// another read it, and on Windows no ACE that lets a SID other than its owner, the user and
/// SYSTEM read its data. Every folder under `root` is one that no other user may write into, and
/// on the systems that have file modes one of the mode `0700`. Gives the count of the files.
fn owners_alone(root: &Path) -> usize {
    let mut judged = 0;
    for file in files(root) {
        if let Err(error) = HomeFiles.read(&file) {
            panic!(
                "{} is readable by its owner alone: {:?}",
                file.display(),
                error.kind()
            );
        }
        judged += 1;
    }
    for folder in folders(root) {
        assert!(
            !others_may_write(&folder)
                .unwrap_or_else(|why| panic!("the rights of {} read: {why}", folder.display())),
            "no other user may write into {}",
            folder.display()
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(&folder)
                .unwrap_or_else(|why| panic!("{} is there: {why}", folder.display()))
                .permissions()
                .mode();
            assert_eq!(
                mode & 0o777,
                0o700,
                "only its owner reads {}",
                folder.display()
            );
        }
    }
    judged
}

/// The segment of a handle in a path of the API: every byte but `A-Z a-z 0-9 - . _ ~` escaped.
fn segment(handle: &str) -> String {
    handle
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// The search of the suite fails where a place holds a value, and names the place and the form.
#[test]
fn the_search_of_the_suite_names_the_place_of_a_value() {
    let canary = Canary::new(180, 1);
    let mut search = Search {
        canary: &canary,
        token: "an-invented-token-of-no-grant".to_owned(),
        searched: 0,
    };
    search.bytes("a place without a value", b"nothing here");
    let planted = [b"before ".as_slice(), &canary.values()[0], b" after"].concat();
    let found: Vec<Found> = canary.search("a place of the test", &planted);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].place, "a place of the test");
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        search.bytes("a place with the token", b"an-invented-token-of-no-grant");
    }));
    assert!(failed.is_err(), "the token is found");
    let encoded = forms_of(b"an-invented-token-of-no-grant")
        .into_iter()
        .find(|(form, _)| *form == "hex")
        .expect("a form in hex")
        .1;
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        search.bytes("a place with the token in hex", &encoded);
    }));
    assert!(failed.is_err(), "the token is found in another form");
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        search.bytes("a line that cut the token", b"an-invented-token-of");
    }));
    assert!(failed.is_err(), "a token that was cut is found");
    let made = Home::new("canary-names").unwrap_or_else(|why| panic!("a folder: {why}"));
    let named = made.folder().join(text(&canary.values()[0]));
    fs::write(&named, b"nothing here").unwrap_or_else(|why| panic!("a file: {why}"));
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        search.tree(made.folder(), &[]);
    }));
    let words = failed.expect_err("a value in the name of a file is found");
    let words = words
        .downcast_ref::<String>()
        .expect("the words of a panic");
    assert!(
        words.contains("the name of a file")
            && canary.search("the words", words.as_bytes()).is_empty(),
        "a value in the name of a file is told without it"
    );
    let shown = canary.redacted(&planted);
    assert!(
        canary.search("the words", shown.as_bytes()).is_empty()
            && shown.starts_with("before <value 0, plain> after"),
        "the words of an assertion put the value out of sight"
    );
}
