//! What the doctor learns of the machine, through one seam.
//!
//! The checks read files themselves, in the folders that the [`Machine`] names, so a test seeds
//! a fault as a real file in a folder of its own. What a test cannot seed in a folder comes
//! through the trait: the environment, the user's folder, this program, the children that a check
//! starts, the clock, the roots of synced folders, on Windows whether long
//! paths are allowed and the proxy of the Internet settings, the system's entries of the start at logon, the files of the
//! settings of Claude Code that the system's administrator manages, and the policy of Claude Code in
//! the registry of the user.
//!
//! A child of a check ([`run_child`]) gets this process's environment with the variables of the
//! check on top, its standard input, and at most [`CHILD_MOST`] to end. Its time is the time that
//! the machine's clock reads before and after it, so a test that seeds a slow start moves its
//! simulated clock. The bound itself is a bound of a wait on a channel, which ends the child where
//! it passes, and reads no clock.

use std::ffi::OsString;
use std::io::{self, Read, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use hive_core::clock::Clock;
use hive_core::place::System;
use hive_store::sqlite::local::Roots;

pub use crate::daemon::install::Installed;
use crate::daemon::install::{Entry, installed};
use crate::daemon::launched::spawn::{POLICY, policy_under};

/// The most that a child of a check may take: `claude --version`, `xattr`, the shim of the
/// roundtrip. A child that takes longer is ended and the check says so.
pub const CHILD_MOST: Duration = Duration::from_secs(10);

/// The slices of the bound of a child in which [`run_child`] waits for it.
const SLICES: u32 = 100;

/// The most bytes of each of the two outputs of a child that a check keeps.
pub const OUTPUT_MOST: u64 = 64 * 1024;

/// What a child said.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ran {
    /// Its code, or `None` where it was ended or ended by a signal.
    pub code: Option<i32>,
    /// Its standard output, at most [`OUTPUT_MOST`] bytes of it.
    pub output: Vec<u8>,
    /// Its standard error, at most [`OUTPUT_MOST`] bytes of it.
    pub errors: Vec<u8>,
    /// How long it ran, as the clock of the machine read it before and after: a `Duration` of
    /// whole milliseconds.
    pub took: Duration,
}

/// The proxy of the system's settings, where the system has one: Windows' Internet settings of
/// the user. macOS and Linux keep theirs in the environment as far as a command line is concerned.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SystemProxy {
    /// Whether the system looks for a script by itself (automatic detection).
    pub detects: bool,
    /// The address of the script that names the proxy of each request, where one is set.
    pub script: Option<String>,
    /// The server, as the settings write it, where one is set and on.
    pub server: Option<String>,
    /// The exceptions of the server, as the settings write them.
    pub exceptions: String,
}

/// The machine, as the doctor sees it.
pub trait Machine {
    /// The system.
    fn system(&self) -> System;
    /// A variable of the environment.
    fn var(&self, name: &str) -> Option<OsString>;
    /// The user's folder.
    fn user(&self) -> Option<PathBuf>;
    /// This program, as the system names it.
    fn this(&self) -> io::Result<PathBuf>;
    /// The folder that the doctor runs in, whose project settings the hooks check reads.
    fn here(&self) -> io::Result<PathBuf>;
    /// Starts `program` with `words` and this environment with `vars` set, writes `input` to it,
    /// and waits at most `most` for it.
    fn run(
        &self,
        program: &Path,
        words: &[OsString],
        vars: &[(OsString, OsString)],
        input: &[u8],
        most: Duration,
    ) -> io::Result<Ran>;
    /// The clock.
    fn clock(&self) -> &dyn Clock;
    /// The roots of the folders that a service syncs, which the home must not lie in.
    fn roots(&self) -> Roots;
    /// Windows: `LongPathsEnabled`, `None` where the value is missing or the system is another,
    /// and an error where the registry cannot be read.
    fn long_paths(&self) -> io::Result<Option<u32>>;
    /// Windows: the proxy of the user's Internet settings, `None` where the user has no
    /// such settings or the system is another, and an error where they cannot be read.
    fn system_proxy(&self) -> io::Result<Option<SystemProxy>>;
    /// The entry of the start at logon of `home`, which is there, for `program` (block B14): what
    /// the system has of it. `Unsupported` where this build or this system cannot tell.
    fn logon(&self, program: &Path, home: &Path) -> io::Result<Installed>;
    /// Linux: whether lingering is on for the user (block B14), `None` where B14 cannot tell or
    /// the system is another, and an error where the question did not end within its bound.
    fn lingering(&self) -> io::Result<Option<bool>>;
    /// The files of the managed settings of Claude Code that the system's administrator may put
    /// in place, whether they are there or not.
    fn managed_settings(&self) -> Vec<PathBuf>;
    /// Windows: the policy of Claude Code that the keys of the user hold, as a launch asks for it, `None`
    /// where there is none or the system is another, and an error where nobody can say what stands there. A
    /// machine of a test that says nothing of one has none, and reads no key. On Windows a test that starts the program
    /// itself reads the key of who runs it. Those of the doctor take whatever the check of the hooks says. Two of the
    /// selftest hold that the doctor passes, so they are red for a user whose policy takes the hooks away:
    /// `the_selftest_passes_and_leaves_nothing_behind` and
    /// `the_doctor_passes_on_a_node_with_another_hive_on_the_path`.
    fn policy(&self) -> io::Result<Option<String>> {
        Ok(None)
    }
}

/// The machine that the program runs on.
#[derive(Debug, Default)]
pub struct Real;

impl Machine for Real {
    fn system(&self) -> System {
        System::here()
    }

    fn var(&self, name: &str) -> Option<OsString> {
        std::env::var_os(name)
    }

    fn user(&self) -> Option<PathBuf> {
        std::env::home_dir()
    }

    fn this(&self) -> io::Result<PathBuf> {
        std::env::current_exe()
    }

    fn here(&self) -> io::Result<PathBuf> {
        std::env::current_dir()
    }

    fn run(
        &self,
        program: &Path,
        words: &[OsString],
        vars: &[(OsString, OsString)],
        input: &[u8],
        most: Duration,
    ) -> io::Result<Ran> {
        run_child(program, words, vars, input, most, self.clock())
    }

    fn clock(&self) -> &dyn Clock {
        &crate::daemon::sources::SystemClock
    }

    fn roots(&self) -> Roots {
        Roots::of_this_process()
    }

    fn long_paths(&self) -> io::Result<Option<u32>> {
        #[cfg(windows)]
        return crate::setup::registry::long_paths();
        #[cfg(not(windows))]
        return Ok(None);
    }

    fn system_proxy(&self) -> io::Result<Option<SystemProxy>> {
        #[cfg(windows)]
        return super::internet::proxy();
        #[cfg(not(windows))]
        return Ok(None);
    }

    fn logon(&self, program: &Path, home: &Path) -> io::Result<Installed> {
        let entry = Entry::of(program, home)?;
        within(CHILD_MOST, move || installed(&entry))
    }

    fn lingering(&self) -> io::Result<Option<bool>> {
        #[cfg(target_os = "linux")]
        return within(
            CHILD_MOST,
            || Ok(crate::daemon::install::linux::lingering()),
        );
        #[cfg(not(target_os = "linux"))]
        return Ok(None);
    }

    fn managed_settings(&self) -> Vec<PathBuf> {
        managed_settings(self.system(), &|name| self.var(name))
    }

    fn policy(&self) -> io::Result<Option<String>> {
        policy_under(POLICY)
    }
}

/// The answer of `ask`, run on a thread of its own, where it comes within `most`, and else an
/// error of the kind `TimedOut`. Block B14 reads the entries of the start at logon through the
/// tools of the system, `schtasks`, `launchctl` and `loginctl`, which it waits for without a
/// bound, so the doctor bounds them as it bounds its own children: a tool that hangs is a finding,
/// and the checks after it run. The doctor cannot end a tool that B14 started: a tool that hangs
/// keeps running, with its thread, until it ends or the process of the doctor does. A bound of
/// B14's own is a later change of B14.
pub fn within<T: Send + 'static>(
    most: Duration,
    ask: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    let (sent, came) = mpsc::channel();
    thread::spawn(move || {
        let _ = sent.send(ask());
    });
    came.recv_timeout(most).unwrap_or_else(|_| {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!("the system did not answer within {} s", most.as_secs()),
        ))
    })
}

/// The file of the managed settings of Claude Code.
pub const MANAGED: &str = "managed-settings.json";

/// Where Claude Code reads the settings that an administrator manages, on `system`: on Windows
/// under `%ProgramFiles%\ClaudeCode`, and the folder of `%ProgramData%` that releases before it
/// read; on macOS under `/Library/Application Support/ClaudeCode`; on Linux under
/// `/etc/claude-code`.
pub fn managed_settings(system: System, var: &dyn Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    match system {
        System::Windows => ["ProgramFiles", "ProgramData"]
            .into_iter()
            .filter_map(var)
            .map(|folder| PathBuf::from(folder).join("ClaudeCode").join(MANAGED))
            .collect(),
        System::MacOs => {
            vec![PathBuf::from("/Library/Application Support/ClaudeCode").join(MANAGED)]
        }
        System::Linux => vec![PathBuf::from("/etc/claude-code").join(MANAGED)],
    }
}

/// Starts `program` with `words`, this process's environment with `vars` on top, and `input` on
/// its standard input, and waits at most `most` for it to end, timing it on `clock`. A child that
/// does not end within `most` is ended, and its code is `None`.
///
/// The wait is counted in a hundred slices of `most`, and reads no clock: first for the two
/// outputs to close, then for the child to end, which a child that closed its outputs and runs on
/// has not. A child whose outputs stay open past `most` keeps its code where it has ended (a child
/// of its own holds them), and is ended where it has not.
pub fn run_child(
    program: &Path,
    words: &[OsString],
    vars: &[(OsString, OsString)],
    input: &[u8],
    most: Duration,
    clock: &dyn Clock,
) -> io::Result<Ran> {
    let mut command = Command::new(program);
    command
        .args(words)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, value) in vars {
        command.env(name, value);
    }
    let start = clock.now();
    let mut child = command.spawn()?;
    let stdin = child.stdin.take();
    let input = input.to_vec();
    // The input is written on a thread of its own, so a child that does not read it holds no
    // one up; the end of the thread closes the child's standard input.
    let _ = thread::Builder::new()
        .name("doctor child input".to_owned())
        .spawn(move || {
            if let Some(mut stdin) = stdin {
                let _ = stdin.write_all(&input);
            }
        });
    let output = child.stdout.take();
    let errors = child.stderr.take();
    let (said, came) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("doctor child output".to_owned())
        .spawn(move || {
            let errors = thread::spawn(move || drained(errors));
            let output = drained(output);
            let errors = errors.join().unwrap_or_default();
            let _ = said.send((output, errors));
        });
    let slice = most / SLICES;
    let mut left = SLICES;
    let streams = loop {
        match came.recv_timeout(slice) {
            Ok(streams) => break Some(streams),
            Err(mpsc::RecvTimeoutError::Timeout) if left > 0 => left -= 1,
            Err(_) => break None,
        }
    };
    // A channel that never sends, whose wait is the pause between two looks at the child.
    let (_keep, never) = mpsc::channel::<()>();
    let ended = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        if streams.is_none() || left == 0 {
            break None;
        }
        left -= 1;
        let _ = never.recv_timeout(slice);
    };
    if ended.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let code = ended.and_then(|status| status.code());
    let (output, errors) = streams.unwrap_or_default();
    let took = clock.now().since(start).map_or(Duration::ZERO, |took| {
        Duration::from_millis(u64::from(took))
    });
    Ok(Ran {
        code,
        output,
        errors,
        took,
    })
}

/// What a stream of a child holds up to its end: its first [`OUTPUT_MOST`] bytes, the rest read
/// and dropped so that the child never waits on a full pipe.
fn drained(stream: Option<impl Read>) -> Vec<u8> {
    let mut kept = Vec::new();
    if let Some(mut stream) = stream {
        let _ = stream.by_ref().take(OUTPUT_MOST).read_to_end(&mut kept);
        let _ = io::copy(&mut stream, &mut io::sink());
    }
    kept
}

#[cfg(test)]
mod tests {
    use hive_core::clock::SimulatedClock;
    use hive_core::time::Timestamp;

    use super::*;

    /// The bound that these tests give a child or a question that ends: far past its start on a
    /// loaded machine, so that a test holds what it names and not the speed of the machine.
    /// [`CHILD_MOST`] is the doctor's bound, and on a machine at full load a child of a test took
    /// longer than it to start.
    const PATIENT: Duration = Duration::from_secs(600);

    #[test]
    fn managed_settings_lie_where_claude_code_reads_them() {
        let var = |name: &str| match name {
            "ProgramFiles" => Some(OsString::from("P")),
            _ => None,
        };
        assert_eq!(
            managed_settings(System::Windows, &var),
            vec![Path::new("P").join("ClaudeCode").join(MANAGED)]
        );
        assert_eq!(
            managed_settings(System::Linux, &var),
            vec![PathBuf::from("/etc/claude-code/managed-settings.json")]
        );
        assert_eq!(managed_settings(System::MacOs, &var).len(), 1);
    }

    /// The variable that makes [`waits_while_asked`] wait, which a test passes through `vars`.
    const WAIT: &str = "HIVE_DOCTOR_TEST_WAIT";

    /// Not a test: the child of [`a_child_past_its_bound_is_ended_and_has_no_code`], which waits
    /// for ever where [`WAIT`] is set and ends at once where it is not.
    #[test]
    #[ignore = "the child of a test, run by it"]
    fn waits_while_asked() {
        if std::env::var_os(WAIT).is_some() {
            loop {
                thread::park();
            }
        }
    }

    #[test]
    fn a_child_past_its_bound_is_ended_and_has_no_code() {
        let this = std::env::current_exe().expect("the test's executable");
        let clock = SimulatedClock::new(Timestamp::MIN);
        let ran = run_child(
            &this,
            &[
                "--ignored".into(),
                "--exact".into(),
                "doctor::machine::tests::waits_while_asked".into(),
            ],
            &[(WAIT.into(), "1".into())],
            b"",
            Duration::from_millis(200),
            &clock,
        )
        .expect("the test's executable runs");
        assert_eq!(ran.code, None, "{ran:?}");
    }

    #[cfg(unix)]
    #[test]
    fn a_child_that_closes_its_outputs_and_runs_on_is_ended() {
        let clock = SimulatedClock::new(Timestamp::MIN);
        let ran = run_child(
            Path::new("/bin/sh"),
            &["-c".into(), "exec >&- 2>&- && exec sleep 1000".into()],
            &[],
            b"",
            Duration::from_millis(200),
            &clock,
        )
        .expect("sh runs");
        assert_eq!(ran.code, None, "{ran:?}");
    }

    #[test]
    fn a_child_that_is_no_program_is_an_error() {
        let clock = SimulatedClock::new(Timestamp::MIN);
        let ran = run_child(
            Path::new("hive-doctor-no-such-program"),
            &[],
            &[],
            b"",
            CHILD_MOST,
            &clock,
        );
        assert!(ran.is_err(), "{ran:?}");
    }

    #[test]
    fn a_child_gives_its_code_its_output_and_the_time_of_the_clock() {
        // This test's own executable, asked for a test that is not there, ends at once with 0
        // and says that it ran nothing.
        let this = std::env::current_exe().expect("the test's executable");
        let clock = SimulatedClock::new(Timestamp::MIN);
        let ran = run_child(
            &this,
            &["--exact".into(), "no-such-test".into()],
            &[("HIVE_DOCTOR_TEST".into(), "1".into())],
            b"ignored",
            PATIENT,
            &clock,
        )
        .expect("the test's executable runs");
        assert_eq!(ran.code, Some(0), "{ran:?}");
        assert!(
            String::from_utf8_lossy(&ran.output).contains("0 passed"),
            "{ran:?}"
        );
        assert_eq!(
            ran.took,
            Duration::ZERO,
            "the simulated clock did not move, so the child took no time on it"
        );
    }

    #[test]
    fn a_question_to_the_system_is_bounded() {
        assert_eq!(within(PATIENT, || Ok(5)).ok(), Some(5));
        // An answer that never comes: the thread waits on a channel that the test holds open.
        let (keep, never) = mpsc::channel::<()>();
        let asked = within(Duration::ZERO, move || {
            let _ = never.recv();
            Ok(())
        });
        assert_eq!(
            asked.map_err(|error| error.kind()),
            Err(io::ErrorKind::TimedOut)
        );
        drop(keep);
    }
}
