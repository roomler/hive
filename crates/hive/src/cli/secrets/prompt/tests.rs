//! The prompt in a pseudo-terminal of its own, on the three systems (`portable-pty`: openpty on
//! Linux and macOS, ConPTY on Windows), so that no test touches the terminal of the session that
//! runs it. A helper of this test binary reads one value at the prompt and says only how long it
//! is and whether it is the value that the test typed; the test reads everything that the terminal
//! shows, and finds no form of the value in it. On Linux and macOS the settings of the terminal are
//! the same before the helper and after it, and an empty line is no value. On every system a
//! prompt that Ctrl-C ends leaves the terminal echoing: on Linux and macOS as its settings say, and
//! on Windows as a second helper in the same pseudo-console says, and as a host in a console of its
//! own says, which unlike a pseudo-console keeps the mode that a process left. On Windows a standard input
//! that is the pipe of a pseudo-terminal of msys, as the mintty of Git Bash gives, is no console,
//! and the prompt does not read there.

use std::io::{Read as _, Write as _};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use hive_testkit::canary::Canary;
use hive_testkit::pty;
use portable_pty::{CommandBuilder, MasterPty, PtySize};

use super::typed;

/// The variable that makes [`a_helper_that_reads_one_value_at_the_prompt`] read: the value that
/// the test types, for the helper to compare. Unset, the helper does nothing.
const HELPER: &str = "HIVE_SECRETS_PROMPT_HELPER";

/// The words of the prompt of the helper.
const WORDS: &str = "The value of vault:acme/pty (it is not shown as it is typed): ";

/// What the helper says once it read.
const READ: &str = "the prompt read";

/// The variable that makes [`a_helper_that_says_whether_its_terminal_echoes`] say it.
const ECHO_HELPER: &str = "HIVE_SECRETS_ECHO_HELPER";

/// What that helper says.
const ECHOES: &str = "the terminal echoes: ";

/// The variable that makes [`a_helper_that_waits_with_the_echo_off`] wait.
const QUIET_HELPER: &str = "HIVE_SECRETS_QUIET_HELPER";

/// What that helper writes once the echo is off.
const QUIET: &str = "the echo is off";

/// The variable that makes [`a_host_of_a_console_of_its_own`] start the helper that waits.
#[cfg(windows)]
const HOST_HELPER: &str = "HIVE_SECRETS_HOST_HELPER";

/// What that host says of the end of the helper.
#[cfg(windows)]
const HOSTED: &str = "the helper ended by Ctrl-C: ";

/// The variable that makes [`a_helper_that_says_what_its_input_is`] say it.
const INPUT_HELPER: &str = "HIVE_SECRETS_INPUT_HELPER";

/// What that helper says.
const INPUT: &str = "the input is ";

/// ConPTY asks where the cursor is before it draws, and waits for the answer.
const ASKS_POSITION: &[u8] = b"\x1b[6n";

/// The most that the test waits for any output, and for the end of the helper: a bound far past
/// what a start of a debug build takes, which only a failure reaches.
const WAIT: Duration = Duration::from_secs(90);

/// Reads one value at the prompt where [`HELPER`] names it, and says its length and whether it is
/// that value, never the value.
#[test]
fn a_helper_that_reads_one_value_at_the_prompt() {
    let Ok(expected) = std::env::var(HELPER) else {
        return;
    };
    match typed(WORDS) {
        Ok(value) => {
            let same = value.expose(|bytes| bytes == expected.as_bytes());
            println!("{READ} {} bytes, the same: {same}", value.len());
        }
        Err(error) => println!("the prompt failed: {error}"),
    }
}

/// Says whether the terminal of the process echoes, where [`ECHO_HELPER`] is set.
#[test]
fn a_helper_that_says_whether_its_terminal_echoes() {
    if std::env::var_os(ECHO_HELPER).is_none() {
        return;
    }
    match super::terminal::echoes() {
        Ok(echoes) => println!("{ECHOES}{echoes}."),
        Err(error) => println!("the terminal did not say: {error}"),
    }
}

/// Turns the echo off as the prompt does and waits until the process is ended, where
/// [`QUIET_HELPER`] is set: a prompt at which nobody types, with no read that Ctrl-C could end
/// before the end of the process.
#[test]
fn a_helper_that_waits_with_the_echo_off() {
    if std::env::var_os(QUIET_HELPER).is_none() {
        return;
    }
    if let Err(error) = super::terminal::quiet_until_ended(&format!("{QUIET}\r\n")) {
        println!("the echo did not go off: {error}");
    }
}

/// In a console of its own, where [`HOST_HELPER`] is set: lets Ctrl-C pass it by, starts
/// [`a_helper_that_waits_with_the_echo_off`] in the same console, which Ctrl-C ends, and says
/// whether the console echoed before, how the helper ended, and whether the console echoes after.
#[cfg(windows)]
#[test]
fn a_host_of_a_console_of_its_own() {
    use std::process::{Command, Stdio};
    use windows_sys::Win32::Foundation::STATUS_CONTROL_C_EXIT;
    if std::env::var_os(HOST_HELPER).is_none() {
        return;
    }
    let before = super::terminal::echoes();
    let passed = super::terminal::let_ctrl_c_pass();
    let ended = Command::new(std::env::current_exe().expect("the test binary"))
        .args([
            "cli::secrets::prompt::tests::a_helper_that_waits_with_the_echo_off",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(QUIET_HELPER, "1")
        .env_remove(HOST_HELPER)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.code() == Some(STATUS_CONTROL_C_EXIT));
    println!(
        "the console echoed before: {before:?}, Ctrl-C passes the host: {passed:?}. \
         {HOSTED}{ended:?}. {ECHOES}{:?}.",
        super::terminal::echoes()
    );
}

/// Says what the standard input of the process is, where [`INPUT_HELPER`] is set.
#[test]
fn a_helper_that_says_what_its_input_is() {
    if std::env::var_os(INPUT_HELPER).is_none() {
        return;
    }
    println!("{INPUT}{:?}.", super::input());
}

/// The helper `test` of this binary, with `variable` set to `value`, as a command to start in a
/// pseudo-terminal, with the environment of this process and nothing that the registry of Windows
/// lays over it.
fn helper(test: &str, variable: &str, value: &str) -> CommandBuilder {
    let mut helper = pty::command(std::env::current_exe().expect("the test binary"));
    helper.args([
        &format!("cli::secrets::prompt::tests::{test}"),
        "--exact",
        "--nocapture",
        "--test-threads=1",
    ]);
    helper.env(variable, value);
    helper.env("TERM", "xterm-256color");
    helper.cwd(std::env::temp_dir());
    helper
}

/// What the terminal of the test showed so far, and its two ends.
struct Shown {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn std::io::Write + Send>,
    output: Receiver<Vec<u8>>,
    seen: Vec<u8>,
}

impl Shown {
    /// Reads until the output holds `wanted`, answering ConPTY's request of the cursor.
    fn until(&mut self, wanted: &[u8]) {
        let mut answered = 0;
        while !self
            .seen
            .windows(wanted.len())
            .any(|window| window == wanted)
        {
            match self.output.recv_timeout(WAIT) {
                Ok(piece) => self.seen.extend_from_slice(&piece),
                Err(RecvTimeoutError::Timeout) => panic!(
                    "no output within {WAIT:?}; so far: {}",
                    String::from_utf8_lossy(&self.seen)
                ),
                Err(RecvTimeoutError::Disconnected) => panic!(
                    "the output ended before {}; so far: {}",
                    String::from_utf8_lossy(wanted),
                    String::from_utf8_lossy(&self.seen)
                ),
            }
            let asked = self
                .seen
                .windows(ASKS_POSITION.len())
                .filter(|window| *window == ASKS_POSITION)
                .count();
            for _ in answered..asked {
                self.type_in(b"\x1b[1;1R");
            }
            answered = asked;
        }
    }

    /// Types `bytes`.
    fn type_in(&mut self, bytes: &[u8]) {
        self.writer
            .write_all(bytes)
            .expect("the terminal takes input");
        self.writer.flush().expect("the terminal takes input");
    }
}

/// The settings of the terminal as text, where the system has them: Linux and macOS.
fn settings(master: &dyn MasterPty) -> Option<String> {
    #[cfg(unix)]
    {
        master.get_termios().map(|termios| {
            format!(
                "{:?} {:?} {:?}",
                termios.input_flags, termios.local_flags, termios.control_chars
            )
        })
    }
    #[cfg(not(unix))]
    {
        let _ = master;
        None
    }
}

/// What the terminal of a helper that read at the prompt showed, how the helper ended, and the
/// settings of the terminal before and after it.
struct Prompted {
    seen: Vec<u8>,
    status: portable_pty::ExitStatus,
    before: Option<String>,
    after: Option<String>,
}

/// Starts [`a_helper_that_reads_one_value_at_the_prompt`] in a pseudo-terminal of its own, to
/// compare what it reads with `expected`, types `keys` once the prompt shows, waits until the
/// terminal shows `said`, and reads the terminal until the helper ended.
fn prompted(expected: &str, keys: &[u8], said: &str) -> Prompted {
    let pair = portable_pty::native_pty_system()
        .openpty(PtySize {
            rows: 24,
            cols: 200,
            pixel_width: 0,
            pixel_height: 0,
        })
        .expect("a pseudo-terminal opens");
    let before = settings(pair.master.as_ref());
    let helper = helper(
        "a_helper_that_reads_one_value_at_the_prompt",
        HELPER,
        expected,
    );
    let mut child = pair
        .slave
        .spawn_command(helper)
        .expect("the helper starts in the pseudo-terminal");
    drop(pair.slave);
    let mut killer = child.clone_killer();
    let (ended, exit) = mpsc::channel();
    thread::spawn(move || {
        let _ = ended.send(child.wait());
    });
    let mut reader = pair
        .master
        .try_clone_reader()
        .expect("the output of the pseudo-terminal reads");
    let (piece, output) = mpsc::channel();
    thread::spawn(move || {
        let mut buffer = vec![0; 64 * 1024];
        while let Ok(count @ 1..) = reader.read(&mut buffer) {
            if piece.send(buffer[..count].to_vec()).is_err() {
                break;
            }
        }
    });
    let writer = pair
        .master
        .take_writer()
        .expect("the input of the pseudo-terminal writes");
    let mut shown = Shown {
        master: pair.master,
        writer,
        output,
        seen: Vec::new(),
    };
    shown.until(b"it is not shown as it is typed");
    shown.type_in(keys);
    shown.until(said.as_bytes());
    let status = match exit.recv_timeout(WAIT) {
        Ok(status) => status.expect("the end of the helper reads"),
        Err(why) => {
            let _ = killer.kill();
            panic!("the helper did not end within {WAIT:?} ({why:?})");
        }
    };
    let after = settings(shown.master.as_ref());
    // The test lets its ends go, after which the output ends once the helper's last bytes are in.
    drop(shown.writer);
    drop(shown.master);
    loop {
        match shown.output.recv_timeout(WAIT) {
            Ok(piece) => shown.seen.extend_from_slice(&piece),
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => panic!("the output did not end after the helper"),
        }
    }
    Prompted {
        seen: shown.seen,
        status,
        before,
        after,
    }
}

/// A value typed at the prompt is not shown by the terminal, reaches the program whole, and the
/// terminal keeps its settings after the program.
#[test]
fn a_value_typed_at_the_prompt_is_not_shown_and_is_read_whole() {
    let canary = Canary::new(29, 1);
    let value = String::from_utf8(canary.values()[0].clone()).expect("a canary value is text");
    let keys = [value.as_bytes(), b"\r"].concat();
    let prompted = prompted(
        &value,
        &keys,
        &format!("{READ} {} bytes, the same: ", value.len()),
    );
    let text = String::from_utf8_lossy(&prompted.seen).into_owned();
    let status = prompted.status;
    assert!(status.success(), "the helper ended with {status:?}: {text}");
    let said = format!("{READ} {} bytes, the same: true", value.len());
    assert!(text.contains(&said), "{text}");
    let found = canary.search("the terminal", &prompted.seen);
    assert!(found.is_empty(), "the terminal showed the value: {found:?}");
    assert_eq!(
        prompted.before, prompted.after,
        "the settings of the terminal are as they were before the prompt"
    );
}

/// An empty line at the prompt is no value, and the prompt says so, not that the standard input
/// gave none.
#[test]
fn an_empty_line_at_the_prompt_is_no_value() {
    let prompted = prompted("an empty line", b"\r", "the prompt failed: ");
    let text = String::from_utf8_lossy(&prompted.seen).into_owned();
    assert!(
        text.contains(
            "the prompt failed: the line typed at the prompt is empty, which is no value"
        ),
        "{text}"
    );
    assert_eq!(
        prompted.before, prompted.after,
        "the settings of the terminal are as they were before the prompt"
    );
}

/// A prompt that Ctrl-C ends gives the terminal its settings back, so that the shell after it
/// echoes: on Linux and macOS the settings, read from the master of the pseudo-terminal, are as
/// they were before and echo, and on Windows a second helper in the same console finds it
/// echoing. No second helper starts on macOS, which takes the terminal from every descriptor of
/// its session once the leader of the session ends. The first helper waits with the echo off and
/// reads nothing, so that the end of the process is the only way back: on Windows a read that
/// Ctrl-C ends could give the mode back first. On Windows the helper raises the Ctrl-C of the
/// console itself, as a pseudo-console raises none for a process that does not read. A
/// pseudo-console also gives the input its mode back when the process that set it ends, so on
/// Windows this test does not tell the handler of the prompt apart: the next one does.
#[test]
fn a_prompt_that_ctrl_c_ends_leaves_the_terminal_echoing() {
    let pair = portable_pty::native_pty_system()
        .openpty(PtySize {
            rows: 24,
            cols: 200,
            pixel_width: 0,
            pixel_height: 0,
        })
        .expect("a pseudo-terminal opens");
    let before = settings(pair.master.as_ref());
    let mut child = pair
        .slave
        .spawn_command(helper(
            "a_helper_that_waits_with_the_echo_off",
            QUIET_HELPER,
            "1",
        ))
        .expect("the helper starts in the pseudo-terminal");
    let mut killer = child.clone_killer();
    let (ended, exit) = mpsc::channel();
    thread::spawn(move || {
        let _ = ended.send(child.wait());
    });
    let mut reader = pair
        .master
        .try_clone_reader()
        .expect("the output of the pseudo-terminal reads");
    let (piece, output) = mpsc::channel();
    thread::spawn(move || {
        let mut buffer = vec![0; 64 * 1024];
        while let Ok(count @ 1..) = reader.read(&mut buffer) {
            if piece.send(buffer[..count].to_vec()).is_err() {
                break;
            }
        }
    });
    let writer = pair
        .master
        .take_writer()
        .expect("the input of the pseudo-terminal writes");
    let mut shown = Shown {
        master: pair.master,
        writer,
        output,
        seen: Vec::new(),
    };
    shown.until(QUIET.as_bytes());
    shown.type_in(b"\x03");
    if let Err(why) = exit.recv_timeout(WAIT) {
        let _ = killer.kill();
        panic!("the helper did not end at Ctrl-C within {WAIT:?} ({why:?})");
    }
    assert_eq!(
        before,
        settings(shown.master.as_ref()),
        "the settings of the terminal are as they were before the prompt"
    );
    #[cfg(unix)]
    {
        let master = shown
            .master
            .as_raw_fd()
            .expect("the master of the pseudo-terminal has a descriptor");
        let echoes = super::terminal::echoes_at(master).expect("the settings of the terminal read");
        assert!(
            echoes,
            "the terminal echoes after the prompt that Ctrl-C ended"
        );
    }
    #[cfg(windows)]
    echoes_in_a_second_helper(pair.slave.as_ref(), &mut shown);
}

/// A second helper in the console of `slave` says that it echoes.
#[cfg(windows)]
fn echoes_in_a_second_helper(slave: &dyn portable_pty::SlavePty, shown: &mut Shown) {
    let mut echo = slave
        .spawn_command(helper(
            "a_helper_that_says_whether_its_terminal_echoes",
            ECHO_HELPER,
            "1",
        ))
        .expect("the second helper starts in the pseudo-terminal");
    shown.until(ECHOES.as_bytes());
    let from = shown
        .seen
        .windows(ECHOES.len())
        .rposition(|window| window == ECHOES.as_bytes())
        .expect("the helper said it");
    while !shown.seen[from..].contains(&b'.') {
        match shown.output.recv_timeout(WAIT) {
            Ok(piece) => shown.seen.extend_from_slice(&piece),
            Err(why) => panic!("the second helper said no more ({why:?})"),
        }
    }
    let _ = echo.wait();
    let said = String::from_utf8_lossy(&shown.seen[from..]).into_owned();
    assert!(said.starts_with("the terminal echoes: true."), "{said}");
}

/// On Windows, a prompt that Ctrl-C ends in a console of its own, with no window and no
/// pseudo-console, leaves the console echoing: a console keeps the mode that a process left, so
/// only the handler of the prompt turns the echo on again there.
#[cfg(windows)]
#[test]
fn a_console_of_its_own_echoes_again_after_a_prompt_that_ctrl_c_ends() {
    use std::os::windows::process::CommandExt as _;
    use std::process::{Command, Stdio};
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
    let host = Command::new(std::env::current_exe().expect("the test binary"))
        .args([
            "cli::secrets::prompt::tests::a_host_of_a_console_of_its_own",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(HOST_HELPER, "1")
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()
        .expect("the host starts in a console of its own");
    let said = String::from_utf8_lossy(&host.stdout);
    assert!(
        said.contains("the console echoed before: Ok(true), Ctrl-C passes the host: Ok(())."),
        "{said}"
    );
    assert!(said.contains(&format!("{HOSTED}Ok(true).")), "{said}");
    assert!(said.contains(&format!("{ECHOES}Ok(true).")), "{said}");
}

/// On Windows, a standard input that is the pipe of a pseudo-terminal of msys, as the mintty of
/// Git Bash gives without ConPTY, is a terminal to the standard library and no console: the prompt
/// does not read there.
#[cfg(windows)]
#[test]
fn a_pipe_of_msys_is_no_console_to_prompt_at() {
    use std::process::{Command, Stdio};

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()
        .expect("a runtime of the test");
    let _entered = runtime.enter();
    let name = format!(
        r"\\.\pipe\msys-{:016x}-pty0-from-master",
        u64::from(std::process::id()) << 8 | 29
    );
    let _server = tokio::net::windows::named_pipe::ServerOptions::new()
        .first_pipe_instance(true)
        .create(&name)
        .expect("the pipe of the test is made");
    let input = std::fs::OpenOptions::new()
        .read(true)
        .open(&name)
        .expect("the end of the pipe that a program of msys reads opens");
    let output = Command::new(std::env::current_exe().expect("the test binary"))
        .args([
            "cli::secrets::prompt::tests::a_helper_that_says_what_its_input_is",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(INPUT_HELPER, "1")
        .stdin(Stdio::from(input))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("the helper runs");
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(said.contains("the input is NoConsole."), "{said}");
}
