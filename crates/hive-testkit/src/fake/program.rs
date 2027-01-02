//! The program `hive-fake-harness`: one session of the fake harness, or one of its three shims.
//!
//! The command line, the environment and the exit codes are in `args.rs` of the library.
//!
//! A session reads its script from the installed harness, plays it on an engine through the wire,
//! and gives the engine what comes on its standard input. It writes the line of its process under
//! `running/` as it starts, and removes it as it ends.
//!
//! Where a conductor is named, the session asks it for each place before it plays the place, and
//! tells it when the place is done. A place is done when the engine went past every step of it,
//! and its count under `said/` is written before the conductor hears so. The session ends as soon
//! as the conductor says that the play is over, with 0, or as soon as its connection to the
//! conductor ends, with 4, whatever it is doing: so no session outlives the runner that conducts
//! it. A session that ends inside a place, by a stop, says nothing of that place to the conductor.
//!
//! The end of its script comes first. Once the engine came to the end of the script, past its step
//! `end` or past its last step, the process ends with the exit code of the script, whichever
//! thread ends it. The thread that hears the conductor would else end it with 0 where the
//! conductor says that the play is over, as it does once it heard that the last place is done,
//! before the session ended with the code of its script. Where what the last step says cannot be
//! written, the process ends with 1 in place of that code, as where any write fails (Nothing it
//! writes unwinds), whichever thread ends it. The last step writes its stream, its transcript and
//! its telemetry, and then its count under `said/`, under the lock of standard output, which the
//! end of a session waits for (The commands of a session end with it), and keeps a failure before
//! it lets the lock go. The thread that hears the conductor reads the code after that wait, so
//! that a failure that came within it is the code; one that came after it came after the end.
//!
//! # Nothing it writes unwinds
//!
//! The program writes with no macro that panics where the write fails, and clippy refuses
//! `print!`, `println!`, `eprint!` and `eprintln!` in it and in every module of the fake harness.
//! A thread that unwound between the end of the process and its exit would leave the process
//! parked, its line under `running/` gone: a reader of the standard error that went away, as the
//! process of a test that died, does not keep a session alive. So a message on standard error that
//! cannot be written is let go. What the program has to write ends the process with 1 where it
//! cannot be written: the answer to `--version`, the question for it or the start of a session in
//! the journal, the line under `running/` as the session starts, the stream, a line of the
//! transcript, the count under `said/`, and a line of its standard input in the journal and in
//! the line under `running/`, and the answer to a line of its standard input. A line of its standard
//! input that its dialect refuses ends it with 1 as well, and names the line.
//!
//! # Standard input, one line at a time
//!
//! A thread of the session reads its standard input as it comes and writes each line in the
//! journal at once, so that the journal holds a line before the session acts on it. Where the
//! dialect of the session refuses a line, as Claude Code refuses a line of its stream that it
//! cannot read ([`claude::stream::input`]), the thread reads nothing after it, and sends the
//! refusal in its place, as for a line that cannot be written. Where the dialect answers a line at
//! once, as Claude Code answers a request on its stream, the thread writes the answer on the
//! standard output next. The journal and the line under `running/` are the record of what reached the harness, which a live play
//! waits on and the suite of an adapter reads. So a line that cannot be written in them comes to
//! the session as that failure, in the place of the line, and the session ends with 1 where it
//! next looks for a line: where its script waits, or where it waits for the grant of its
//! conductor. The thread reads nothing after it. The session
//! takes those lines in their order, one at a time, and each only where it waits: where its script
//! waits for one, and, for a stop, also where it waits for the grant of its conductor. After a
//! line it plays on to its next wait before it takes the next. So a line comes to the engine where
//! the harness in memory gives it (`install::Memory`, which plays each line to the next wait
//! before the next line comes), whatever the time that it took on the pipe: a steer followed at
//! once by a stop plays the steer first, as the step that waits for the steer takes it, and the
//! stop comes after. A session that took every line that came at once would give the engine the
//! stop before the step that waits for the steer, and a stop that no step awaits ends the session
//! at once.
//!
//! A stop is taken where the session waits for its grant as well, since a conductor that plays a
//! plan sends a stop that no wait takes to a session that waits for the grant of its next place,
//! and grants that place to no one: the session ends there, as on the bench. A follow-up or an
//! interrupt that comes there stays for the next wait of the script, and a stop behind it stays
//! behind it.
//!
//! # The commands of a session end with it
//!
//! A command hook or the status line that still runs as the session ends, as the conductor ends
//! it, is ended with the session ([`carry::Commands`]): a process that the session started holds
//! the standard output of the session open on Windows, and a reader of that output would wait for
//! it. The answer of such a command goes to no one once its session ended. The session goes on as
//! soon as its command ends, so the end holds the standard output of the session before it ends
//! the command: nothing that the session says after its end reaches that output.
//!
//! The end waits for that output for a second at the most (`END_WAIT`), or as long as the variable
//! `HIVE_FAKE_END_WAIT_MS` says, which a test sets far past what a thread, of the test or of the
//! end, takes on a loaded machine. A line that the session writes as its conductor ends it is
//! ended first, since a reader that reads takes it at once. A reader that holds the output open
//! and does not read it would hold that line, and the end with it, for ever: the process then ends
//! after the bound, and its line ends where the pipe took no more of it. What the end says on
//! standard error, where the conductor is gone, is said by a thread of its own, beside the one that
//! holds the output, so that an output that is held does not keep it from its reader; the end
//! waits for both within the one bound.
//!
//! # An orphan
//!
//! A step `Orphan` starts the program as `orphan start <file>`, which starts it again as `orphan
//! stay <file>` and ends: the orphan runs on after its session, until it is killed. The session
//! waits for the process between, so the orphan has written its id in its file once the step is
//! said (`crate::fake::orphan`).
//!
//! # The settings of a start
//!
//! Where a start names a file with `--settings`, the commands of it run beside the command hook of
//! the variables at each point that the script says, and before each tool call besides
//! (`crate::fake::claude::Asking`). The session waits for each and acts on its answer
//! (`crate::fake::claude::settings`).
//!
//! A shim reads its standard input to its end, sends it to its server, and prints the answer. The
//! shim `env` sends its environment and its words with it, and prints the names of its variables
//! (`args.rs`).

#![deny(clippy::print_stdout, clippy::print_stderr)]

use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use hive_testkit::fake::args::{self, Role, Vars};
use hive_testkit::fake::carry::{self, Carry, Commands, Ran, Wire};
use hive_testkit::fake::claude::settings::{Settings, Shells, Waited};
use hive_testkit::fake::claude::stream::KeySource;
use hive_testkit::fake::claude::{self, Claude};
use hive_testkit::fake::dialect::{Dialect, Started};
use hive_testkit::fake::engine::{Came, Engine, Next, Surface};
use hive_testkit::fake::install::{self, Installed, Reached};
use hive_testkit::fake::native::Native;
use hive_testkit::fake::orphan;
use hive_testkit::fake::script::Step;
use hive_testkit::runner::conductor::{Ask, Grant};

/// The exit code of a session that failed to say what it does.
const FAILED: i32 = 1;
/// The exit code of a command line or an environment that the program does not take.
const USAGE: i32 = 2;
/// The exit code of a session that the installed harness has no script for.
const NO_SCRIPT: i32 = 3;
/// The exit code of a session whose conductor is gone.
const CONDUCTOR_GONE: i32 = 4;

/// How long a shim waits for each part of the answer of its server. The harness that runs the
/// shim bounds it by its own wait for the hook, and kills it after that.
const SHIM_WAIT: Duration = Duration::from_secs(60);

/// How long a session waits to connect to its conductor.
const CONNECT_WAIT: Duration = Duration::from_secs(10);

/// How long the end of a session that its conductor ended waits to hold its standard output and
/// to say why it ends (the module doc), where [`args::END_WAIT_MS`] sets no other wait: a line
/// under way to a reader that reads goes into the pipe at once, so far past what that takes. Only
/// a reader that holds an output open and does not read it makes the end wait it out.
const END_WAIT: Duration = Duration::from_secs(1);

/// The most bytes that a shim reads on its standard input, and of one line that a session reads
/// on its own.
const INPUT_MOST: u64 = 16 * 1024 * 1024;

/// The most bytes of one line that a session reads from its conductor: a grant is a few dozen. A
/// line past it, which only a broken conductor says, ends the session as a conductor that is gone
/// does, since the line that follows it cannot be found without reading the rest of it.
const GRANT_MOST: u64 = 64 * 1024;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args::role(&args) {
        Ok(Role::Session(flags)) => session(&flags),
        Ok(Role::ShimHook(address)) => shim(&address, Surface::HookCommand),
        Ok(Role::ShimStatusLine(address)) => shim(&address, Surface::StatusLine),
        Ok(Role::ShimEnv(address, words)) => shim_env(&address, &words),
        Ok(Role::OrphanStart(file, new_session)) => match orphan::between(&file, new_session) {
            Ok(()) => 0,
            Err(why) => refused(FAILED, &why),
        },
        Ok(Role::OrphanStay(file)) => refused(FAILED, &orphan::stay(&file)),
        Err(why) => refused(USAGE, &why),
    };
    let _ = io::stdout().flush();
    std::process::exit(code)
}

/// Says why on standard error, and gives the exit code.
fn refused(code: i32, why: &str) -> i32 {
    note(&format!("hive-fake-harness: {why}"));
    code
}

/// Says why a line of standard input could not be written or was refused, and gives 1: the end of
/// a session that looks for a line and finds that failure in its place (the module doc).
fn unwritten(why: &str) -> i32 {
    refused(FAILED, why)
}

/// Writes one line on standard error in one write, and lets it go where the write fails: it is a
/// message, and its reader may be gone (the module doc, Nothing it writes unwinds).
fn note(line: &str) {
    let _ = io::stderr().write_all(format!("{line}\n").as_bytes());
}

/// The dialect that the variables name.
fn dialect(vars: &Vars) -> Result<Box<dyn Dialect>, String> {
    match vars.get(args::DIALECT).as_deref() {
        None | Some("native") => Ok(Box::new(Native)),
        Some(claude::HARNESS) => Ok(Box::new(Claude)),
        Some(other) => Err(format!(
            "{} names the dialect `{other}`, and this build has the dialects `native` and `{}`",
            args::DIALECT,
            claude::HARNESS
        )),
    }
}

/// The hooks that a start gives its session with `--settings`, with what a command of them needs to
/// start.
struct Given {
    settings: Settings,
    /// Whether the session says on its stream that a hook began and how it ended.
    says: bool,
    project: String,
    shells: Shells,
}

impl Given {
    /// The commands that run for this input of a hook, each with its own wait.
    fn commands(&self, input: &[u8]) -> Result<Vec<Waited>, String> {
        self.settings.waited(input, &self.project, &self.shells)
    }
}

/// Reads the settings that a start names, where it names any that have hooks.
fn given(started: &Started) -> Result<Option<Given>, String> {
    let Some(file) = &started.settings else {
        return Ok(None);
    };
    let settings = Settings::given(Path::new(file))?;
    settings.only_waited()?;
    if !settings.has_hooks() {
        return Ok(None);
    }
    let folder = std::env::current_dir()
        .map_err(|error| format!("the folder of the session could not be read: {error}"))?;
    Ok(Some(Given {
        settings,
        says: started.hook_events,
        project: folder.display().to_string(),
        shells: Shells::find(),
    }))
}

/// One session, to its exit code.
fn session(flags: &[String]) -> i32 {
    let vars = match Vars::of_this_program() {
        Ok(vars) => vars,
        Err(why) => return refused(USAGE, &why),
    };
    let dialect = match dialect(&vars) {
        Ok(dialect) => dialect,
        Err(why) => return refused(USAGE, &why),
    };
    let started = match dialect.started(flags) {
        Ok(started) => started,
        Err(why) => return refused(USAGE, &why),
    };
    let installed = vars
        .os(args::HOME)
        .map(|folder| Installed::at(folder.into()));
    let version = installed.as_ref().and_then(Installed::version);
    let what = install::what_of(flags);
    if started.version_only {
        if let Some(installed) = &installed
            && let Err(error) = installed.reach(&Reached {
                session: String::new(),
                version: version.clone(),
                what,
            })
        {
            return refused(
                FAILED,
                &format!(
                    "the question for the version could not be written in the journal: {error}"
                ),
            );
        }
        let name = dialect.harness();
        let printed = match version {
            Some(version) => format!("{name} {version}\n"),
            None => format!("{name}\n"),
        };
        let mut out = io::stdout().lock();
        return match out.write_all(printed.as_bytes()).and_then(|()| out.flush()) {
            Ok(()) => 0,
            Err(error) => refused(
                FAILED,
                &format!("the version could not be printed: {error}"),
            ),
        };
    }
    if vars.os(args::CASE).is_some() {
        return case(flags, &vars);
    }
    let Some(installed) = installed else {
        return refused(
            USAGE,
            &format!("{} names no folder of an installed harness", args::HOME),
        );
    };
    let session = match started.id() {
        Ok(session) => session,
        Err(why) => return refused(USAGE, &why),
    };
    // The start is in the journal before the session plays, or the session does not play: the
    // installed harness reads the start of a process from the journal.
    if let Err(error) = installed.reach(&Reached {
        session: session.clone(),
        version: version.clone(),
        what,
    }) {
        return refused(
            FAILED,
            &format!("the start of the session could not be written in the journal: {error}"),
        );
    }
    let mut script = match installed.script(&session) {
        Ok(script) => script,
        Err(why) => return refused(NO_SCRIPT, &why),
    };
    // A process says the version that it started with on every surface, as its start in the
    // journal and its line under `running/` say it, whatever version its script names: a harness
    // reports the version of the program that runs.
    script.version.clone_from(&version);
    let given = match given(&started) {
        Ok(given) => given,
        Err(why) => return refused(USAGE, &why),
    };
    let (ends, mut surfaces) = match args::ends(&|name| vars.get(name)) {
        Ok(ends) => ends,
        Err(why) => return refused(USAGE, &why),
    };
    let end_wait = match args::end_wait(&|name| vars.get(name)) {
        Ok(wait) => wait.unwrap_or(END_WAIT),
        Err(why) => return refused(USAGE, &why),
    };
    if given.is_some() && !surfaces.0.contains(&Surface::HookCommand) {
        // The surfaces stand in the order in which a step says them.
        surfaces.0.push(Surface::HookCommand);
        surfaces
            .0
            .sort_by_key(|surface| Surface::ALL.iter().position(|one| one == surface));
    }
    let going_on = if started.goes_on() {
        installed.said(&session)
    } else {
        0
    };
    // A headless start of Claude Code whose output is the stream plays in the dialect that writes
    // it, with the source of its key read here, so that no dialect reads the environment. The
    // standard input is read in the same dialect.
    let (dialect, reader): (Box<dyn Dialect>, Box<dyn Dialect>) =
        if dialect.harness() == claude::HARNESS && claude::stream::speaks(&started) {
            let key = KeySource::of(vars.os(claude::stream::KEY).as_deref());
            let states = vars.os(claude::stream::STATES);
            let stream = claude::stream::Stream::new(started, key)
                .telling(claude::stream::tells_states(states.as_deref()));
            let reader = stream.reader();
            (Box::new(stream), Box::new(reader))
        } else {
            match self::dialect(&vars) {
                Ok(reader) => (dialect, reader),
                Err(why) => return refused(USAGE, &why),
            }
        };
    // Only a start that names hooks has some that hold a call.
    let dialect: Box<dyn Dialect> = if given.is_some() {
        Box::new(claude::Asking(dialect))
    } else {
        dialect
    };
    let mut engine = Engine::new(script, dialect, surfaces).going_on_at(going_on);
    let running = Arc::new(Running {
        installed: installed.clone(),
        session: session.clone(),
        version,
        state: Mutex::new(RunState::default()),
    });
    if let Err(error) = running.start() {
        return refused(
            FAILED,
            &format!("the session could not say that it runs: {error}"),
        );
    }
    let wire = Wire::new(ends);
    let commands = wire.commands();
    let (events, taken) = mpsc::channel();
    let mut conductor = None;
    if let Some(address) = vars.get(args::CONDUCTOR) {
        match Conductor::connect(
            &address,
            events.clone(),
            &running,
            commands.clone(),
            end_wait,
        ) {
            Ok(connected) => conductor = Some(connected),
            Err(why) => {
                running.end();
                return refused(CONDUCTOR_GONE, &why);
            }
        }
    }
    read_input(events, &running, reader);
    let code = Session {
        engine: &mut engine,
        wire,
        given,
        events: taken,
        conductor,
        installed: &installed,
        running: &running,
        session: &session,
        lines: VecDeque::new(),
        go: None,
    }
    .play();
    // A command runs only while the session waits for its answer, so none runs now: this keeps
    // any from starting while the process ends.
    commands.end();
    if running.end() {
        return code;
    }
    // The conductor ended the session first, and the thread that heard it ends the process.
    loop {
        thread::park();
    }
}

/// A case of Claude Code, in the place of a script, to its exit code (`claude/play.rs`). It runs
/// in the folder of the process, and reads its standard input for the answer to its question of
/// trust alone.
fn case(flags: &[String], vars: &Vars) -> i32 {
    let folder = match std::env::current_dir() {
        Ok(folder) => folder,
        Err(error) => {
            return refused(
                FAILED,
                &format!("the folder of the session could not be read: {error}"),
            );
        }
    };
    let setup = match claude::play::setup(flags, &|name| vars.get(name), &folder) {
        Ok(setup) => setup,
        Err(why) => return refused(USAGE, &why),
    };
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let mut out = io::stdout();
    claude::play::play(setup, &mut input, &mut out)
}

/// The process of a session as its line under `running/` shows it, which the threads of the
/// process share: the one that ends it first removes the line, and no thread writes it after.
struct Running {
    installed: Installed,
    session: String,
    version: Option<String>,
    state: Mutex<RunState>,
}

/// What the line of a process shows and whether the process ended.
#[derive(Default)]
struct RunState {
    sent: Vec<String>,
    ended: bool,
    /// The exit code of the script, once the engine came to its end, or 1 where what the last step
    /// says could not be written: the process ends with it, whichever thread ends it (the module
    /// doc).
    script_ended: Option<i32>,
}

impl Running {
    fn state(&self) -> std::sync::MutexGuard<'_, RunState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn line(&self, state: &RunState) -> String {
        install::running_line(&self.session, self.version.as_deref(), &state.sent)
    }

    /// Writes the line of the process as it starts.
    fn start(&self) -> io::Result<()> {
        let state = self.state();
        self.installed.run(&self.session, &self.line(&state))
    }

    /// Writes a line of standard input in the journal, and in the line of the process while it
    /// runs. It gives where the line could not be written, and why.
    fn sent(&self, text: String) -> Result<(), String> {
        self.installed
            .reach(&Reached {
                session: self.session.clone(),
                version: self.version.clone(),
                what: text.clone(),
            })
            .map_err(|error| format!("in the journal: {error}"))?;
        let mut state = self.state();
        if !state.ended {
            state.sent.push(text);
            self.installed
                .run(&self.session, &self.line(&state))
                .map_err(|error| format!("in the line of the process under running/: {error}"))?;
        }
        Ok(())
    }

    /// Ends the process: removes its line, and gives whether this call ended it.
    fn end(&self) -> bool {
        let mut state = self.state();
        if state.ended {
            return false;
        }
        state.ended = true;
        self.installed.ran(&self.session);
        true
    }

    /// The engine came to the end of the script, with this exit code.
    fn script_ended(&self, code: i32) {
        self.state().script_ended.get_or_insert(code);
    }

    /// What the session had to write could not be written. Where the engine came to the end of
    /// the script, the process ends with 1 from now on, in place of the code of the script.
    fn unwritten(&self) {
        let mut state = self.state();
        if state.script_ended.is_some() {
            state.script_ended = Some(FAILED);
        }
    }

    /// The exit code of the script, where the engine came to its end.
    fn script_code(&self) -> Option<i32> {
        self.state().script_ended
    }
}

/// What comes to a session from outside while it plays.
enum Event {
    /// What came on its standard input.
    Input(Input),
    /// The conductor grants this place.
    Go(u64),
}

/// What comes on the standard input of a session, as the session takes it: one at a time, where
/// it waits (the module doc).
enum Input {
    /// A line that its dialect takes.
    Came(Came),
    /// The end of its standard input.
    Ended,
    /// A line that could not be written in the journal, in the line of the process or in its
    /// answer on the standard output, or that the dialect refuses, and the whole message of why:
    /// the session ends with 1 where it next looks for a line (the module doc).
    Unwritten(String),
}

/// Reads the standard input of a session on a thread of its own, as it comes, in the dialect of the
/// session: it writes each line in the journal, writes what the dialect answers to it at once on
/// the standard output, and sends what the dialect takes of it to the session, which takes it
/// where it waits. A line that it cannot write, that the dialect refuses, or whose answer it
/// cannot write, is the last that it reads, and it sends the failure in its place.
fn read_input(events: Sender<Event>, running: &Arc<Running>, reader: Box<dyn Dialect>) {
    let running = Arc::clone(running);
    thread::spawn(move || {
        let mut input = io::stdin().lock();
        loop {
            let mut line = Vec::new();
            match input.by_ref().take(INPUT_MOST).read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => {
                    let _ = events.send(Event::Input(Input::Ended));
                    return;
                }
                Ok(_) => {}
            }
            let text = String::from_utf8_lossy(&line)
                .trim_end_matches(['\r', '\n'])
                .to_owned();
            if text.is_empty() {
                continue;
            }
            let not_written =
                |why: &str| format!("a line of the standard input could not be written {why}");
            if let Err(why) = running.sent(text.clone()) {
                let _ = events.send(Event::Input(Input::Unwritten(not_written(&why))));
                return;
            }
            if let Some(why) = reader.refuses(&line) {
                let why =
                    format!("a line of the standard input that it cannot read, {text:?}: {why}");
                let _ = events.send(Event::Input(Input::Unwritten(why)));
                return;
            }
            if let Some(reply) = reader.replies(&line) {
                let mut out = io::stdout().lock();
                if let Err(error) = out.write_all(&reply).and_then(|()| out.flush()) {
                    let why =
                        not_written(&format!("in its answer on the standard output: {error}"));
                    let _ = events.send(Event::Input(Input::Unwritten(why)));
                    return;
                }
            }
            if let Some(came) = reader.takes(&line)
                && events.send(Event::Input(Input::Came(came))).is_err()
            {
                return;
            }
        }
    });
}

/// The connection of a session to its conductor: one socket, which the session writes on and a
/// thread of its own reads. It is shared, and never cloned: on Windows a clone of a socket is
/// inherited by every process that the session starts while it is open, such as a command hook,
/// and a hook that ran on after the session would hold the connection open, so that the
/// conductor would not see the session end.
struct Conductor {
    stream: Arc<TcpStream>,
}

impl Conductor {
    /// Connects to the conductor, and reads what it says on a thread of its own. That thread
    /// ends the process with 0 where the conductor says that the play is over, and with
    /// [`CONDUCTOR_GONE`] where the connection ends or says a line past [`GRANT_MOST`], unless the
    /// session ended first, and with the code of the script where the engine came to its end. It
    /// holds the standard output of the session from then on, within `end_wait` ([`END_WAIT`]
    /// where [`args::END_WAIT_MS`] sets no other, [`held_at_the_end`]), and ends the command that
    /// the session runs then before it ends the process (the module doc). Nothing that it does
    /// from the end of the process to its exit can unwind or wait without a bound.
    fn connect(
        address: &str,
        events: Sender<Event>,
        running: &Arc<Running>,
        commands: Commands,
        end_wait: Duration,
    ) -> Result<Self, String> {
        let at: SocketAddr = address
            .parse()
            .map_err(|_| format!("{} holds no address: `{address}`", args::CONDUCTOR))?;
        let stream = TcpStream::connect_timeout(&at, CONNECT_WAIT)
            .map_err(|error| format!("no conductor at {at}: {error}"))?;
        // The session writes that a place is done and then that it is ready for the next one,
        // with no read between them. With Nagle's algorithm on, the line that it is ready waits
        // until the conductor acknowledges the line before it, and a system that delays its
        // acknowledgement holds every place that long: about 35 ms a place under WSL. A session
        // on a connection that keeps the delay still plays, only slower.
        if let Err(error) = stream.set_nodelay(true) {
            note(&format!(
                "hive-fake-harness: the connection to the conductor at {at} keeps Nagle's algorithm, so each place may wait for the acknowledgement of the one before: {error}"
            ));
        }
        let stream = Arc::new(stream);
        let reading = Arc::clone(&stream);
        let running = Arc::clone(running);
        thread::spawn(move || {
            let mut lines = BufReader::new(&*reading);
            let code = loop {
                let mut line = Vec::new();
                match Read::take(&mut lines, GRANT_MOST).read_until(b'\n', &mut line) {
                    Ok(_) if line.ends_with(b"\n") => {}
                    // The end of the connection, a read that failed, or a line past its bound.
                    Ok(_) | Err(_) => break CONDUCTOR_GONE,
                }
                match serde_json::from_slice::<Grant>(&line) {
                    Ok(Grant::Go { turn_of }) => {
                        if events.send(Event::Go(turn_of)).is_err() {
                            return;
                        }
                    }
                    Ok(Grant::End) => break 0,
                    Err(error) => note(&format!(
                        "hive-fake-harness: the conductor said a line that does not read, and it is skipped: {error}"
                    )),
                }
            };
            if running.end() {
                let why = (code == CONDUCTOR_GONE && running.script_code().is_none()).then(|| {
                    format!(
                        "hive-fake-harness: the conductor is gone, and {} ends",
                        running.session
                    )
                });
                held_at_the_end(why, end_wait);
                // The session may wait for a command, which would hold its standard output open.
                commands.end();
                // Read after the wait for the standard output, which the last step holds while it
                // writes: a failure of it that came within that wait is the code (the module doc).
                std::process::exit(running.script_code().unwrap_or(code));
            }
        });
        Ok(Self { stream })
    }

    /// Says one line to the conductor.
    fn say(&self, ask: &Ask) -> io::Result<()> {
        let text = serde_json::to_string(ask).map_err(io::Error::other)?;
        let mut stream = &*self.stream;
        stream.write_all(format!("{text}\n").as_bytes())?;
        stream.flush()
    }
}

/// Holds the standard output of a session that its conductor ended, on a thread of its own, which
/// holds it until the process exits, and says `why` on standard error on another thread beside it.
/// It gives back once both did so, or after `wait`, whichever comes first: the one wait bounds
/// both (the module doc). A line that the session writes on its standard output is so ended first,
/// and none starts after it: the session goes on as soon as the command that it waits for ends,
/// and would say what comes next before the process ends. A reader that holds an output open and
/// does not read it holds the thread that waits for that output, and the end goes on without it
/// once the wait is over: so a session whose standard output is held still says why it ends to a
/// reader of its standard error. A thread that cannot be started is not waited for.
fn held_at_the_end(why: Option<String>, wait: Duration) {
    let done = Arc::new(Done::default());
    let mut started = 0;
    let holding = Arc::clone(&done);
    if thread::Builder::new()
        .spawn(move || {
            let _whole = io::stdout().lock();
            holding.one();
            loop {
                thread::park();
            }
        })
        .is_ok()
    {
        started += 1;
    }
    if let Some(why) = why {
        let saying = Arc::clone(&done);
        if thread::Builder::new()
            .spawn(move || {
                note(&why);
                saying.one();
            })
            .is_ok()
        {
            started += 1;
        }
    }
    done.all(started, wait);
}

/// How many of the threads of the end of a session did their part ([`held_at_the_end`]), under a
/// lock that the end waits on.
#[derive(Default)]
struct Done {
    count: Mutex<usize>,
    changed: Condvar,
}

impl Done {
    /// One thread did its part.
    fn one(&self) {
        *self.count.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.changed.notify_all();
    }

    /// Waits until `all` threads did their part, or until `wait` is over: the wait of the
    /// condition bounds the whole of it, however often the condition wakes.
    fn all(&self, all: usize, wait: Duration) {
        let count = self.count.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = self
            .changed
            .wait_timeout_while(count, wait, |count| *count < all);
    }
}

/// One session in play.
struct Session<'a> {
    engine: &'a mut Engine,
    wire: Wire,
    /// The hooks of the file that `--settings` names, where the start names one that has any.
    given: Option<Given>,
    events: Receiver<Event>,
    conductor: Option<Conductor>,
    installed: &'a Installed,
    /// The process as its line under `running/` shows it, which keeps the exit code of the script
    /// once the engine came to its end.
    running: &'a Running,
    session: &'a str,
    /// What came on its standard input and the session has not taken yet, in the order it came.
    lines: VecDeque<Input>,
    /// The last place that the conductor granted and the session has not played.
    go: Option<u64>,
}

impl Session<'_> {
    /// Plays the session to its exit code: place by place, each granted by the conductor where
    /// one is named. It takes what came on its standard input only where it waits (the module
    /// doc): at a wait of its script, and, for a stop or a line that could not be written, where
    /// it waits for the grant of its next place.
    fn play(mut self) -> i32 {
        loop {
            let Some(place) = self.engine.turn_of() else {
                return self.done();
            };
            if let Some(code) = self.granted(place) {
                return code;
            }
            if let Some(code) = self.place(place) {
                return code;
            }
            let done = Ask::Done {
                session: self.session.to_owned(),
                turn_of: place,
            };
            // A session that came to the end of its script ends with its code, whether or not its
            // conductor heard that its last place is done (the module doc).
            if let Some(conductor) = &self.conductor
                && conductor.say(&done).is_err()
                && self.engine.turn_of().is_some()
            {
                return CONDUCTOR_GONE;
            }
        }
    }

    /// The exit code of a session whose engine came to the end of its script. The process keeps
    /// it, and ends with it from now on, whichever thread ends it (the module doc).
    fn done(&mut self) -> i32 {
        let code = match self.engine.step() {
            Next::Done(code) => code,
            Next::Say(_) | Next::Wait(_) => 0,
        };
        self.running.script_ended(code);
        code
    }

    /// Waits for the next thing from outside, and keeps it: what came on standard input behind
    /// what came before it, and a grant as the last grant. False where nothing more can come.
    fn receive(&mut self) -> bool {
        match self.events.recv() {
            Ok(Event::Input(input)) => {
                self.lines.push_back(input);
                true
            }
            Ok(Event::Go(place)) => {
                self.go = Some(place);
                true
            }
            Err(_) => false,
        }
    }

    /// The next line, where the script waits for one: the first that the session has not taken
    /// yet, or the next to come. [`Input::Ended`] where nothing more can come.
    fn next_line(&mut self) -> Input {
        loop {
            match self.lines.pop_front() {
                Some(input) => return input,
                None if self.receive() => {}
                None => return Input::Ended,
            }
        }
    }

    /// Asks the conductor for a place and waits for its grant. A stop that is the next line comes
    /// to the engine meanwhile, and nothing else does (the module doc), and a next line that could
    /// not be written ends the session. It gives an exit code where the session ends instead.
    fn granted(&mut self, place: u64) -> Option<i32> {
        let conductor = self.conductor.as_ref()?;
        let ready = Ask::Ready {
            session: self.session.to_owned(),
            turn_of: place,
        };
        if conductor.say(&ready).is_err() {
            return Some(CONDUCTOR_GONE);
        }
        loop {
            if self.go.take() == Some(place) {
                return None;
            }
            if let Some(Input::Unwritten(why)) = self.lines.front() {
                return Some(unwritten(why));
            }
            if let Some(Input::Came(Came::Stop)) = self.lines.front() {
                self.lines.pop_front();
                self.engine.came(Came::Stop);
                if self.engine.turn_of() != Some(place) {
                    return Some(self.done());
                }
                continue;
            }
            if !self.receive() {
                return Some(CONDUCTOR_GONE);
            }
        }
    }

    /// Plays one place to its end. It gives an exit code where the session ends in it.
    fn place(&mut self, place: u64) -> Option<i32> {
        while self.engine.turn_of() == Some(place) {
            let before = self.engine.next_count();
            if let Some(Step::Orphan { new_session }) = self.engine.next_step() {
                let file = orphan::file(self.installed.folder(), self.session, before);
                if let Err(why) = orphan::start(&file, *new_session) {
                    return Some(refused(
                        FAILED,
                        &format!("the orphan of the step at {before} did not start: {why}"),
                    ));
                }
            }
            match self.engine.step() {
                Next::Say(emitted) => {
                    let last = self.engine.turn_of().is_none();
                    if last {
                        // The engine came to the end of the script with this step, and the
                        // process ends with its code from now on, before the session says what
                        // the step says and before the conductor hears that the place is done.
                        self.done();
                    }
                    // The last step writes its stream, its transcript and its telemetry, and its
                    // count, under the lock of standard output, which the end of the session
                    // waits for, and keeps a failure before the lock goes (the module doc). Its
                    // hooks and its status line come before them in the order of the surfaces,
                    // and are carried without the lock, so that the end that ends a command finds
                    // the lock free.
                    let mut whole = None;
                    for one in &emitted {
                        if last
                            && matches!(
                                one.surface,
                                Surface::Stream | Surface::Transcript | Surface::Telemetry
                            )
                        {
                            whole.get_or_insert_with(|| io::stdout().lock());
                        }
                        let carried = self.wire.carry(one);
                        if let Some(given) = &self.given
                            && one.surface == Surface::HookCommand
                        {
                            // Each answer reaches the engine, and the first refusal stands.
                            let commands = match given.commands(&one.bytes) {
                                Ok(commands) => commands,
                                Err(why) => {
                                    self.running.unwritten();
                                    return Some(refused(FAILED, &why));
                                }
                            };
                            let at_ms = self.engine.time_of(before);
                            for (nth, (argv, wait_ms)) in (0..).zip(commands) {
                                let of = (&one.bytes[..], before, nth, at_ms);
                                let says = given.says;
                                let line = |ran: Option<&Ran>| {
                                    (says.then(|| claude::stream::of_a_hook(of, ran))).flatten()
                                };
                                let began =
                                    line(None).map_or(Ok(None), |line| self.wire.carry(&line));
                                let ran = self.wire.hook(&argv, &one.bytes, wait_ms);
                                let ended = line(Some(&ran))
                                    .map_or(Ok(None), |line| self.wire.carry(&line));
                                if let Err(error) = began.and(ended) {
                                    self.running.unwritten();
                                    let why = format!(
                                        "the lines of a hook could not be written: {error}"
                                    );
                                    return Some(refused(FAILED, &why));
                                }
                                if let Some(answer) = ran.answer
                                    && one.answered
                                {
                                    self.engine.answered(one.surface, &answer);
                                }
                            }
                        }
                        match carried {
                            Ok(Some(answer)) if one.answered => {
                                if one.surface == Surface::StatusLine {
                                    let shown = String::from_utf8_lossy(&answer);
                                    note(&format!(
                                        "status-line: {}",
                                        shown.lines().next().unwrap_or_default()
                                    ));
                                }
                                self.engine.answered(one.surface, &answer);
                            }
                            Ok(_) => {}
                            Err(error) => {
                                self.running.unwritten();
                                return Some(refused(
                                    FAILED,
                                    &format!("{:?} could not be written: {error}", one.surface),
                                ));
                            }
                        }
                    }
                    if last {
                        whole.get_or_insert_with(|| io::stdout().lock());
                    }
                    let after = self.engine.next_count();
                    if after != before
                        && let Err(error) = self.installed.say(self.session, after)
                    {
                        self.running.unwritten();
                        return Some(refused(
                            FAILED,
                            &format!("the session could not keep its count: {error}"),
                        ));
                    }
                }
                Next::Wait(_) => {
                    // One line, and the engine plays on with it to its next wait before the next:
                    // a line that this wait does not take is kept by the engine, and the wait
                    // asks again. Where the input ended, nothing more comes, and the session ends;
                    // where a line could not be written, it ends with 1 (the module doc).
                    let came = match self.next_line() {
                        Input::Came(came) => came,
                        Input::Ended => return Some(0),
                        Input::Unwritten(why) => return Some(unwritten(&why)),
                    };
                    self.engine.came(came);
                    if self.engine.turn_of().is_none() {
                        return Some(self.done());
                    }
                }
                Next::Done(code) => return Some(code),
            }
        }
        None
    }
}

/// The shim `env`: standard input and the environment to the server, and nothing printed.
fn shim_env(address: &str, words: &[String]) -> i32 {
    let mut input = Vec::new();
    if let Err(error) = io::stdin().lock().take(INPUT_MOST).read_to_end(&mut input) {
        return refused(
            FAILED,
            &format!("the shim could not read its input: {error}"),
        );
    }
    let mut names = Vec::new();
    let mut values = serde_json::Map::new();
    for (name, value) in std::env::vars_os() {
        let name = name.to_string_lossy().into_owned();
        if args::REPORTED.contains(&name.as_str()) {
            values.insert(name.clone(), value.to_string_lossy().into_owned().into());
        }
        names.push(name);
    }
    names.sort();
    let body = serde_json::json!({
        "input": String::from_utf8_lossy(&input),
        "names": names,
        "values": values,
        "words": words,
    });
    match carry::ask(address, "/env", body.to_string().as_bytes(), SHIM_WAIT) {
        Ok(_) => {
            // A line that cannot be written is let go: the server has the report.
            let _ = writeln!(io::stdout(), "names: {}", names.join(" "));
            0
        }
        Err(error) => refused(FAILED, &format!("the shim sent /env to {address}: {error}")),
    }
}

/// One shim: standard input to the server, and the answer to standard output.
fn shim(address: &str, surface: Surface) -> i32 {
    let mut input = Vec::new();
    if let Err(error) = io::stdin().lock().take(INPUT_MOST).read_to_end(&mut input) {
        return refused(
            FAILED,
            &format!("the shim could not read its input: {error}"),
        );
    }
    let Some(path) = carry::path_of(surface) else {
        return refused(USAGE, &format!("{surface:?} has no shim"));
    };
    match carry::ask(address, path, &input, SHIM_WAIT) {
        Ok(Some(answer)) => {
            let mut out = io::stdout().lock();
            match out.write_all(&answer).and_then(|()| out.flush()) {
                Ok(()) => 0,
                Err(error) => refused(FAILED, &format!("the shim could not print: {error}")),
            }
        }
        Ok(None) => 0,
        // The error says what the server did, as the client of the mock says it.
        Err(error) => refused(
            FAILED,
            &format!("the shim sent {path} to {address}: {error}"),
        ),
    }
}
