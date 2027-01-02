//! The daemon's spawn of the processes of launched sessions: each session in a keeper of its own
//! ([`super::keeper`]), so that a restart of the daemon never ends one.
//!
//! [`KeeperSpawn`] gives the control of Claude Code
//! ([`hive_claude::launch::control::ClaudeControl`]) what it asks of a [`Spawn`]:
//!
//! - **start:** starts a keeper detached from the daemon, with no window on Windows, out of the
//!   daemon's job where that job lets it go, and hands it the spec of the session on its standard
//!   input, which it then closes. It reads the keeper's reach from the keeper's standard output
//!   within [`ANSWER_WAIT`] of real time, so it waits for no file, and follows the session's stream from its
//!   first byte. What reaches the session again is its own folder, where the keeper writes its
//!   reach and its stream, so a folder that is no text is refused before anything starts. A keeper
//!   that tells no reach within the wait is killed, and its start is called off ([`super::claim`]); a start whose first follow fails asks the keeper
//!   to end the session, and kills it then, whatever it answered. A start that ended its
//!   keeper so gives its error only once that keeper is gone and what it left of the tree is ended,
//!   which it can tell since no harness runs before it is recorded ([`TREE`]), and removes the reach
//!   and the record as a keeper does as it ends. What does not end within the wait keeps both, and
//!   whoever launched the session holds it on by them.
//! - **send** and **end:** one ask on a connection of its own. An end of a session whose keeper is
//!   gone is done only where the keeper's tree ended, as the next paragraph says.
//! - **attach:** follows the stream from the byte asked for. Where the keeper no longer runs, by
//!   the rule of the next paragraph on Windows, it gives the lines of the stream's file from that
//!   byte, and then the error that the process no longer runs, so that a session that ended while
//!   the daemon was down loses none of its lines.
//! - **seek:** gives a running keeper what the output of its session is searched by from then on
//!   ([`seek`]). A start hands it over with the spec, and starts nothing while the vault
//!   cannot be read: nobody could take its values out of what the session writes. The part hands it over
//!   as the vault changes, and to the sessions that it takes up again ([`super::seeking`]).
//! - **version:** runs the program with `--version`, with the environment of the plan, and reads
//!   its answer within [`ANSWER_WAIT`]; a program that still runs then is killed.
//!
//! A keeper removes the record of its tree ([`TREE`]) only once its tree ended, and its reach after
//! it. So an end of a session whose keeper seems gone (its reach removed, its port refusing, or its
//! port another program's) is done where the folder holds no record, on the three systems. A
//! record left says that the keeper went without ending its tree, killed or after an end that left
//! a process running, or that it runs and took no connection, as a listener whose backlog is full
//! refuses one on Windows. The end is then an error that names the record: the tree of a killed
//! keeper runs on, on Linux and macOS, until the keeper's part of the daemon ends it at its next
//! start (T172), and on Windows the end of a killed keeper's process is no proof that no process of
//! its tree runs (measured on a runner of the forge: the orphan of the tree ran on after it).
//!
//! A take-up again says that the keeper no longer runs where the ask found it gone and, on
//! Windows, where the keeper's process, by the id of its reach, ended as well; any process that
//! holds that id is taken for the keeper, so that the rule fails closed. On Linux and macOS a full
//! backlog lets a connection wait and refuses none, so a port that refuses says there that no
//! keeper listens. A Linux set to abort a connection that overflows the backlog
//! (`tcp_abort_on_overflow`) resets it once it is made, in answer to the last step of its
//! handshake: the connect or the first read or write then fails with `ConnectionReset`, which is
//! a connection closed unanswered, never a refusal.
//!
//! Each follower is a thread of the daemon, which ends as the session ends or its keeper goes. A
//! keeper that closes an ask of a follower unanswered, as it does where its places are all taken,
//! still runs: the follower asks again after a pause of [`AGAIN_PACE`] by the daemon's clock, and
//! gives up once [`AGAIN_MOST`] have passed by that clock, or once it asked as many times as that
//! many paces hold, whichever comes first, so that a clock set back does not stretch it. So it asks again, within the
//! same bound, a keeper whose port refuses while its process still runs: Windows closes the port of a killed process a
//! moment before the process counts as ended, and refuses for a full backlog as well. One that proves
//! itself and closes the follow without a word is followed again after pauses that grow, and given up once
//! they reach the same bound. A follower
//! that ends for any reason but the end of the session says so in the daemon's log, naming the
//! session's folder and no part of the keeper's token. It never takes a close for the end of the
//! session. A follower whose follow broke, and whose keeper is then gone by the rule of a take-up
//! again, gives the rest of the stream from its file first, as a take-up again does: a keeper that
//! ended while the connection of its follower was broken loses it no line.
//!
//! The spawn keeps how far each stream was given from its first byte ([`Given`]), so that the part
//! of the daemon that stops a session lets it go only once its stream was given to its end.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufRead as _, BufReader, Read, Seek as _, SeekFrom, Write as _};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use hive_claude::launch::env::EnvPlan;
use hive_claude::launch::spawn::{Lines, Plan, Spawn, Untold, WrittenBefore};
use hive_core::clock::Clock;
use hive_core::event::EventId;
use hive_core::time::Duration;

use super::acts::act;
use super::claim;
use super::keeper::{self, Ask, KeepSpec, REACH, Reach, STREAM, TREE, Tell, read_tell};
use super::part::{SESSIONS, end_left_tree, keeper_is_gone, recorded};
use crate::daemon::diagnostics::Diagnostics;
use crate::sanitizer::keeping::Sought;
use crate::sanitizer::{Closed, HomeSanitizer};

/// How long the daemon waits for a keeper's answer to a line or an end: longer than the grace and the
/// hard bound of the end of a tree together ([`keeper::bounds`]), so that an end is answered once
/// the tree ended, and a keeper that answers nothing is not waited on without end (T172). A start
/// waits as long for the keeper's reach, and a version for the program's answer.
pub const ANSWER_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// The room in which the spawn reads each line of a keeper's output, which wipes it once read, so
/// that a reach is read without a move that would leave a copy unwiped: far more than a reach takes.
const REACH_ROOM: usize = 4096;

/// The most of the answer of `--version` that is read.
const VERSION_MOST: u64 = 64 * 1024;

/// How long, in milliseconds of real time, a pause between two asks waits at most before it reads
/// the daemon's clock again.
const PACE_LOOK: u64 = 20;

/// How long, in milliseconds by the daemon's clock, a start that failed looks whether what its keeper left has ended,
/// and how long it waits between two looks, in milliseconds of real time. One look may take seconds. It looks as many
/// times as that many pauses hold at most, so that a clock that stands or is set back does not hold it.
const LEFT_MOST: u64 = 10_000;
const LEFT_PACE: u64 = 20;

/// How far the stream of a session was given, from its first byte.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Given {
    /// A follower gives it.
    Following,
    /// Each line of it was given, to its end.
    Whole,
    /// Its follower gave up before its end.
    Broken,
}

/// Who is told of the end of a session: with the folder of the session, and the exit code of the harness where
/// the keeper told one ([`Tell::Ended`]).
pub type Ends = Arc<dyn Fn(&str, Option<i32>) + Send + Sync>;

/// Who is told of the process of each keeper before it is handed what it starts: with the folder of the session and the
/// id of the process.
pub type Keeps = Arc<dyn Fn(&Path, u32) + Send + Sync>;

/// Starts each session in a keeper of its own, and reaches it there.
#[derive(Clone)]
pub struct KeeperSpawn {
    /// The program that runs a keeper: the program itself, in its mode `keep`.
    program: PathBuf,
    /// The words before which it runs a keeper.
    words: Vec<OsString>,
    /// The variables that the keeper starts with besides the daemon's own.
    vars: Vec<(OsString, OsString)>,
    /// The daemon's clock, by which a follower paces its asks and counts how long it asks again.
    clock: Arc<dyn Clock>,
    /// The daemon's log, in which a follower says that it gave up.
    diagnostics: Diagnostics,
    /// What says what a keeper searches the output of its session by, where one was given
    /// ([`KeeperSpawn::with_sanitizer`]).
    sanitizer: Option<HomeSanitizer>,
    /// How long, in milliseconds by the clock, a follower asks again a keeper that closes its asks
    /// unanswered: [`AGAIN_MOST`] unless a test makes it shorter.
    again_most: u64,
    /// How long a start waits for a keeper's reach, and a version for the program's answer:
    /// [`ANSWER_WAIT`] unless a test makes it shorter.
    answer_wait: std::time::Duration,
    /// The key of the user that holds a policy: [`POLICY`] unless a test names one of its own.
    policy_key: String,
    /// How far each stream was given from its first byte, by the folder of its session.
    given: Arc<Mutex<BTreeMap<String, Given>>>,
    /// The exit code that the keeper of each session that ended told, if it told one, by the folder of the session.
    codes: Arc<Mutex<BTreeMap<String, Option<i32>>>>,
    /// The byte after the last line that was given of each stream, by the folder of its session.
    read: Arc<Mutex<BTreeMap<String, u64>>>,
    /// What each follower of a stream holds until its thread ends, by the folder of its session.
    follows: Arc<Mutex<BTreeMap<String, Arc<()>>>>,
    /// The name of the next start of each session, by its folder, until its keeper is handed it ([`claim`]).
    starts: Arc<Mutex<BTreeMap<String, EventId>>>,
    /// Who is told of each session that ended while a follower gave its stream, if anybody.
    ends: Option<Ends>,
    /// Who is told of the process of each keeper, if anybody.
    keeps: Option<Keeps>,
}

impl core::fmt::Debug for KeeperSpawn {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("KeeperSpawn")
            .field("program", &self.program)
            .field("words", &self.words)
            .finish_non_exhaustive()
    }
}

impl KeeperSpawn {
    /// Starts each keeper as `program` with these words; its followers count by `clock` and say
    /// in `diagnostics` where they give up.
    pub fn new(
        program: PathBuf,
        words: Vec<OsString>,
        clock: Arc<dyn Clock>,
        diagnostics: Diagnostics,
    ) -> Self {
        Self {
            program,
            words,
            vars: Vec::new(),
            clock,
            diagnostics,
            sanitizer: None,
            again_most: AGAIN_MOST,
            answer_wait: ANSWER_WAIT,
            policy_key: POLICY.to_owned(),
            given: Arc::default(),
            codes: Arc::default(),
            read: Arc::default(),
            follows: Arc::default(),
            starts: Arc::default(),
            ends: None,
            keeps: None,
        }
    }

    /// Each keeper searches what its session writes by what `sanitizer` gives it. A spawn that is given none
    /// makes one of the vault of the home in which the session stands. That one does not know what the file
    /// `sanitizer.toml` adds.
    #[must_use]
    pub fn with_sanitizer(mut self, sanitizer: HomeSanitizer) -> Self {
        self.sanitizer = Some(sanitizer);
        self
    }

    /// The sanitizer for the session in `folder`.
    ///
    /// # Errors
    ///
    /// Where none was given and the folder stands in no home, so nobody says which vault counts.
    fn sanitizer_for(&self, folder: &Path) -> io::Result<HomeSanitizer> {
        if let Some(given) = &self.sanitizer {
            return Ok(given.clone());
        }
        let sessions = folder.parent().filter(|one| one.ends_with(SESSIONS));
        let home = sessions.and_then(Path::parent).ok_or_else(|| {
            io::Error::other(
                "the session's folder stands in no home, so nobody says which vault its output is searched by",
            )
        })?;
        Ok(HomeSanitizer::of(home, Arc::clone(&self.clock)))
    }

    /// Its followers tell `ends` of each session that ended, once they gave each line of its stream and before
    /// they say that they did ([`Given::Whole`]), which is what lets a stopped session go.
    #[must_use]
    pub fn with_ends(mut self, ends: Ends) -> Self {
        self.ends = Some(ends);
        self
    }

    /// Each start tells `keeps` of the process of its keeper before the keeper is handed what it starts, so before
    /// any program of the session runs.
    #[must_use]
    pub fn with_keeps(mut self, keeps: Keeps) -> Self {
        self.keeps = Some(keeps);
        self
    }

    /// Tells of the end of the session in the folder `process`, whose stream was given to it.
    fn ended(&self, process: &str, code: Option<i32>) {
        self.codes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(process.to_owned(), code);
        if let Some(ends) = &self.ends {
            ends(process, code);
        }
    }

    /// Hands the keeper of the session in `folder` what it searches by now, on a thread of its own, and says
    /// in the daemon's log where it did not take it.
    pub fn seeks_again(&self, folder: &Path) {
        let (spawn, of) = (self.clone(), folder.to_owned());
        let begun = std::thread::Builder::new().spawn(move || {
            let sought = spawn.sanitizer_for(&of);
            match sought.and_then(|sanitizer| seek(&of, &sanitizer)) {
                Ok(false) => {}
                Ok(true) => spawn.diagnostics.say(gave_way(&of.display())),
                Err(why) => spawn.diagnostics.say(format!(
                    "launched: what the session in {} writes is searched for secrets by what its keeper was given before, and not by what the vault holds now: {why}",
                    of.display()
                )),
            }
        });
        if let Err(error) = begun {
            self.diagnostics.say(format!(
                "launched: no thread could give the keeper of the session in {} what it searches by: {error}",
                folder.display()
            ));
        }
    }

    /// How far the stream of the session in the folder `process` was given from its first byte, or
    /// `None` where this spawn never gave it so.
    pub fn given(&self, process: &str) -> Option<Given> {
        self.given
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(process)
            .copied()
    }

    /// How the harness of the session in the folder `process` ended, once a follower was told of its end: by the exit
    /// code that its keeper told, if it told one.
    pub fn code_of(&self, process: &str) -> Option<Option<i32>> {
        self.codes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(process)
            .copied()
    }

    /// The byte after the last line that was given of the stream of the session in the folder
    /// `process`: every line before it was taken by the reader of the control. It is 0 before the
    /// first.
    pub fn read_to(&self, process: &str) -> u64 {
        self.read
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(process)
            .copied()
            .unwrap_or_default()
    }

    /// Whether a follower of the stream of the session in the folder `process` is left. It may tell of the end of the session
    /// yet, also once another one gave that stream whole.
    pub fn is_followed(&self, process: &str) -> bool {
        let follows = self.follows.lock().unwrap_or_else(PoisonError::into_inner);
        (follows.get(process)).is_some_and(|held| Arc::strong_count(held) > 1)
    }

    /// What a follower of the session in the folder `process` holds until its thread ends.
    pub(super) fn followed(&self, process: &str) -> Arc<()> {
        let mut follows = self.follows.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(follows.entry(process.to_owned()).or_default())
    }

    /// Forgets what the follower of the session in the folder `process` was given, and how its harness ended, before
    /// another process goes on with the session.
    pub fn forgets(&self, process: &str) {
        fn forgets<T>(kept: &Mutex<BTreeMap<String, T>>, process: &str) {
            let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
            kept.remove(process);
        }
        forgets(&self.given, process);
        forgets(&self.codes, process);
        forgets(&self.read, process);
        forgets(&self.follows, process);
    }

    /// Keeps that the reader took the stream of `process` up to the byte `next`.
    fn took(&self, process: &str, next: u64) {
        self.read
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(process.to_owned(), next);
    }

    /// Keeps that the stream of `process`, given from byte `from`, was given so far. A stream once
    /// given whole stays so, whatever a later follower of it does.
    pub(super) fn gave(&self, process: &str, from: u64, given: Given) {
        if from != 0 {
            return;
        }
        let mut all = self.given.lock().unwrap_or_else(PoisonError::into_inner);
        if all.get(process) != Some(&Given::Whole) {
            all.insert(process.to_owned(), given);
        }
    }

    /// The next start of the session in the folder `process` is the one that the event `start` records ([`claim`]).
    pub(super) fn names(&self, process: &str, start: EventId) {
        let mut starts = self.starts.lock().unwrap_or_else(PoisonError::into_inner);
        starts.insert(process.to_owned(), start);
    }

    /// Its followers ask again a keeper that closes their asks unanswered for `millis` by the
    /// clock, in place of [`AGAIN_MOST`].
    #[must_use]
    pub fn with_again_most(mut self, millis: u64) -> Self {
        self.again_most = millis;
        self
    }

    /// A start waits `wait` for a keeper's reach, and a version as long for the program's answer,
    /// in place of [`ANSWER_WAIT`].
    #[must_use]
    pub fn with_answer_wait(mut self, wait: std::time::Duration) -> Self {
        self.answer_wait = wait;
        self
    }

    /// Starts each keeper with this variable set as well.
    #[must_use]
    pub fn with_var(mut self, name: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.vars.push((name.into(), value.into()));
        self
    }

    /// Starts a keeper for `spec`, whose start has the name `start`, and gives its reach, once it
    /// told it within its answer wait, with its process. A keeper that cannot be handed its spec, or tells no reach within the
    /// wait, is killed. It starts the harness once it told its reach, so one that ended by itself
    /// before that started none, and one that is late may have started it as it is killed. One that did
    /// not take its start yet does so no more, also where the system does not end it.
    fn keeper(&self, start: Option<EventId>, spec: &KeepSpec) -> io::Result<(Reach, Child)> {
        let mut command = Command::new(&self.program);
        command
            .args(&self.words)
            .envs(self.vars.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = act(|| detached(&mut command))?;
        if let Some(keeps) = &self.keeps {
            keeps(&spec.folder, child.id());
        }
        let told = handed(&mut child, start, spec).and_then(|()| {
            child
                .stdout
                .take()
                .ok_or_else(|| io::Error::other("the keeper's output could not be read"))
                .and_then(|output| reach_told(output, self.answer_wait))
        });
        if told.is_err()
            && let Some(start) = start
        {
            // First, so that a keeper that the system does not end takes it no more.
            let _ = claim::calls_off(&spec.folder, start);
        }
        match told {
            Ok(reach) => Ok((reach, child)),
            Err(error) if error.kind() == io::ErrorKind::TimedOut => {
                self.undone(child, &spec.folder);
                Err(error)
            }
            Err(error) => {
                let _ = child.kill();
                let folder = spec.folder.clone();
                reaped(child, move || {
                    if let Some(start) = start {
                        claim::ended(&folder, start);
                    }
                });
                Err(error)
            }
        }
    }

    /// Ends what is left of a start that failed, of the session in `folder`: kills its keeper and waits until that ended,
    /// ends what it left of the tree, and removes its reach and its record then. Where the keeper or the harness does
    /// not end within the wait, both stay (the module doc). The daemon's log says it of a keeper that still ran: one that
    /// ended by itself, as where the program does not start, was not ended here.
    fn undone(&self, mut keeper: Child, folder: &Path) {
        let still_ran = matches!(keeper.try_wait(), Ok(None));
        let _ = keeper.kill();
        let _ = reaped(keeper, || {}).recv_timeout(self.answer_wait);
        // The process that the reach names holds the tree, and where that is another one and runs, the tree is left to it.
        if !keeper_is_gone(folder) {
            return;
        }
        let named = match recorded(folder) {
            Some(record) => format!(
                "the harness that its record names, the process {}, runs no more",
                record.harness
            ),
            None => "no record names a harness of it".into(),
        };
        let (_open, pause) = mpsc::channel::<()>();
        let first = self.clock.now();
        for _ in 0..LEFT_MOST / LEFT_PACE {
            if end_left_tree(folder, None, &*self.clock).forget {
                if still_ran {
                    self.diagnostics.say(format!(
                        "launched: the start of the session in {} failed while its keeper still ran, and the keeper was ended; {named}",
                        folder.display()
                    ));
                }
                return keeper::forget(folder, &Ok(None));
            }
            let passed = self.clock.now().since(first);
            if passed.map_or(0, Duration::as_millis) >= LEFT_MOST {
                return;
            }
            let _ = pause.recv_timeout(std::time::Duration::from_millis(LEFT_PACE));
        }
    }
}

/// Starts `command` detached from this process: on Windows with no console, in a process group
/// of its own, and out of this process's job where the job lets it go; on Linux and macOS the
/// keeper makes a session of its own as it starts.
fn detached(command: &mut Command) -> io::Result<Child> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;

        use windows_sys::Win32::System::Threading::{
            CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS,
        };

        let flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
        command.creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB);
        match command.spawn() {
            // A job that lets no process break away refuses the start: the keeper then starts in
            // it, and ends with the job.
            Err(error) if error.raw_os_error() == Some(5) => {
                command.creation_flags(flags);
                command.spawn()
            }
            started => started,
        }
    }
    #[cfg(not(windows))]
    {
        command.spawn()
    }
}

/// Waits for a keeper's process on a thread of its own: a keeper that ended stays a process that
/// waits to be reaped, on Linux and macOS, for as long as the daemon runs. Once it ended it does `then`, and what it gives
/// tells it.
fn reaped(mut child: Child, then: impl FnOnce() + Send + 'static) -> mpsc::Receiver<()> {
    let (tell, ended) = mpsc::channel();
    let _ = std::thread::Builder::new().spawn(move || {
        if child.wait().is_ok() {
            then();
        }
        let _ = tell.send(());
    });
    ended
}

/// Hands the name of the start and `spec` to the keeper on its standard input ([`keeper::hands`]),
/// closes it, and wipes the bytes handed, which are written into room of the size in which the keeper reads them, so that no move leaves a copy.
fn handed(child: &mut Child, start: Option<EventId>, spec: &KeepSpec) -> io::Result<()> {
    let mut input = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("the keeper's input could not be written"))?;
    let mut text = keeper::Wiped::default();
    keeper::hands(&mut text, start, spec).map_err(io::Error::other)?;
    // The keeper starts the harness once it has the spec to its end, which is where the input closes.
    act(|| {
        input.write_all(text.bytes())?;
        input.flush()?;
        drop(input);
        Ok(())
    })
}

/// The reach that a keeper tells on its standard output, read on a thread of its own within
/// `wait`.
fn reach_told(output: ChildStdout, wait: std::time::Duration) -> io::Result<Reach> {
    let (tell, told) = mpsc::channel();
    std::thread::Builder::new().spawn(move || {
        let _ = tell.send(reach_line(output));
    })?;
    told.recv_timeout(wait).unwrap_or_else(|_| {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!(
                "the keeper did not say where it is reached within {} ms",
                wait.as_millis()
            ),
        ))
    })
}

/// The first line of `output` that is a reach, each line read into room of its own
/// ([`REACH_ROOM`]) and wiped once read.
fn reach_line(mut output: impl Read) -> io::Result<Reach> {
    let mut line = Vec::with_capacity(REACH_ROOM);
    let mut byte = [0_u8; 1];
    let reach = loop {
        match output.read(&mut byte) {
            Ok(0) => {
                break Err(io::Error::other(
                    "the keeper ended before it said where it is reached",
                ));
            }
            Ok(_) if byte[0] != b'\n' => {
                if line.len() < REACH_ROOM {
                    line.push(byte[0]);
                }
            }
            Ok(_) => {
                let reach = serde_json::from_slice::<Reach>(&line);
                line.fill(0);
                line.clear();
                if let Ok(reach) = reach {
                    break Ok(reach);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => break Err(error),
        }
    };
    line.fill(0);
    byte[0] = 0;
    std::hint::black_box((&line, &byte));
    reach
}

/// What the output of a session is searched by now.
///
/// # Errors
///
/// While the vault cannot be read.
fn sought_of(sanitizer: &HomeSanitizer) -> io::Result<Sought> {
    sanitizer.sought().map_err(|why| unread(&why))
}

/// The error of a vault that cannot be read.
fn unread(why: &Closed) -> io::Error {
    io::Error::other(format!(
        "the vault cannot be read, so its values could not be taken out of what a session writes: {}",
        why.0
    ))
}

/// What the daemon's log says where the keeper of `session` was given more than it searches by.
pub(super) fn gave_way(session: &dyn core::fmt::Display) -> String {
    format!(
        "launched: the keeper of the session {session} was given more vaults or patterns than it searches by, so a part of what it was given before is looked for no more; a session that starts anew is searched by all that the vault and sanitizer.toml hold"
    )
}

/// Has the keeper of the session in `folder` search what the session writes by what `sanitizer` holds now, and
/// by what it was given before. Gives whether something of before had to give way. Where the keeper is gone
/// and its tree ended, nothing more is written, and it is done.
///
/// # Errors
///
/// Where the keeper did not take it: what the session writes is then searched by what the keeper had. So it is
/// where the file `sanitizer.toml` does not read, though the keeper took the values of the vault then
/// ([`HomeSanitizer::sought_in_part`]): whoever asks tries again until it has all of it.
pub fn seek(folder: &Path, sanitizer: &HomeSanitizer) -> io::Result<bool> {
    let process = (folder.to_str()).ok_or_else(|| {
        io::Error::other("the session's folder is no text, so it is of no session of this build")
    })?;
    let holds = || sanitizer.sought_in_part().map_err(|why| unread(&why));
    let mut given = holds()?;
    let mut lost = false;
    loop {
        let ask = Ask::Seek {
            sought: given.0.clone(),
        };
        match reach_of(process).and_then(|reach| answered(&reach, &ask)) {
            Ok(Tell::Seeks { gave_way }) => lost |= gave_way,
            Ok(other) => {
                return Err(io::Error::other(format!(
                    "the keeper answered what it is to search by with {other:?}"
                )));
            }
            Err(error) if gone(&error) => {
                return ended_without_keeper(process, &error).map(|()| lost);
            }
            Err(error) => return Err(error),
        }
        // Another may have handed over what is newer in between, and this came behind it. Each time round
        // takes a change of the vault.
        let now = holds()?;
        if now != given {
            given = now;
            continue;
        }
        let Some(why) = given.1 else {
            return Ok(lost);
        };
        let gave_way = if lost {
            ", for which a part of what it was given before gave way"
        } else {
            ""
        };
        return Err(io::Error::other(format!(
            "it took the values of the vault alone{gave_way}, since {}",
            why.0
        )));
    }
}

/// The reach of the session whose folder is `process`, as its keeper wrote it, its bytes wiped once
/// read. A keeper that is on its way ([`claim`]) has none yet and is not gone, so the error is none of [`gone`].
fn reach_of(process: &str) -> io::Result<Reach> {
    let folder = Path::new(process);
    let comes = claim::is_on_its_way(folder);
    let mut bytes = fs::read(folder.join(REACH)).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound if comes => io::Error::new(
            io::ErrorKind::WouldBlock,
            "the keeper has only begun, and does not say yet where it is reached",
        ),
        _ => error,
    })?;
    let reach = serde_json::from_slice(&bytes).map_err(|error| super::unread_error(&error));
    bytes.fill(0);
    std::hint::black_box(&bytes);
    reach
}

/// Follows the stream of the keeper at `reach` of the session in the folder `process` from
/// `from`, on a thread of its own that gives each line to `lines` until the session ends or the
/// keeper goes. Where the keeper lets the follower go without the end, as it does with one that
/// took too long to read, it follows again from the byte after the last line that it gave. Where
/// it follows no more for any reason but the end, it says so in the daemon's log. Where the keeper
/// is gone once the follow broke, by the rule of [`Spawn::attach`], as where it ended while the
/// connection was broken, it first gives the lines of the stream's file from that byte, as a
/// take-up again does, so that no line that the keeper kept is lost.
fn follow(
    spawn: &KeeperSpawn,
    process: &str,
    reach: &Reach,
    from: u64,
    lines: Arc<dyn Lines>,
) -> io::Result<()> {
    let (clock, most) = (Arc::clone(&spawn.clock), spawn.again_most);
    let mut connection = asked_again(&*clock, most, reach, &Ask::Follow { from }, unanswered)?;
    let reach = reach.clone();
    let diagnostics = spawn.diagnostics.clone();
    let (kept, folder) = (spawn, process);
    let spawn = spawn.clone();
    let process = process.to_owned();
    kept.gave(folder, from, Given::Following);
    kept.took(folder, from);
    let follows = kept.followed(folder);
    std::thread::Builder::new().spawn(move || {
        // Dropped once it told all that it tells.
        let _follows = follows;
        let gave_up = |why: String| {
            // First, since whoever sees that the follow broke may take the session up again at once.
            lines.left();
            spawn.gave(&process, from, Given::Broken);
            diagnostics.say(format!(
                "The daemon follows the launched session in {process} no more: {why}"
            ));
        };
        let mut next = from;
        let mut no_place = 0;
        // The next pause after a follow that was closed without a word, and those in a row before it.
        let (mut pause, mut waited) = (MUTE_FIRST, 0);
        loop {
            let (mut told, since) = (false, clock.now());
            while let Ok(Some((tell, line))) = read_tell(&mut connection) {
                told = true;
                match tell {
                    Tell::Line { at, len } => {
                        no_place = 0;
                        lines.line(at, &line);
                        next = at.saturating_add(len).saturating_add(1);
                        spawn.took(&process, next);
                    }
                    Tell::Held { waited } => diagnostics.say(format!(
                        "A process outside of the launched session in {process} still held its output {} seconds after its end: what that process writes from then on is not kept.",
                        waited / 1000
                    )),
                    Tell::Ended { code } => {
                        spawn.ended(&process, code);
                        return spawn.gave(&process, from, Given::Whole);
                    }
                    Tell::Refused { why } => {
                        return gave_up(format!("its keeper refused to give the stream on: {why}"));
                    }
                    Tell::NotYet { why } => {
                        no_place += 1;
                        if no_place >= (most / AGAIN_PACE).max(1) {
                            return gave_up(format!(
                                "its keeper gave the follow no place for {} seconds by the daemon's clock: {why}",
                                most / 1000
                            ));
                        }
                        paused(&*clock, AGAIN_PACE);
                    }
                    other @ (Tell::Sent | Tell::Seeks { .. } | Tell::Prompted { .. } | Tell::LeftBehind { .. } | Tell::Before { .. } | Tell::Proof { .. }) => {
                        return gave_up(format!(
                            "its keeper told {other:?} in place of a line of the stream"
                        ));
                    }
                }
            }
            // A keeper that proves itself and closes the follow without a word would else be asked for ever,
            // as fast as it answers. One that held a quiet follow for a while is none of those.
            let held = clock.now().since(since).map_or(0, Duration::as_millis);
            if told || held >= MUTE_MOST {
                (pause, waited) = (MUTE_FIRST, 0);
            } else {
                if waited >= most {
                    return gave_up(format!(
                        "its keeper closed each follow without a word for {} seconds by the daemon's clock",
                        most / 1000
                    ));
                }
                let now = pause.min(most - waited);
                paused(&*clock, now);
                waited += now;
                pause = (pause * 2).min(MUTE_MOST);
            }
            // A port that refuses says alone neither that the keeper is gone nor that it stays.
            let not_known = |error: &io::Error| {
                unanswered(error) || gone(error) && !keeper_ended(reach.keeper)
            };
            match asked_again(&*clock, most, &reach, &Ask::Follow { from: next }, not_known) {
                Ok(again) => connection = again,
                Err(error) if gone(&error) && keeper_ended(reach.keeper) => {
                    lines.over();
                    return gave_up(match replay(&process, next, &*lines) {
                        Ok(()) => {
                            spawn.ended(&process, None);
                            spawn.gave(&process, from, Given::Whole);
                            format!(
                                "its keeper is gone ({error}), and the lines of the stream from byte {next} on were read from its file"
                            )
                        }
                        Err(unread) => format!(
                            "its keeper is gone ({error}), and the stream's file could not be read from byte {next}: {unread}"
                        ),
                    });
                }
                Err(error) if unanswered(&error) => {
                    return gave_up(format!(
                        "its keeper closed each ask of the stream unanswered for {} seconds by the daemon's clock: {error}",
                        most / 1000
                    ));
                }
                Err(error) => {
                    return gave_up(format!(
                        "its keeper could not be asked for the stream again: {error}"
                    ));
                }
            }
        }
    })
    .inspect_err(|_| kept.gave(folder, from, Given::Broken))?;
    Ok(())
}

/// Whether `error`, of reaching the keeper of a session, says that the keeper seems gone: its
/// reach is removed, as it is as the keeper ends, its port refuses connections, as a closed port
/// does and on Windows a full backlog, or the port is another program's, which cannot prove that
/// it is the keeper. A connection that the keeper closed
/// unanswered, as it does where its places are all taken, and a refusal of the hello in place of
/// the proof, which `ask` gives as `ConnectionAborted`, say no such thing.
fn gone(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound
            | io::ErrorKind::ConnectionRefused
            | io::ErrorKind::PermissionDenied
    )
}

/// The end of the session in the folder `process`, whose keeper seems gone (`error`, as [`gone`]
/// takes it): done where the folder holds no record of the tree, and otherwise an error that names
/// the record (the module doc).
fn ended_without_keeper(process: &str, error: &io::Error) -> io::Result<()> {
    match fs::symlink_metadata(Path::new(process).join(TREE)) {
        Err(missing) if missing.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(unread) => Err(unread),
        Ok(_) => Err(io::Error::other(format!(
            "no keeper of the session answered ({error}), and {TREE} is left in its folder: a process of its tree may still run, which the daemon ends once the keeper is gone"
        ))),
    }
}

/// Whether the keeper's process `id` ended, as Windows tells it (the module doc). On Linux and
/// macOS a port that refuses says that no keeper listens, and nothing more is asked.
fn keeper_ended(id: u32) -> bool {
    #[cfg(windows)]
    {
        windows::ended(id)
    }
    #[cfg(not(windows))]
    {
        let _ = id;
        true
    }
}

/// The process checks of Windows, which the standard library does not give.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "OpenProcess and WaitForSingleObject, by which Windows tells whether the process of an id ended"
)]
mod windows {
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

    use windows_sys::Win32::Foundation::{ERROR_INVALID_PARAMETER, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    /// Whether the process `id` ended: no process holds the id, or the one that holds it ended.
    /// Any process that holds it and runs, the keeper or another to which Windows gave its id, and
    /// one that cannot be opened for another cause, is taken for one that runs.
    pub(super) fn ended(id: u32) -> bool {
        if id == 0 {
            return false;
        }
        // SAFETY: the call takes numbers and gives a handle or null.
        let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, id) };
        if handle.is_null() {
            let error = std::io::Error::last_os_error();
            return error.raw_os_error() == i32::try_from(ERROR_INVALID_PARAMETER).ok();
        }
        // SAFETY: the handle is open and nothing else owns it, so it is closed once.
        let process = unsafe { OwnedHandle::from_raw_handle(handle) };
        // SAFETY: the handle is open, with the right to wait for the process.
        let waited = unsafe { WaitForSingleObject(process.as_raw_handle(), 0) };
        waited == WAIT_OBJECT_0
    }
}

/// The byte after the last line feed of `file`, and 0 where it holds none or is not there. It is read
/// from its end, since a stream grows long.
fn whole_lines(file: &Path) -> io::Result<u64> {
    let mut file = match File::open(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        opened => opened?,
    };
    let mut end = file.seek(SeekFrom::End(0))?;
    let mut bytes = Vec::new();
    while end > 0 {
        let begins = end.saturating_sub(TAIL);
        file.seek(SeekFrom::Start(begins))?;
        bytes.clear();
        (&mut file).take(end - begins).read_to_end(&mut bytes)?;
        if let Some(at) = bytes.iter().rposition(|byte| *byte == b'\n') {
            return Ok(begins + u64::try_from(at).map_err(io::Error::other)? + 1);
        }
        end = begins;
    }
    Ok(0)
}

/// How many bytes one read takes, from the end of a stream on, in the search for its last whole line.
const TAIL: u64 = 64 * 1024;

/// Gives the lines of the stream's file in the folder `process` from byte `from` to its end.
fn replay(process: &str, from: u64, lines: &dyn Lines) -> io::Result<()> {
    let mut file = File::open(Path::new(process).join(STREAM))?;
    file.seek(SeekFrom::Start(from))?;
    let mut reader = BufReader::new(file);
    let mut at = from;
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = reader.by_ref().read_until(b'\n', &mut line)?;
        if read == 0 {
            return Ok(());
        }
        if line.last() == Some(&b'\n') {
            line.pop();
        }
        lines.line(at, &line);
        at += u64::try_from(read).map_err(io::Error::other)?;
    }
}

/// How long a follower waits, in milliseconds by the daemon's clock, before it asks again a keeper
/// that closed its ask unanswered.
pub const AGAIN_PACE: u64 = 200;

/// How long, in milliseconds by the daemon's clock, a follower waits before it follows again a keeper that
/// proved itself and closed the follow without a word. Each further pause in a row is twice as long, up to
/// [`MUTE_MOST`].
const MUTE_FIRST: u64 = 100;

/// The longest pause of those, in milliseconds. A follow that lasted as long is no longer one of the row.
const MUTE_MOST: u64 = 5_000;

/// How long, in milliseconds by the daemon's clock, a follower asks again a keeper that closes its
/// asks unanswered, or whose port refuses while its process runs, before it gives up.
pub const AGAIN_MOST: u64 = 60_000;

/// Whether `error`, of an ask of a keeper, is a connection closed unanswered: the keeper runs, and
/// had no place for the ask.
fn unanswered(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::ConnectionAborted | io::ErrorKind::ConnectionReset
    )
}

/// The connection of `ask` to the keeper at `reach`, asked again after each pause of
/// [`AGAIN_PACE`] by `clock` while `again` holds of its error, until `most` milliseconds have
/// passed by `clock` or it was asked as many times as `most` holds paces.
fn asked_again(
    clock: &dyn Clock,
    most: u64,
    reach: &Reach,
    ask: &Ask,
    again: impl Fn(&io::Error) -> bool,
) -> io::Result<BufReader<TcpStream>> {
    let first = clock.now();
    let asks = (most / AGAIN_PACE).max(1);
    let mut asked = 0;
    loop {
        let error = match keeper::ask(reach, ask) {
            Err(error) if again(&error) => error,
            answered => return answered,
        };
        asked += 1;
        let passed = clock.now().since(first).map_or(0, Duration::as_millis);
        if asked >= asks || passed >= most {
            return Err(error);
        }
        paused(clock, AGAIN_PACE);
    }
}

/// Waits until `clock` reads `millis` milliseconds after it read as the pause began, reading it
/// again after at most [`PACE_LOOK`] milliseconds of real time each: the pause is counted by the
/// daemon's clock, which a test moves by hand. A clock set back ends the pause; the count of the
/// asks of [`asked_again`] bounds them then.
fn paused(clock: &dyn Clock, millis: u64) {
    let from = clock.now();
    let (_open, look) = mpsc::channel::<()>();
    loop {
        let Some(passed) = clock.now().since(from).map(Duration::as_millis) else {
            return;
        };
        if passed >= millis {
            return;
        }
        let wait = (millis - passed).min(PACE_LOOK);
        let _ = look.recv_timeout(std::time::Duration::from_millis(wait));
    }
}

/// The answer of a keeper to one ask, which ends at the first thing that it tells, within
/// [`ANSWER_WAIT`]. The refusal of a prompt whose id the keeper wrote before, and of a second answer
/// to one request, is the error `AlreadyExists` with [`WrittenBefore`], an ask that the keeper takes
/// later is `WouldBlock` ([`Tell::NotYet`]), any other refusal is `Other`,
/// and a connection closed unanswered is `ConnectionAborted`. An error after the ask went out is
/// [`Untold`]: the keeper may have done it.
fn answered(reach: &Reach, ask: &Ask) -> io::Result<Tell> {
    let mut connection = keeper::ask(reach, ask)?;
    connection
        .get_ref()
        .set_read_timeout(Some(ANSWER_WAIT))
        .map_err(Untold::of)?;
    told(&mut connection)
}

/// How many programs run in the tree of the session in the folder `process` that its harness does not hold
/// ([`Ask::LeftBehind`]).
///
/// # Errors
///
/// Where the keeper does not say it, as one that is gone or one of a build before the ask.
pub(super) fn left_behind(process: &Path) -> io::Result<usize> {
    let process = process.to_string_lossy();
    match answered(&reach_of(&process)?, &Ask::LeftBehind)? {
        Tell::LeftBehind { programs } => Ok(programs),
        other => Err(io::Error::other(format!(
            "the keeper answered with {other:?}"
        ))),
    }
}

/// Whether the harness of the session in the folder `process` was given any prompt ([`Ask::Prompted`]).
///
/// # Errors
///
/// Where the keeper does not say it: `Other` where it refuses the ask, as one of a build before the ask does, and any other
/// where it did not answer, as one that is gone or whose places are all taken ([`answered`]).
pub(super) fn was_prompted(process: &Path) -> io::Result<bool> {
    match answered(&reach_of(&process.to_string_lossy())?, &Ask::Prompted)? {
        Tell::Prompted { prompted } => Ok(prompted),
        other => Err(io::Error::other(format!(
            "the keeper answered with {other:?}"
        ))),
    }
}

/// What the keeper tells first on `connection`, on which an ask went out ([`answered`]).
fn told(connection: &mut impl io::BufRead) -> io::Result<Tell> {
    match read_tell(connection).map_err(Untold::of)? {
        Some((Tell::Before { what, by }, _)) => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            WrittenBefore { what, by },
        )),
        Some((Tell::NotYet { why }, _)) => Err(io::Error::new(io::ErrorKind::WouldBlock, why)),
        Some((Tell::Refused { why }, _)) => Err(io::Error::other(why)),
        Some((tell, _)) => Ok(tell),
        None => Err(Untold::of(io::Error::new(
            io::ErrorKind::ConnectionAborted,
            "the keeper closed the connection unanswered",
        ))),
    }
}

/// Has the keeper of the session in the folder `process` write `line` on the harness's input, for the
/// record `by` where one is given.
fn sent(process: &str, line: &str, by: Option<&str>) -> io::Result<()> {
    let ask = Ask::Send {
        line: line.to_owned(),
        by: by.map(str::to_owned),
    };
    match answered(&reach_of(process)?, &ask)? {
        Tell::Sent => Ok(()),
        other => Err(io::Error::other(format!(
            "the keeper answered a line with {other:?}"
        ))),
    }
}

/// The answer of the program of `command` on its standard output, which it pipes: at most
/// [`VERSION_MOST`] bytes, read on a thread of its own to the end of the output within `wait`. A
/// program that still runs once it answered, or once the wait passed, is killed, and waited for
/// in both cases.
fn answer_of(mut command: Command, wait: std::time::Duration) -> io::Result<Vec<u8>> {
    let mut child = command.spawn()?;
    let (tell, told) = mpsc::channel();
    let reader = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("the answer of the program could not be read"))
        .and_then(|output| {
            std::thread::Builder::new().spawn(move || {
                let mut bytes = Vec::new();
                let read = output.take(VERSION_MOST).read_to_end(&mut bytes);
                let _ = tell.send(read.map(|_| bytes));
            })
        });
    let answer = reader.and_then(|_| {
        told.recv_timeout(wait).unwrap_or_else(|_| {
            Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("the program gave no answer within {} ms", wait.as_millis()),
            ))
        })
    });
    if !matches!(child.try_wait(), Ok(Some(_))) {
        let _ = child.kill();
    }
    let _ = child.wait();
    answer
}

/// The key of the user under which Claude Code looks for a policy on Windows, where no administrator set one.
pub const POLICY: &str = r"SOFTWARE\Policies\ClaudeCode";

/// The policy that this key of the user holds, as [`Spawn::policy`] gives it to a start. What looks at a launch
/// before it is recorded can ask for the same.
///
/// # Errors
///
/// Where nobody can say what the harness would read there. The words hold nothing of what stands there.
#[cfg(windows)]
pub fn policy_under(key: &str) -> io::Result<Option<String>> {
    let read = crate::setup::registry::user_text(key, "Settings")?;
    read.map(text_of_policy).transpose()
}

/// None: no system but Windows has such a key.
#[cfg(not(windows))]
pub fn policy_under(_: &str) -> io::Result<Option<String>> {
    Ok(None)
}

/// The text of a policy as a harness reads it. One with variables that the system expands does not read here,
/// since nobody can tell what stands in their place where the harness runs.
#[cfg(windows)]
fn text_of_policy(value: crate::setup::registry::Text) -> io::Result<String> {
    if value.expand && value.text.contains('%') {
        return Err(io::Error::other(
            "the policy of the user names a variable that the system expands",
        ));
    }
    Ok(value.text)
}

impl Spawn for KeeperSpawn {
    fn policy(&self) -> io::Result<Option<String>> {
        policy_under(&self.policy_key)
    }

    fn version(&self, program: &Path, env: &EnvPlan) -> io::Result<Option<String>> {
        let mut command = Command::new(program);
        command
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .envs(self.vars.iter().map(|(name, value)| (name, value)));
        env.apply(&mut command);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        }
        // The system does not say which program it did not find.
        let answer = answer_of(command, self.answer_wait).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("{} --version: {error}", program.display()),
            )
        })?;
        let text = String::from_utf8_lossy(&answer);
        // The word of the answer that reads as a version, wherever the program puts its name.
        Ok(text
            .split_whitespace()
            .find(|word| word.starts_with(|first: char| first.is_ascii_digit()))
            .map(str::to_owned))
    }

    fn start(&self, plan: &Plan, lines: Arc<dyn Lines>) -> io::Result<String> {
        let process = plan.folder.to_str().map(str::to_owned).ok_or_else(|| {
            io::Error::other("the session's folder is no text, which its reach must be")
        })?;
        let sanitizer = self.sanitizer_for(&plan.folder)?;
        let sought = sought_of(&sanitizer)?;
        let given = sought.clone();
        let named = self.starts.lock();
        let start = (named.unwrap_or_else(PoisonError::into_inner)).remove(&process);
        let (remove, set) = plan.env.handed()?;
        if !plan.env.left_out.is_empty() {
            self.diagnostics.say(format!(
                "launched: these variables of the daemon may hold a secret or are its own, so a session that starts now does not get them: {}",
                plan.env.left_out.join(", ")
            ));
        }
        let spec = KeepSpec {
            program: plan.program.clone(),
            args: plan.args.clone(),
            remove,
            set: set
                .into_iter()
                .map(|(name, value)| (name, value.into_value()))
                .collect(),
            dir: plan.dir.clone(),
            folder: plan.folder.clone(),
            sought,
        };
        let started = self.keeper(start, &spec);
        // Each value is overwritten here.
        drop(spec);
        let (reach, child) = started?;
        if let Err(error) = follow(self, &process, &reach, 0, lines) {
            // Its keeper is asked first, which ends more of the tree than its record names.
            let _ = answered(&reach, &Ask::End);
            self.undone(child, &plan.folder);
            return Err(error);
        }
        reaped(child, || {});
        // Whoever put a value into the vault meanwhile found no keeper to hand it to.
        if !sought_of(&sanitizer).is_ok_and(|now| now == given) {
            self.seeks_again(&plan.folder);
        }
        Ok(process)
    }

    fn send(&self, process: &str, line: &str) -> io::Result<()> {
        sent(process, line, None)
    }

    fn send_by(&self, process: &str, line: &str, by: &str) -> io::Result<()> {
        sent(process, line, Some(by))
    }

    fn end(&self, process: &str) -> io::Result<()> {
        match reach_of(process).and_then(|reach| answered(&reach, &Ask::End)) {
            Ok(Tell::Ended { .. }) => Ok(()),
            Ok(other) => Err(io::Error::other(format!(
                "the keeper answered an end with {other:?}"
            ))),
            Err(error) if gone(&error) => ended_without_keeper(process, &error),
            Err(error) => Err(error),
        }
    }

    fn written(&self, process: &str) -> io::Result<u64> {
        whole_lines(&Path::new(process).join(STREAM))
    }

    fn attach(&self, process: &str, from: u64, lines: Arc<dyn Lines>) -> io::Result<()> {
        let (error, keeper) = match reach_of(process) {
            Ok(reach) => match follow(self, process, &reach, from, Arc::clone(&lines)) {
                Ok(()) => return Ok(()),
                Err(error) => (error, Some(reach.keeper)),
            },
            Err(error) => (error, None),
        };
        // A keeper that runs and did not answer, such as one whose places are all taken, and on
        // Windows one whose port refuses while its process runs (the module doc).
        if !gone(&error) || keeper.is_some_and(|id| !keeper_ended(id)) {
            return Err(error);
        }
        lines.over();
        let read = replay(process, from, &*lines);
        lines.left();
        read?;
        self.gave(process, from, Given::Whole);
        Err(io::Error::new(
            io::ErrorKind::NotConnected,
            "the keeper of the session no longer runs",
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    use hive_core::clock::{Clock, SimulatedClock};
    use hive_core::event::EventId;
    use hive_core::time::Timestamp;
    use hive_testkit::fake::orphan::runs;
    use hive_testkit::runner::home::Home;
    use hive_testkit::runner::process::Deadline;

    use super::{Given, KeeperSpawn, STREAM, TAIL, TREE, Untold, answer_of, io, told, whole_lines};
    use crate::daemon::diagnostics::Diagnostics;
    use crate::daemon::launched::claim;
    use crate::daemon::launched::keeper::tests::sought;
    use crate::daemon::launched::keeper::{KeepSpec, Record, Tell, boot, write_tell};
    use crate::daemon::sources::SystemClock;

    /// What a keeper does not take yet is told as what may be tried again, and as nothing that may
    /// have gone out.
    #[test]
    fn what_a_keeper_takes_later_is_no_refusal() {
        let mut words = Vec::new();
        let tell = Tell::NotYet {
            why: "later".into(),
        };
        write_tell(&mut words, &tell, &[]).expect("the tell");
        let error = told(&mut words.as_slice()).expect_err("it is not taken");
        assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
        assert!(!Untold::is(&error));
    }

    /// The end of a stream is that of its last whole line, however long the line that goes on after it.
    #[test]
    fn the_end_of_a_stream_is_that_of_its_last_whole_line() {
        let home = Home::new("spawn-whole-lines").expect("a folder");
        let file = home.folder().join(STREAM);
        assert_eq!(whole_lines(&file).expect("no stream is an empty one"), 0);
        let long = "a".repeat(usize::try_from(TAIL).expect("a small number") + 7);
        for (words, end) in [
            (String::new(), 0),
            ("a".into(), 0),
            ("a\n".into(), 2),
            ("a\nb\n".into(), 4),
            ("a\nb".into(), 2),
            (long.clone(), 0),
            (format!("a\n{long}"), 2),
            (format!("{long}\nb"), TAIL + 8),
        ] {
            std::fs::write(&file, &words).expect("the stream");
            assert_eq!(
                whole_lines(&file).expect("it reads"),
                end,
                "{} bytes",
                words.len()
            );
        }
    }

    /// The seam of the launches gives the policy of the user: the text of the value `Settings` of the harness's
    /// key. A key with no such value holds none. One of which nobody can say what the harness reads in it, a
    /// text with a variable that the system expands or a value that is no text, is an error and never none.
    #[cfg(windows)]
    #[test]
    fn the_policy_of_the_user_is_the_value_settings_of_its_key() {
        use hive_claude::launch::spawn::Spawn as _;
        let key = crate::setup::registry::Throwaway::new("policy");
        let mut spawn = KeeperSpawn::new(
            "keeper".into(),
            Vec::new(),
            std::sync::Arc::new(SystemClock),
            Diagnostics::new().0,
        );
        assert_eq!(spawn.policy_key, r"SOFTWARE\Policies\ClaudeCode");
        key.key().clone_into(&mut spawn.policy_key);
        let read = || spawn.policy().expect("it reads");
        assert_eq!(read(), None);
        key.write("Another", "{}");
        assert_eq!(read(), None);
        key.write("Settings", r#"{"hooks": {}}"#);
        assert_eq!(read().as_deref(), Some(r#"{"hooks": {}}"#));
        let at = format!(r"HKCU\{}", key.key());
        for (kind, data) in [("REG_EXPAND_SZ", "%PLANTED%"), ("REG_DWORD", "1")] {
            let wrote = std::process::Command::new("reg.exe")
                .args(["add", &at, "/v", "Settings", "/t", kind, "/d", data, "/f"])
                .output()
                .expect("reg.exe starts");
            assert!(wrote.status.success(), "{kind}: {wrote:?}");
            let error = spawn.policy().expect_err(kind).to_string();
            assert!(!error.contains(data), "it prints nothing of it: {error}");
        }
    }

    /// A policy with a variable that the system would expand does not read. One of that type with none in it
    /// does, and so does a plain text with a `%`.
    #[cfg(windows)]
    #[test]
    fn a_policy_that_the_system_expands_does_not_read() {
        let of = |text: &str, expand| {
            let text = text.to_owned();
            super::text_of_policy(crate::setup::registry::Text { text, expand }).ok()
        };
        let named = r#"{"model": "%PLANTED%"}"#;
        assert_eq!(of(named, true), None);
        assert_eq!(of(named, false).as_deref(), Some(named));
        assert_eq!(of("{}", true).as_deref(), Some("{}"));
    }

    /// A stream that was given whole stays so, whatever a later follower of it does, and one that
    /// is given from another byte than the first says nothing of the whole.
    #[test]
    fn a_stream_given_whole_stays_so() {
        let spawn = KeeperSpawn::new(
            "keeper".into(),
            Vec::new(),
            std::sync::Arc::new(SystemClock),
            Diagnostics::new().0,
        );
        spawn.gave("one", 7, Given::Whole);
        assert_eq!(spawn.given("one"), None);
        spawn.gave("one", 0, Given::Broken);
        spawn.gave("one", 0, Given::Whole);
        for later in [Given::Following, Given::Broken] {
            spawn.gave("one", 0, later);
            assert_eq!(spawn.given("one"), Some(Given::Whole));
        }
    }

    /// The variable that names the file into which the helper below writes its id.
    const SILENT: &str = "HIVE_LAUNCHED_SPAWN_SILENT";

    /// A program of the test below that writes its id into the file that [`SILENT`] names, and then
    /// answers nothing and never ends: it waits on a channel whose sender it holds. Without its
    /// variable it passes at once.
    #[test]
    #[ignore = "a helper program that the tests of this module start; it does nothing without its variable"]
    fn silent() {
        let Some(file) = std::env::var_os(SILENT) else {
            return;
        };
        std::fs::write(file, std::process::id().to_string()).expect("the id is written");
        let (_held, wait) = mpsc::channel::<()>();
        let _ = wait.recv();
    }

    /// The helper above as a keeper that this process started: it runs on where `file` names where it writes its id,
    /// and has ended by itself where nothing does.
    fn a_keeper(file: Option<&std::path::Path>) -> Child {
        let mut command =
            Command::new(std::env::current_exe().expect("the path of the test executable"));
        command
            .args([
                "daemon::launched::spawn::tests::silent",
                "--exact",
                "--ignored",
            ])
            .envs(file.map(|file| (SILENT, file)))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut keeper = command.spawn().expect("the helper starts");
        if file.is_none() {
            keeper.wait().expect("the helper ends");
        }
        keeper
    }

    /// A start whose keeper does not tell in time where it is reached is given up by the daemon that runs on, and called
    /// off as well: a keeper that the system did not end takes it no more.
    #[test]
    fn a_start_that_is_given_up_is_called_off() {
        let home = Home::new("launched-spawn-given-up").expect("a folder");
        let file = home.folder().join("silent.id");
        let words = [
            "daemon::launched::spawn::tests::silent",
            "--exact",
            "--ignored",
        ];
        let spawn = KeeperSpawn::new(
            std::env::current_exe().expect("the path of the test executable"),
            words.map(Into::into).to_vec(),
            Arc::new(SystemClock),
            Diagnostics::new().0,
        );
        let spawn = spawn.with_answer_wait(Duration::from_millis(1));
        let spawn = spawn.with_var(SILENT, &file);
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let start = EventId::new(at, [3; hive_core::id::RANDOM_BYTES]);
        let spec = KeepSpec {
            sought: sought(),
            program: "harness".into(),
            args: Vec::new(),
            remove: Vec::new(),
            set: Vec::new(),
            dir: home.folder().into(),
            folder: home.folder().join("one"),
        };
        let Err(error) = spawn.keeper(Some(start), &spec) else {
            panic!("it told a reach");
        };
        assert_eq!(error.kind(), io::ErrorKind::TimedOut, "{error}");
        assert!(claim::takes(&spec.folder, start).is_err());
    }

    /// The log says that a keeper was ended only where it still ran as the start failed. It says nothing of one that
    /// ended by itself, as the keeper of a program that does not start.
    #[test]
    fn a_keeper_that_ended_by_itself_is_not_said_to_be_ended() {
        struct Said(mpsc::Sender<String>);
        impl io::Write for Said {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                let _ = self.0.send(String::from_utf8_lossy(bytes).into_owned());
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let home = Home::new("launched-spawn-by-itself").expect("a folder");
        let (diagnostics, queue) = Diagnostics::new();
        let (tell, says) = mpsc::channel();
        queue
            .write_to(Said(tell))
            .expect("the writer of the log starts");
        let clock = Arc::new(SystemClock);
        let spawn = KeeperSpawn::new("keeper".into(), Vec::new(), clock, diagnostics.clone());
        spawn.undone(a_keeper(None), home.folder());
        diagnostics.say("the first is done".into());
        let runs_on = a_keeper(Some(&home.folder().join("silent.id")));
        spawn.undone(runs_on, home.folder());
        let next = || {
            says.recv_timeout(Duration::from_secs(60))
                .expect("the log says it")
        };
        let first = next();
        assert!(first.contains("the first is done"), "{first}");
        let second = next();
        assert!(
            second.contains("while its keeper still ran, and the keeper was ended; no record names a harness of it"),
            "{second}"
        );
    }

    /// A look at what a keeper left may take seconds, as where the system does not end the harness: the start that
    /// failed gives its error once its wait has passed by the clock, however few looks that were. What may run stays
    /// named.
    #[test]
    fn a_start_that_failed_waits_by_the_time_that_passed() {
        /// A clock by which five seconds pass between two readings.
        struct Slow(SimulatedClock);
        impl Clock for Slow {
            fn now(&self) -> Timestamp {
                self.0
                    .advance(hive_core::time::Duration::from_millis(5_000).expect("a duration"))
            }
        }
        let home = Home::new("launched-spawn-slow-look").expect("a folder");
        // Without a start nobody knows whether the process of this id is the harness, and it is not ended.
        let record = Record {
            harness: std::process::id(),
            start: None,
            keeper_start: None,
            boot: boot(),
        };
        let tree = home.folder().join(TREE);
        std::fs::write(&tree, serde_json::to_vec(&record).expect("JSON")).expect("the record");
        let from = SystemClock.now();
        let clock = Arc::new(Slow(SimulatedClock::new(from)));
        let counts = Arc::clone(&clock) as Arc<dyn Clock>;
        let spawn = KeeperSpawn::new("keeper".into(), Vec::new(), counts, Diagnostics::new().0);
        spawn.undone(a_keeper(None), home.folder());
        let passed = clock.now().since(from).expect("the clock goes on");
        assert!(
            passed.as_millis() <= 60_000,
            "a start that failed was held for {passed:?}: look at undone in crates/hive/src/daemon/launched/spawn.rs"
        );
        assert!(tree.exists(), "nothing names what may run");
    }

    #[test]
    fn a_program_that_answers_nothing_within_the_wait_is_killed() {
        let home = Home::new("launched-spawn-answer").expect("a folder");
        let file = home.folder().join("silent.id");
        let mut command =
            Command::new(std::env::current_exe().expect("the path of the test executable"));
        command
            .args([
                "daemon::launched::spawn::tests::silent",
                "--exact",
                "--ignored",
            ])
            .env(SILENT, &file)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let (tell, told) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tell.send(answer_of(command, Duration::from_secs(5)));
        });
        let answer = told.recv_timeout(Duration::from_secs(60)).unwrap_or_else(|_| {
            panic!("a program that answers nothing held its answer past 60 seconds: look at answer_of in crates/hive/src/daemon/launched/spawn.rs")
        });
        assert!(
            answer
                .as_ref()
                .is_err_and(|error| error.kind() == std::io::ErrorKind::TimedOut),
            "{answer:?}"
        );
        let id: u32 = std::fs::read_to_string(&file)
            .expect("the helper wrote its id within the wait")
            .trim()
            .parse()
            .expect("an id");
        let deadline = Deadline::after(Duration::from_secs(10));
        let (_open, pause) = mpsc::channel::<()>();
        while runs(id) != Ok(false) {
            assert!(
                !deadline.passed(),
                "a program that answered nothing within the wait runs on ({id}): look at answer_of in crates/hive/src/daemon/launched/spawn.rs"
            );
            let _ = pause.recv_timeout(Duration::from_millis(20));
        }
    }

    /// A tell that is not read says that the keeper may have done what it was asked: the connection
    /// fails, as by a reset or once the wait passed, or ends, before the tell or in the middle of it.
    #[test]
    fn a_tell_that_is_not_read_says_that_the_ask_may_be_done() {
        struct Fails(io::ErrorKind);
        impl io::Read for Fails {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(self.0.into())
            }
        }
        for kind in [
            io::ErrorKind::ConnectionReset,
            io::ErrorKind::WouldBlock,
            io::ErrorKind::TimedOut,
        ] {
            let failed = told(&mut io::BufReader::new(Fails(kind))).expect_err("no tell");
            assert!(Untold::is(&failed), "{failed:?}");
        }
        for cut in ["", "{\"tell\":\"se"] {
            let failed = told(&mut cut.as_bytes()).expect_err("no tell");
            assert!(Untold::is(&failed), "{cut:?}: {failed:?}");
        }
    }
}
