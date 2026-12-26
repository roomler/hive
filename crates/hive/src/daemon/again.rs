//! Windows: the starter, the one process of the task of `hive daemon install`, which starts the
//! daemon of a home and starts it again after a failure.
//!
//! The Task Scheduler starts a program again after no end of it, whatever the task asks for: that was
//! measured on the runners of the merge queue. So the task runs `hive daemon --again`, and that
//! process starts `hive daemon --detached` as `hive daemon start` does (`background.rs`), with no
//! window, and waits for its end:
//!
//! - **An end with 0 stays one.** A stop, an end of the session, and a home that another daemon
//!   serves end the daemon with 0, and the starter ends too. The next logon starts both.
//! - **Any other end is a failure**, a crash and a kill among them. The starter starts another
//!   daemon after a pause ([`PAUSES`]): five seconds, as the unit of Linux waits, then twice as long
//!   each time, and never more than a minute. It does not give up. After a daemon that
//!   ran for a minute ([`STOOD`]) the pauses begin anew.
//! - **What it says.** Each failure is a line in the log of the home, until the pauses are at their
//!   longest: a daemon that fails at each start writes no line a minute for ever. While no daemon
//!   runs, `hive daemon status` says that one is tried again ([`stands`]). A starter that said so and
//!   ends without another daemon says why. So where such a promise is the last line of a log and no
//!   daemon came, something ended the process of the starter.
//! - **What is gone ends it.** Where the home or the program is not there any more, the starter ends
//!   with 1, and makes neither.
//! - **The end of the session is no failure.** While Windows ends the session of the user, no daemon is
//!   started, however the last one ended, and none is said to have failed.
//! - **One starter a home.** One that finds another that was made before it ends with 0. It looks
//!   before each start, since the other may not have made its event yet at the first. One that was told
//!   to start none any more is no other: it only waits for its daemon, which may hang, and then goes.
//!
//! While the daemon runs, the starter waits for its end and does nothing else: it has no timer, and
//! opens nothing of the store. The daemon needs nothing of it: it inherits no pipe, and where the
//! starter is ended, it runs on.
//!
//! # A stop between two tries
//!
//! A `hive daemon stop` may come while no daemon runs and the starter waits to start the next. So the
//! starter holds an event of Windows, named by the entry of the home and the id of its own process. A
//! command finds it by the ids of the processes that run, and sets it ([`Starter`]). A starter that is
//! told so starts no daemon any more, and ends once the one that it started has ended.
//!
//! `stop` tells it before it asks the daemon, so whoever asked for a stop gets no other daemon, also
//! where the one that runs does not follow it. The stop is done once the process of the starter has
//! ended, and so that of its daemon: one that was only just made, which holds nothing of the home yet,
//! does not come after it. Windows holds the file of a program until each process that runs it has
//! ended, and a setup writes that file anew after a stop. `restart` and `uninstall` stop, so they do the
//! same. Nothing is written to the home for any of this.
//!
//! The name is a global one, since a session of OpenSSH is another session of Windows than the
//! desktop. An event that this user may not set is that of another user, and none of this home.
//!
//! # A start beside a starter
//!
//! `hive daemon start`, `restart` and `install` find a starter that waits between two tries, and the
//! Task Scheduler starts no second instance of its task. So they tell it, and once it has ended a new
//! one starts the daemon now ([`brings`]). A starter whose daemon runs goes on: a daemon that was only
//! just made holds nothing of the home yet, and nobody else would start it again after a failure. One
//! that started its daemon just as it was told is told so no more.
//!
//! # What it does not do
//!
//! `hive daemon start` and `restart` start a starter where the entry of the home stands for their
//! program, or where the home had a starter (`install/windows.rs`). In any other home a daemon that they
//! started is no child of a starter, and nothing starts it again after a failure, which they say
//! ([`watches`]). And nothing starts the starter again: where it is ended as well as its daemon, the
//! next logon starts both.

use std::collections::BTreeSet;
use std::io::{self, Write as _};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use super::background::{program, spawn_next};
use super::command::Runs;
use super::install::Entry;
use super::logs::{Rotating, Rotation, Stamped};
use super::sources::{SystemClock, created};

/// The pauses before the tries after a failure. The last is that of each further one.
const PAUSES: [Duration; 5] = [
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(20),
    Duration::from_secs(40),
    Duration::from_secs(60),
];

/// How long a daemon ran whose failure is none of a row: the pauses begin anew after it. One that fails
/// a moment after each start is tried once a minute, and not each five seconds for ever.
const STOOD: Duration = Duration::from_secs(60);

/// How many looks [`Starter::ends`] takes until a starter is gone: ten seconds.
const GONE_LOOKS: u32 = 100;

/// How many looks [`brings`] gives a starter without a daemon before it takes it for one that waits
/// between two tries: half a second, in which one that was only just made starts its first.
const YOUNG_LOOKS: u32 = 5;

/// Why a starter starts no daemon any more: a command told it so.
const TOLD: &str = "a command told the starter to end";

/// Why a starter starts no daemon any more: the session of the user ends.
const SESSION_ENDS: &str = "Windows ends the session";

/// Why a starter starts no daemon any more: another one of the home does.
const ANOTHER: &str = "the home has an older starter";

/// How a daemon that the starter started ended.
#[derive(Debug)]
enum Went {
    /// With 0, or the starter was told while it ran to start none any more.
    Done,
    /// It was not started, since none is wanted any more, for this reason.
    Unwanted(&'static str),
    /// It failed, for this reason. `stood` says whether it had run for [`STOOD`].
    Failed { why: String, stood: bool },
    /// It was not started, since what it needs is gone.
    Gone(io::Error),
}

/// Starts daemons with `runs`, one after the other, until one is done, or `another` says before a start
/// that the home has another starter. `waits` waits for a pause and
/// says whether the starter was told in it to start none any more, and `says` gets each line for the log:
/// each failure with the promise of another daemon, and why none comes where that is not kept.
fn keeps(
    another: &mut dyn FnMut() -> bool,
    runs: &mut dyn FnMut() -> Went,
    waits: &mut dyn FnMut(Duration) -> bool,
    says: &mut dyn FnMut(&str),
) -> io::Result<()> {
    let mut tries = 0;
    let ends = loop {
        if another() {
            break ANOTHER;
        }
        let why = match runs() {
            Went::Done => return Ok(()),
            Went::Unwanted(why) => break why,
            Went::Gone(error) => {
                says(&format!("{error}: none is started any more"));
                return Err(error);
            }
            Went::Failed { why, stood } => {
                if stood {
                    tries = 0;
                }
                why
            }
        };
        let next = PAUSES[tries.min(PAUSES.len() - 1)];
        let seconds = next.as_secs();
        if tries + 1 < PAUSES.len() {
            says(&format!("{why}. Another is started in {seconds} s"));
        } else if tries + 1 == PAUSES.len() {
            says(&format!(
                "{why}. Another is started in {seconds} s, and so on after each failure, which is not said again until one has run for a minute"
            ));
        }
        tries += 1;
        if waits(next) {
            break TOLD;
        }
    };
    if tries > 0 {
        says(&format!("{ends}: none is started any more"));
    }
    Ok(())
}

/// `hive daemon --again`: the starter of `home` (the module doc).
pub fn run(home: &Path) -> io::Result<()> {
    super::listen::console::let_go();
    let ready = || {
        let entry = Entry::of(&program()?, home)?;
        let name = name_of(&entry);
        let event = calls::Told::new(&name)?;
        Ok((entry, name, event))
    };
    let (entry, name, (told, heard)) = ready().inspect_err(|error: &io::Error| {
        say(home, &format!("{error}: no daemon is started"));
    })?;
    if !heard {
        say(
            &entry.home,
            "Windows gives no event of its name, so a stop between two tries is not heard",
        );
    }
    keeps(
        &mut || beside_another(&name, std::process::id()),
        &mut || went(&entry, &told, STOOD),
        &mut |pause| told.within(pause),
        &mut |line| say(&entry.home, line),
    )
}

/// Whether a starter of the name `name` runs that was made before the process `own`, and was not told to
/// start none any more.
fn beside_another(name: &str, own: u32) -> bool {
    let Some(made) = created(own) else {
        return false;
    };
    calls::starters(name)
        .unwrap_or_default()
        .iter()
        .filter(|starter| !starter.told())
        .any(|starter| created(starter.id).is_some_and(|of| (of, starter.id) < (made, own)))
}

/// Starts the daemon of the entry and waits until it ends. One that was told starts none, and takes no
/// end of its daemon for a failure. `stands` is how long a daemon ran whose failure is none of a row.
fn went(entry: &Entry, told: &calls::Told, stands: Duration) -> Went {
    if told.within(Duration::ZERO) {
        return Went::Unwanted(TOLD);
    }
    if calls::session_ends() {
        return Went::Unwanted(SESSION_ENDS);
    }
    if !entry.home.is_dir() {
        return Went::Gone(io::Error::new(
            io::ErrorKind::NotFound,
            format!("the home {} is not there", entry.home.display()),
        ));
    }
    let mut daemon = match spawn_next(&entry.program, &entry.home) {
        Ok(daemon) => daemon,
        Err(error) if !entry.program.is_file() => {
            return Went::Gone(io::Error::new(
                error.kind(),
                format!("the program {} is not there", entry.program.display()),
            ));
        }
        Err(error) => {
            return Went::Failed {
                why: format!("the daemon did not start: {error}"),
                stood: false,
            };
        }
    };
    let ended = calls::waited(&daemon).and_then(|()| daemon.ended());
    let process = daemon.process;
    let code = match ended {
        Ok(Some(Some(0))) => return Went::Done,
        Ok(code) => code.flatten(),
        Err(error) => {
            return Went::Failed {
                why: format!(
                    "Windows does not say how the daemon, the process {process}, goes: {error}"
                ),
                stood: false,
            };
        }
    };
    let code = code.map_or_else(
        || "no code".to_owned(),
        |code| format!("the code {code:#x}"),
    );
    // Windows ends what is left of a session with a code of its own.
    if told.within(Duration::ZERO) || calls::session_ends() {
        return Went::Done;
    }
    Went::Failed {
        why: format!("the daemon, the process {process}, ended with {code}"),
        stood: calls::ran(&daemon).is_some_and(|ran| ran >= stands),
    }
}

/// Writes a line to the log of the home, where that can be written. A home that is gone is not made for
/// it.
fn say(home: &Path, line: &str) {
    if home.is_dir()
        && let Ok(logs) = Rotating::open(home, Rotation::DAEMON)
    {
        let mut logs = Stamped::new(logs, Arc::new(SystemClock));
        let _ = writeln!(logs, "hive daemon --again: {line}");
    }
}

/// The name of the starter of an entry, with which that of its event begins.
fn name_of(entry: &Entry) -> String {
    format!(r"Global\{}-again", entry.name())
}

/// The name of the starter of a home that is there.
fn named(home: &Path) -> io::Result<String> {
    Ok(name_of(&Entry::of(&program()?, home)?))
}

/// Whether the home has a starter that starts another daemon, and was not told to start none any more.
pub fn stands(home: &Path) -> bool {
    home.is_dir()
        && named(home)
            .and_then(|name| calls::starters(&name))
            .is_ok_and(|starters| starters.iter().any(|starter| !starter.told()))
}

/// Whether a starter of the home, which was not told to start none any more, started the process
/// `daemon`, which runs, and so starts another after a failure of it.
pub fn watches(home: &Path, daemon: u32) -> bool {
    home.is_dir()
        && named(home)
            .and_then(|name| calls::starters(&name))
            .is_ok_and(|starters| {
                starters
                    .iter()
                    .any(|starter| !starter.told() && children(starter.id).contains(&daemon))
            })
}

/// Says for a start whether a starter of the home, which nobody holds, brings a daemon: one whose daemon
/// runs, once `comes` sees that daemon. Such a starter is never ended. One that waits between two tries
/// is told to start none any more, and waited for with `pauses` until it has ended, so that the caller
/// starts another one, whose daemon comes now.
///
/// A starter may start its daemon in the instant before it is told. The next look finds that daemon,
/// and takes the word back. One that another command told is only waited for.
pub fn brings(home: &Path, comes: &mut dyn FnMut() -> bool, pauses: &mut dyn FnMut()) -> bool {
    let Ok(name) = named(home) else {
        return false;
    };
    let mut look = || {
        let found = calls::starters(&name).unwrap_or_default();
        let stands = |starter: &calls::Running| Stands {
            id: starter.id,
            daemon: child(starter.id).is_some(),
            told: starter.told(),
        };
        found.iter().map(stands).collect()
    };
    let mut tells = |id: u32, ends: bool| {
        if let Some(starter) = calls::Running::of(&name, id) {
            if ends {
                starter.tell();
            } else {
                starter.takes_back();
            }
        }
    };
    brings_with(&mut look, &mut tells, comes, pauses)
}

/// A starter that runs, as a look finds it.
#[derive(Clone, Copy, Debug)]
struct Stands {
    /// The id of its process.
    id: u32,
    /// Whether a daemon that it started runs.
    daemon: bool,
    /// Whether it was told to start none any more.
    told: bool,
}

/// [`brings`], where `look` finds the starters, and `tells` tells one of them to start no daemon any
/// more, or takes that word back.
fn brings_with(
    look: &mut dyn FnMut() -> Vec<Stands>,
    tells: &mut dyn FnMut(u32, bool),
    comes: &mut dyn FnMut() -> bool,
    pauses: &mut dyn FnMut(),
) -> bool {
    let mut ours = BTreeSet::new();
    let mut without = 0;
    let mut has = false;
    for _ in 0..GONE_LOOKS {
        let found = look();
        if found.is_empty() {
            return false;
        }
        has = false;
        for starter in found.iter().filter(|starter| starter.daemon) {
            let own = ours.remove(&starter.id);
            if own {
                tells(starter.id, false);
            }
            has |= own || !starter.told;
        }
        if has {
            without = 0;
            if comes() {
                return true;
            }
        } else {
            without += 1;
            if without > YOUNG_LOOKS {
                for starter in found.iter().filter(|starter| !starter.told) {
                    tells(starter.id, true);
                    ours.insert(starter.id);
                }
            }
        }
        pauses();
    }
    has
}

/// The starters of a home for a command that tells them to start no daemon any more: one, or none, and
/// two for the moment in which the second finds the first.
pub struct Starter {
    /// The name of the home.
    name: String,
    /// Those that run, held so that their end is seen.
    found: Vec<calls::Running>,
}

impl Starter {
    /// The starter of a home that is there.
    pub fn of(home: &Path) -> io::Result<Self> {
        let name = named(home)?;
        let found = calls::starters(&name)?;
        Ok(Self { name, found })
    }

    /// Tells the starter to start no daemon any more, and says what runs while its process does. It ends
    /// once the daemon that it started has ended.
    pub fn runs(&mut self) -> Option<Runs> {
        self.found.retain(|starter| !starter.ended());
        if self.found.is_empty() {
            self.found = calls::starters(&self.name).unwrap_or_default();
        }
        for starter in &self.found {
            starter.tell();
        }
        self.found.first().map(|starter| Runs {
            starter: starter.id,
            daemon: child(starter.id),
        })
    }

    /// Tells the starter as [`Starter::runs`] does, and waits with `pauses` until its process has ended.
    /// Done where the home has none.
    pub fn ends(mut self, pauses: &mut dyn FnMut()) -> io::Result<()> {
        gone(&mut || self.runs().is_some(), pauses)
    }
}

/// The daemon that the starter of the process `starter` started, while it runs: its one child.
fn child(starter: u32) -> Option<u32> {
    children(starter).first().copied()
}

/// The processes that the process `parent` started and that run. One that is older than it is the child
/// of another one, whose id Windows gave out again.
fn children(parent: u32) -> Vec<u32> {
    let Some(made) = created(parent) else {
        return Vec::new();
    };
    calls::processes()
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, of)| *of == parent)
        .map(|(id, _)| id)
        .filter(|id| created(*id).is_some_and(|of| of >= made))
        .collect()
}

/// Waits with `pauses` until `there`, which tells a starter to end, finds none, at most
/// [`GONE_LOOKS`] times.
fn gone(there: &mut dyn FnMut() -> bool, pauses: &mut dyn FnMut()) -> io::Result<()> {
    for _ in 0..GONE_LOOKS {
        if !there() {
            return Ok(());
        }
        pauses();
    }
    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        "the process that starts the daemon again after a failure did not end within 10 s",
    ))
}

/// The calls of Windows for an event that has a name.
#[allow(
    unsafe_code,
    reason = "the calls of Windows that make, open and set an event with a name, list the processes, and wait for both, which the standard library does not give"
)]
mod calls {
    use std::io;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::ptr;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{FILETIME, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, EVENT_MODIFY_STATE, GetProcessTimes, INFINITE, OpenEventW, OpenProcess,
        PROCESS_SYNCHRONIZE, ResetEvent, SetEvent, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};

    use crate::daemon::background::Spawned;

    /// Whether Windows ends the session of this process now.
    pub(super) fn session_ends() -> bool {
        // SAFETY: the call takes a number and reads one.
        unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
    }

    /// The event that tells a starter to start no daemon any more, which stays set once it is.
    pub(super) struct Told(OwnedHandle);

    impl Told {
        /// The event of this process as the starter `name`, and whether it has its name: where the system
        /// does not give it that one, it has none, and nobody can set it.
        pub(super) fn new(name: &str) -> io::Result<(Self, bool)> {
            let name = wide(&of_process(name, std::process::id()));
            match made(name.as_ptr()) {
                Ok(event) => Ok((Self(event), true)),
                Err(_) => made(ptr::null()).map(|event| (Self(event), false)),
            }
        }

        /// Whether the starter is told within `most`.
        pub(super) fn within(&self, most: Duration) -> bool {
            let most = u32::try_from(most.as_millis()).unwrap_or(INFINITE - 1);
            // SAFETY: the handle is open as long as the event.
            unsafe { WaitForSingleObject(self.0.as_raw_handle(), most) == WAIT_OBJECT_0 }
        }
    }

    /// Waits until `daemon` has ended.
    pub(super) fn waited(daemon: &Spawned) -> io::Result<()> {
        // SAFETY: the handle is open through the call.
        match unsafe { WaitForSingleObject(daemon.handle().as_raw_handle(), INFINITE) } {
            WAIT_OBJECT_0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }

    /// The name of the event of the process `id` as the starter `name`.
    fn of_process(name: &str, id: u32) -> String {
        format!("{name}-{id}")
    }

    /// How long `daemon` ran, which has ended, where the system says it.
    pub(super) fn ran(daemon: &Spawned) -> Option<Duration> {
        let mut times = [FILETIME::default(); 4];
        let [made, ended, kernel, user] = &mut times;
        // SAFETY: the handle is of a process that this one started, open with every right, and the call
        // writes the four times.
        if unsafe { GetProcessTimes(daemon.handle().as_raw_handle(), made, ended, kernel, user) }
            == 0
        {
            return None;
        }
        // In steps of a tenth of a microsecond.
        let of =
            |time: &FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
        of(ended)
            .checked_sub(of(made))
            .map(|ran| Duration::from_micros(ran / 10))
    }

    /// A starter that runs: its process and its event, held open.
    pub(super) struct Running {
        /// The id of the process.
        pub(super) id: u32,
        process: OwnedHandle,
        told: OwnedHandle,
    }

    impl Running {
        /// The starter `name` in the process `id`, where that is one.
        pub(super) fn of(name: &str, id: u32) -> Option<Self> {
            let event = wide(&of_process(name, id));
            // SAFETY: the name is ended by a zero and lives through the call.
            let told = owned(unsafe {
                OpenEventW(EVENT_MODIFY_STATE | PROCESS_SYNCHRONIZE, 0, event.as_ptr())
            })?;
            // SAFETY: the call takes numbers and gives a handle or none.
            let process = owned(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, id) })?;
            let starter = Self { id, process, told };
            (!starter.ended()).then_some(starter)
        }

        /// Whether its process has ended.
        pub(super) fn ended(&self) -> bool {
            // SAFETY: the handle is open with the right to wait for it.
            unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) == WAIT_OBJECT_0 }
        }

        /// Whether it was told to start no daemon any more.
        pub(super) fn told(&self) -> bool {
            // SAFETY: the handle is open with the right to wait for it.
            unsafe { WaitForSingleObject(self.told.as_raw_handle(), 0) == WAIT_OBJECT_0 }
        }

        /// Tells it to start no daemon any more. The handle has the right to that, so the call does not
        /// fail, and one that did would leave the starter there, which the caller sees.
        pub(super) fn tell(&self) {
            // SAFETY: the handle is open, with the right to set the event.
            unsafe { SetEvent(self.told.as_raw_handle()) };
        }

        /// Takes the word of [`Running::tell`] back: it starts another daemon after a failure again.
        pub(super) fn takes_back(&self) {
            // SAFETY: the handle is open, with the right to set the event, which is that to reset it.
            unsafe { ResetEvent(self.told.as_raw_handle()) };
        }
    }

    /// The starters `name` among the processes that run.
    pub(super) fn starters(name: &str) -> io::Result<Vec<Running>> {
        let found = processes()?.into_iter();
        Ok(found.filter_map(|(id, _)| Running::of(name, id)).collect())
    }

    /// The processes that run, each with the one that started it, by their ids.
    pub(super) fn processes() -> io::Result<Vec<(u32, u32)>> {
        let mut found = Vec::new();
        // SAFETY: the call takes two numbers and gives a handle or INVALID_HANDLE_VALUE.
        let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if raw == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call gave a handle of a snapshot, which this value owns and closes.
        let snapshot = unsafe { OwnedHandle::from_raw_handle(raw) };
        let mut entry = PROCESSENTRY32W {
            dwSize: u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(u32::MAX),
            ..Default::default()
        };
        // SAFETY: the snapshot is open, and the entry holds its own size, as the call asks.
        let mut more = unsafe { Process32FirstW(snapshot.as_raw_handle(), &raw mut entry) };
        while more != 0 {
            found.push((entry.th32ProcessID, entry.th32ParentProcessID));
            // SAFETY: as above.
            more = unsafe { Process32NextW(snapshot.as_raw_handle(), &raw mut entry) };
        }
        Ok(found)
    }

    /// The handle `raw` that a call gave, or `None` for none.
    fn owned(raw: HANDLE) -> Option<OwnedHandle> {
        // SAFETY: the call gave a handle that nothing else owns.
        (!raw.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(raw) })
    }

    /// The event of this process as the starter `name`, which nobody may open, as one of another user.
    #[cfg(test)]
    pub(super) fn closed(name: &str) -> io::Result<OwnedHandle> {
        use windows_sys::Win32::Security::{
            ACL, ACL_REVISION, InitializeAcl, InitializeSecurityDescriptor, SECURITY_ATTRIBUTES,
            SECURITY_DESCRIPTOR, SetSecurityDescriptorDacl,
        };

        let name = wide(&of_process(name, std::process::id()));
        let mut nobody = ACL::default();
        let mut described = SECURITY_DESCRIPTOR::default();
        let size = |size: usize| u32::try_from(size).unwrap_or(u32::MAX);
        // SAFETY: the list is an empty one in its own memory, the descriptor names it, and both and the
        // name, which a zero ends, live through the calls.
        owned(unsafe {
            InitializeAcl(&raw mut nobody, size(size_of::<ACL>()), ACL_REVISION);
            let descriptor = (&raw mut described).cast();
            InitializeSecurityDescriptor(descriptor, 1);
            SetSecurityDescriptorDacl(descriptor, 1, &raw const nobody, 0);
            let attributes = SECURITY_ATTRIBUTES {
                nLength: size(size_of::<SECURITY_ATTRIBUTES>()),
                lpSecurityDescriptor: descriptor,
                bInheritHandle: 0,
            };
            CreateEventW(&raw const attributes, 1, 0, name.as_ptr())
        })
        .ok_or_else(io::Error::last_os_error)
    }

    /// Makes the event of `name`, or one without a name for a null, which stays set once it is.
    fn made(name: *const u16) -> io::Result<OwnedHandle> {
        // SAFETY: the name is null, or ended by a zero and alive through the call.
        owned(unsafe { CreateEventW(ptr::null(), 1, 0, name) }).ok_or_else(io::Error::last_os_error)
    }

    /// A text as Windows takes it: in UTF-16, ended by a zero.
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use hive_testkit::runner::home::Home;

    use super::*;

    /// What a starter did whose daemons went as `went` says, one after the other, and which is told
    /// to end once they are used up: its end, the seconds of each pause, and its lines.
    fn kept(went: Vec<Went>) -> (io::Result<()>, Vec<u64>, Vec<String>) {
        kept_beside(went, &mut || false)
    }

    /// The same where `another` says whether the home has another starter.
    fn kept_beside(
        went: Vec<Went>,
        another: &mut dyn FnMut() -> bool,
    ) -> (io::Result<()>, Vec<u64>, Vec<String>) {
        let left = RefCell::new(went.into_iter());
        let (mut pauses, mut lines) = (Vec::new(), Vec::new());
        let ended = keeps(
            another,
            &mut || left.borrow_mut().next().unwrap_or(Went::Done),
            &mut |pause| {
                pauses.push(pause.as_secs());
                left.borrow().len() == 0
            },
            &mut |line| lines.push(line.to_owned()),
        );
        (ended, pauses, lines)
    }

    /// A daemon that failed.
    fn failed(stood: bool) -> Went {
        Went::Failed {
            why: "it failed".to_owned(),
            stood,
        }
    }

    /// A stop on purpose ends the daemon with 0, and then nothing is started, waited for or said.
    #[test]
    fn a_daemon_that_is_done_is_not_started_again() {
        let (ended, pauses, lines) = kept(vec![Went::Done, failed(true)]);
        assert!(ended.is_ok(), "{ended:?}");
        assert!(
            pauses.is_empty() && lines.is_empty(),
            "{pauses:?} {lines:?}"
        );
    }

    /// One that fails at each start is tried for ever, at last once a minute, and the log says so once
    /// there. After one that had run for long, the next is tried soon again.
    #[test]
    fn a_daemon_that_fails_is_started_after_a_pause_that_grows_to_a_minute() {
        let (ended, pauses, lines) = kept((0..8).map(|_| failed(false)).collect());
        assert!(ended.is_ok(), "{ended:?}");
        assert_eq!(pauses, [5, 10, 20, 40, 60, 60, 60, 60]);
        // The last line is that of its end.
        assert_eq!(lines.len(), PAUSES.len() + 1, "{lines:?}");
        assert!(lines[4].contains("not said again"), "{lines:?}");
        let mut went: Vec<Went> = (0..6).map(|_| failed(false)).collect();
        went.extend([failed(true), failed(false)]);
        let (_, pauses, lines) = kept(went);
        assert_eq!(pauses, [5, 10, 20, 40, 60, 60, 5, 10]);
        assert_eq!(lines.len(), PAUSES.len() + 3, "{lines:?}");
    }

    /// Where the log says that another daemon is started and none is, its last line says why, whatever ends
    /// the starter. One that ends before any failure promised nothing, and says nothing.
    #[test]
    fn a_starter_that_starts_no_other_daemon_after_a_failure_says_why() {
        let second = || {
            let looks = Cell::new(0);
            move || {
                looks.set(looks.get() + 1);
                looks.get() == 2
            }
        };
        let two = || vec![failed(false), failed(false)];
        let told = |why| vec![failed(false), Went::Unwanted(why), failed(false)];
        for (case, ended, why) in [
            ("in the pause", kept(vec![failed(false)]), TOLD),
            ("as the pause is over", kept(told(TOLD)), TOLD),
            ("the session", kept(told(SESSION_ENDS)), SESSION_ENDS),
            (
                "another starter",
                kept_beside(two(), &mut second()),
                ANOTHER,
            ),
        ] {
            let (ended, _, lines) = ended;
            assert!(ended.is_ok(), "{case}: {ended:?}");
            assert_eq!(lines.len(), 2, "{case}: {lines:?}");
            assert!(lines[0].contains("Another is started in"), "{case}");
            assert_eq!(
                lines[1],
                format!("{why}: none is started any more"),
                "{case}"
            );
        }
        let (_, _, lines) = kept(vec![Went::Unwanted(TOLD), failed(false)]);
        assert!(lines.is_empty(), "{lines:?}");
        let (_, _, lines) = kept_beside(two(), &mut || true);
        assert!(lines.is_empty(), "{lines:?}");
    }

    /// Another starter of the home, which may be seen only at a later start, ends this one.
    #[test]
    fn a_starter_looks_for_another_before_each_start() {
        let looks = Cell::new(0);
        let went = (0..4).map(|_| failed(false)).collect();
        let (ended, pauses, _) = kept_beside(went, &mut || {
            looks.set(looks.get() + 1);
            looks.get() == 3
        });
        assert!(ended.is_ok(), "{ended:?}");
        assert_eq!(pauses, [5, 10], "two starts, and none at the third look");
    }

    /// A starter that is older than another one is the one that stays, but where it was told to start none
    /// any more: it may wait long for a daemon that hangs, and the other starts the next.
    #[test]
    fn a_starter_that_was_told_keeps_no_other_away() {
        let home = Home::new("again-older").expect("a home");
        let name = named(home.folder()).expect("a name");
        let (_told, _) = calls::Told::new(&name).expect("an event");
        // A program that waits for its input stands for the younger one.
        let shell = std::env::var_os("SystemRoot").expect("the folder of Windows");
        let mut younger =
            std::process::Command::new(Path::new(&shell).join("System32").join("findstr.exe"))
                .arg("x")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .spawn()
                .expect("it starts");
        let before = beside_another(&name, younger.id());
        let mut found = Starter::of(home.folder()).expect("the look for a starter");
        let runs = found.runs();
        let after = beside_another(&name, younger.id());
        drop(younger.stdin.take());
        younger.wait().expect("it ends with its input");
        assert!(before, "the older one stays");
        assert_eq!(runs.map(|runs| runs.starter), Some(std::process::id()));
        assert!(!after, "it was told, and still runs");
    }

    /// What a start beside starters did, which `looks` gives one after the other, the last one for ever:
    /// whether a daemon comes, the count of its pauses, and what it told, by `true` for the word and by
    /// `false` where it took that back. The daemon of a starter is seen once `comes` looks passed.
    fn beside(looks: &[&[Stands]], comes: u32) -> (bool, u32, Vec<(u32, bool)>) {
        let look = Cell::new(0_u32);
        let told = RefCell::new(Vec::new());
        let brought = brings_with(
            &mut || {
                let at = usize::try_from(look.get()).expect("a count");
                looks[at.min(looks.len() - 1)].to_vec()
            },
            &mut |id, ends| told.borrow_mut().push((id, ends)),
            &mut || look.get() >= comes,
            &mut || look.set(look.get() + 1),
        );
        (brought, look.get(), told.into_inner())
    }

    /// A start leaves a starter that has a daemon, or gets its first within some looks, as it is. One that
    /// waits between two tries is told, and is told so no more where it started a daemon just then. One
    /// that another command told is waited for, as long as it hangs on to its daemon.
    #[test]
    fn a_start_ends_only_a_starter_that_has_no_daemon() {
        let stands = |daemon, told| Stands {
            id: 41,
            daemon,
            told,
        };
        let (waits, has) = ([stands(false, false)], [stands(true, false)]);
        let (told, late) = ([stands(false, true)], [stands(true, true)]);
        assert_eq!(beside(&[&[]], 0), (false, 0, vec![]), "none stands");
        assert_eq!(beside(&[&has], 0), (true, 0, vec![]));
        assert_eq!(beside(&[&waits, &waits, &has], 0), (true, 2, vec![]));
        assert_eq!(
            beside(&[&has, &has, &[]], 9),
            (false, 2, vec![]),
            "its daemon ended in a stop, and it with that"
        );
        assert_eq!(beside(&[&has], 1_000), (true, GONE_LOOKS, vec![]), "slow");
        let waiting: Vec<&[Stands]> = vec![&waits; 6];
        let then = |more: &[&'static str]| {
            let mut looks = waiting.clone();
            looks.extend(more.iter().map(|what| match *what {
                "told" => &told[..],
                "late" => &late[..],
                "has" => &has[..],
                _ => &[][..],
            }));
            looks
        };
        assert_eq!(
            beside(&then(&["told", "gone"]), 0),
            (false, 7, vec![(41, true)])
        );
        assert_eq!(
            beside(&then(&["told", "late", "has"]), 0),
            (true, 7, vec![(41, true), (41, false)]),
            "it started its daemon as it was told"
        );
        assert_eq!(
            beside(&[&late], 0),
            (false, GONE_LOOKS, vec![]),
            "a stop told it, and its daemon hangs"
        );
        assert_eq!(beside(&[&late, &told, &[]], 0), (false, 2, vec![]));
        let (one, other) = (stands(true, false), Stands { id: 43, ..waits[0] });
        assert_eq!(beside(&[&[one, other]], 0), (true, 0, vec![]), "a second");
    }

    /// The word that a starter starts no daemon any more is taken back.
    #[test]
    fn a_word_to_a_starter_is_taken_back() {
        let home = Home::new("again-back").expect("a home");
        let name = named(home.folder()).expect("a name");
        let (told, _) = calls::Told::new(&name).expect("an event");
        let found = calls::Running::of(&name, std::process::id()).expect("it stands");
        found.tell();
        assert!(told.within(Duration::ZERO) && !stands(home.folder()));
        found.takes_back();
        assert!(!told.within(Duration::ZERO) && stands(home.folder()));
        assert!(!watches(home.folder(), 0), "it started no such process");
    }

    /// A home or a program that is not there is not waited for, and the end says so.
    #[test]
    fn a_starter_ends_where_what_it_starts_is_gone() {
        let gone = Went::Gone(io::Error::new(
            io::ErrorKind::NotFound,
            "the home is not there",
        ));
        let (ended, pauses, lines) = kept(vec![failed(false), gone, failed(false)]);
        assert!(ended.is_err());
        assert_eq!(pauses, [5]);
        assert!(lines[1].contains("the home is not there"), "{lines:?}");
    }

    /// A starter is found and told by the name of its home alone.
    #[test]
    fn a_starter_is_told_by_the_name_of_its_home() {
        let (one, other) = (Home::new("again-one"), Home::new("again-other"));
        let (one, other) = (one.expect("a home"), other.expect("a home"));
        let mut none = || panic!("nothing is waited for where no starter stands");
        let of = |home: &Home| Starter::of(home.folder()).expect("the name of a home");
        of(&one).ends(&mut none).expect("no starter stands");
        assert!(!stands(one.folder()));

        // This process stands for the starter, and does not end.
        let name = named(one.folder()).expect("a name");
        let (told, heard) = calls::Told::new(&name).expect("an event");
        assert!(heard);
        assert!(stands(one.folder()) && !stands(other.folder()));
        let own = std::process::id();
        assert!(!beside_another(&name, own), "it is no other than itself");
        of(&other).ends(&mut none).expect("the other home has none");
        assert!(!told.within(Duration::ZERO), "it was not told");
        let looks = Cell::new(0);
        let why = of(&one).ends(&mut || looks.set(looks.get() + 1));
        assert_eq!(why.map_err(|why| why.kind()), Err(io::ErrorKind::TimedOut));
        assert_eq!(looks.get(), GONE_LOOKS);
        assert!(told.within(Duration::ZERO), "it was told");
        assert!(!stands(one.folder()), "it starts none any more");
        drop(told);
        assert!(!stands(one.folder()));
    }

    /// Where another user holds the event of its name, a starter has one that nobody can set, and says so.
    #[test]
    fn a_starter_that_gets_no_event_of_its_name_has_one_without() {
        let home = Home::new("again-closed").expect("a home");
        let name = named(home.folder()).expect("a name");
        let _closed = calls::closed(&name).expect("an event that nobody may open");
        let (told, heard) = calls::Told::new(&name).expect("an event");
        assert!(!heard && !told.within(Duration::ZERO));
        assert!(!stands(home.folder()), "nobody finds it");
    }

    /// A daemon that failed counts as one of a row by the time for which its process ran.
    #[test]
    fn a_daemon_that_failed_stood_where_it_ran_long_enough() {
        let home = Home::new("again-ran").expect("a home");
        let shell = std::env::var_os("SystemRoot").expect("the folder of Windows");
        // It knows none of the words, and ends with a failure.
        let program = Path::new(&shell).join("System32").join("whoami.exe");
        let entry = Entry::of(&program, home.folder()).expect("an entry");
        let (told, _) = calls::Told::new(&name_of(&entry)).expect("an event");
        for (stands, says) in [(Duration::from_nanos(1), true), (STOOD, false)] {
            let went = went(&entry, &told, stands);
            assert!(
                matches!(&went, Went::Failed { stood, .. } if *stood == says),
                "{went:?}"
            );
        }
    }

    /// A starter says nothing in a home that is gone, and so does not make it anew.
    #[test]
    fn a_home_that_is_gone_is_not_made_for_a_line() {
        let home = Home::new("again-gone").expect("a home");
        let gone = home.folder().join("gone");
        say(&gone, "it is gone");
        assert!(!gone.exists());
        say(home.folder(), "it is there");
        assert!(home.folder().join("logs").is_dir());
    }

    /// A starter that goes is waited for until then, and no longer.
    #[test]
    fn a_starter_that_ends_is_waited_for_until_it_has() {
        let looks = Cell::new(0);
        let ended = gone(&mut || looks.get() < 3, &mut || {
            looks.set(looks.get() + 1);
        });
        assert!(ended.is_ok() && looks.get() == 3, "{ended:?}");
    }
}
