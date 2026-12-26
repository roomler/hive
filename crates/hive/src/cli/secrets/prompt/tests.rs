//! The prompt in a pseudo-terminal of its own, on the three systems (`portable-pty`: openpty on
//! Linux and macOS, ConPTY on Windows), so that no test touches the terminal of the session that
//! runs it. A helper of this test binary reads one value at the prompt and says only how long it
//! is and whether it is the value that the test typed; the test reads everything that the terminal
//! shows, and finds no form of the value in it. The helper then reads the next line of the terminal
//! as the shell does, which is the line that the test types after the prompt and nothing that was
//! left of a paste. On Linux and macOS the settings of the terminal are the same before the helper
//! and after it.
//!
//! A console of Windows that is no pseudo-console gives other events for the same keys, and keeps
//! the mode that a process left. So there a host in a console of its own starts the helper as well,
//! and types into that console.

use std::io::{Read as _, Write as _};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use hive_testkit::canary::Canary;
use hive_testkit::pty;
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, SlavePty};

use super::keys::{PASTE_ENDS, PASTED};
use super::{Came, NoValue, typed, value_of};

/// The variable that makes [`a_helper_that_reads_one_value_at_the_prompt`] read: the value that
/// the test types, for the helper to compare. Unset, the helper does nothing.
const HELPER: &str = "HIVE_SECRETS_PROMPT_HELPER";

/// The words of the prompt of the helper.
const WORDS: &str = "The value of vault:acme/pty (it is not shown as it is typed): ";

/// What the helper says once it read.
const READ: &str = "the prompt read";

/// What the helper says of a value of several lines.
const SEVERAL: &str = "the prompt failed: more than one line came to the prompt, which reads one, \
                       so nothing was stored";

/// What the helper says before it reads the next line as the shell does.
const SHELL: &str = "the shell reads";

/// What the helper says before the line that it read as the shell does.
const LINE: &str = "the shell read ";

/// What the test types to the shell.
const NEXT: &str = "a line for the shell";

/// What the helper says of a prompt that was stopped.
#[cfg(unix)]
const STOPPED: &str = "the prompt failed: the prompt was stopped";

/// The request to a terminal to mark a paste, and to mark it no more.
#[cfg(unix)]
const MARKED: [&[u8]; 2] = [b"\x1b[?2004h", b"\x1b[?2004l"];

/// The variable that makes [`a_helper_that_says_whether_its_terminal_echoes`] say it.
const ECHO_HELPER: &str = "HIVE_SECRETS_ECHO_HELPER";

/// What that helper says.
const ECHOES: &str = "the terminal echoes: ";

/// The variable that makes [`a_helper_that_waits_with_the_echo_off`] wait.
const QUIET_HELPER: &str = "HIVE_SECRETS_QUIET_HELPER";

/// What that helper writes once the echo is off.
const QUIET: &str = "the echo is off";

/// The variable that makes [`a_helper_that_starts_a_prompt_in_the_background`] start it. Its value
/// is [`JOB_ENDS`] where a signal asks the prompt to end there.
#[cfg(unix)]
const JOB_HELPER: &str = "HIVE_SECRETS_JOB_HELPER";

/// The value of its variable where the prompt is to end.
#[cfg(unix)]
const JOB_ENDS: &str = "ends";

/// The value of its variable where the helper raises its Ctrl-C itself.
const RAISES: &str = "its own Ctrl-C";

/// The value of its variable where the prompt of the helper never hears that it is to end.
#[cfg(windows)]
const HEARS_NOTHING: &str = "a Ctrl-C that it does not hear";

/// The variable that makes [`a_host_of_a_console_of_its_own`] do what it names.
#[cfg(windows)]
const HOST_HELPER: &str = "HIVE_SECRETS_HOST_HELPER";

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
/// that value, never the value. Then it reads the next line of the terminal, and says it.
#[test]
fn a_helper_that_reads_one_value_at_the_prompt() {
    let Ok(expected) = std::env::var(HELPER) else {
        return;
    };
    #[cfg(windows)]
    super::terminal::let_ctrl_c_in();
    match typed(WORDS) {
        Ok(value) => {
            let same = value.expose(|bytes| bytes == expected.as_bytes());
            println!("{READ} {} bytes, the same: {same}", value.len());
        }
        Err(error) => println!("the prompt failed: {error}"),
    }
    println!("{SHELL}.");
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .expect("the terminal gives a line");
    println!("{LINE}{:?}.", line.trim_end());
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
/// [`QUIET_HELPER`] is set: a prompt that reads nothing of what is typed. On Windows it raises the
/// Ctrl-C itself where the variable says so.
#[test]
fn a_helper_that_waits_with_the_echo_off() {
    let Ok(ends) = std::env::var(QUIET_HELPER) else {
        return;
    };
    #[cfg(windows)]
    let ended = super::terminal::quiet_until_ended(QUIET, ends == RAISES, ends != HEARS_NOTHING);
    #[cfg(not(windows))]
    let ended = super::terminal::quiet_until_ended(QUIET);
    if let Err(error) = ended {
        println!("the echo did not go off by {ends}: {error}");
    }
}

/// Starts the helper that reads one value in the background of the terminal, as a shell does with
/// `&`, and once it stands still brings it to the front or asks it to end, where [`JOB_HELPER`] is
/// set.
#[cfg(unix)]
#[test]
fn a_helper_that_starts_a_prompt_in_the_background() {
    use std::os::unix::process::CommandExt as _;
    let Some(what) = std::env::var_os(JOB_HELPER) else {
        return;
    };
    let ends = what == JOB_ENDS;
    let mut prompt = std::process::Command::new(std::env::current_exe().expect("the test binary"))
        .args([
            "cli::secrets::prompt::tests::a_helper_that_reads_one_value_at_the_prompt",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env_remove(JOB_HELPER)
        .env(HELPER, "a value")
        .process_group(0)
        .spawn()
        .expect("the helper starts in the background");
    super::terminal::take_the_job(prompt.id(), ends).expect("the prompt stood still");
    let status = prompt.wait().expect("the prompt ends");
    assert_eq!(status.success(), !ends, "{status:?}");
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
    /// How many requests of ConPTY for the cursor were answered. One answer more than it asked for
    /// would be a key of the prompt.
    answered: usize,
}

/// A helper in a pseudo-terminal.
struct Started {
    id: u32,
    exit: Receiver<std::io::Result<portable_pty::ExitStatus>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
}

impl Started {
    /// Starts `helper` in the pseudo-terminal of `slave`.
    fn start(slave: &dyn SlavePty, helper: CommandBuilder) -> Self {
        let mut child = slave
            .spawn_command(helper)
            .expect("the helper starts in the pseudo-terminal");
        let id = child.process_id().expect("the helper has an id");
        let killer = child.clone_killer();
        let (ended, exit) = mpsc::channel();
        thread::spawn(move || {
            let _ = ended.send(child.wait());
        });
        Self { id, exit, killer }
    }

    /// Waits until every thread of the helper stands still after a signal that stops it.
    #[cfg(target_os = "linux")]
    fn stands_still(&self) {
        let deadline = hive_testkit::runner::process::Deadline::after(WAIT);
        // The state stands after the name of the program, which is in round brackets.
        let stands = |stat: &str| {
            stat.rsplit_once(") ")
                .is_some_and(|(_, of)| of.starts_with('T'))
        };
        let threads = std::path::PathBuf::from(format!("/proc/{}/task", self.id));
        loop {
            let mut each = std::fs::read_dir(&threads).expect("the helper runs");
            if each.all(|thread| {
                let stat = thread.expect("the thread has a folder").path().join("stat");
                std::fs::read_to_string(stat).is_ok_and(|stat| stands(&stat))
            }) {
                return;
            }
            assert!(!deadline.passed(), "the helper does not stand still");
            thread::yield_now();
        }
    }

    /// How the helper ended.
    fn ended(&mut self) -> portable_pty::ExitStatus {
        match self.exit.recv_timeout(WAIT) {
            Ok(status) => status.expect("the end of the helper reads"),
            Err(why) => {
                let _ = self.killer.kill();
                panic!("the helper did not end within {WAIT:?} ({why:?})");
            }
        }
    }
}

impl Shown {
    /// A pseudo-terminal, and the end of it that a helper starts in.
    fn open() -> (Self, Box<dyn SlavePty + Send>) {
        let pair = portable_pty::native_pty_system()
            .openpty(PtySize {
                rows: 24,
                cols: 200,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("a pseudo-terminal opens");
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
        let shown = Self {
            master: pair.master,
            writer,
            output,
            seen: Vec::new(),
            answered: 0,
        };
        (shown, pair.slave)
    }

    /// Reads until the output holds `wanted`, answering ConPTY's request of the cursor.
    fn until(&mut self, wanted: &[u8]) {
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
            for _ in self.answered..asked {
                self.type_in(b"\x1b[1;1R");
            }
            self.answered = asked;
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

/// What the terminal of a helper that read at the prompt showed.
struct Prompted {
    seen: Vec<u8>,
}

impl Prompted {
    /// Holds that the terminal showed none of the values of `canary`.
    fn shows_none_of(&self, canary: &Canary) {
        let found = canary.search("the terminal", &self.seen);
        assert!(found.is_empty(), "the terminal showed the value: {found:?}");
    }
}

/// The name of a terminal that marks a paste, and of one that does not. Only Linux and macOS read
/// it.
const TERMS: [&str; 2] = ["xterm-256color", "dumb"];

/// The prompt as [`prompted_by`] has it, at which `keys` are typed.
fn prompted(term: &str, expected: &str, keys: &[u8], said: &str) -> Prompted {
    prompted_by(term, expected, b"", |shown, _| shown.type_in(keys), said)
}

/// Starts [`a_helper_that_reads_one_value_at_the_prompt`] in a pseudo-terminal of its own by the
/// name `term`, in which `ahead` was typed before, to compare what it reads with `expected`. Once
/// the prompt shows it lets `act` type and send signals to the helper, waits until the terminal
/// shows `said`, types [`NEXT`] to the shell, and reads the terminal until the helper ended. It
/// holds that the shell read that line and nothing before it.
fn prompted_by(
    term: &str,
    expected: &str,
    ahead: &[u8],
    act: impl FnOnce(&mut Shown, u32),
    said: &str,
) -> Prompted {
    let (mut shown, slave) = Shown::open();
    let before = settings(shown.master.as_ref());
    if !ahead.is_empty() {
        shown.type_in(ahead);
        shown.until(ahead);
    }
    let mut helper = helper(
        "a_helper_that_reads_one_value_at_the_prompt",
        HELPER,
        expected,
    );
    helper.env("TERM", term);
    let mut started = Started::start(slave.as_ref(), helper);
    drop(slave);
    shown.until(b"it is not shown as it is typed");
    act(&mut shown, started.id);
    shown.until(said.as_bytes());
    shown.until(SHELL.as_bytes());
    shown.type_in(&[NEXT.as_bytes(), b"\r"].concat());
    shown.until(LINE.as_bytes());
    let status = started.ended();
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
    assert!(status.success(), "the helper ended with {status:?}");
    assert_eq!(
        before, after,
        "the settings of the terminal are as they were before the prompt"
    );
    let line = format!("{LINE}{NEXT:?}.");
    assert!(
        String::from_utf8_lossy(&shown.seen).contains(&line),
        "the shell read what was left of the paste, and not the line that was typed to it alone"
    );
    // Only a terminal that marks a paste is asked to, and no longer than the prompt reads.
    #[cfg(unix)]
    {
        let marked = MARKED.map(|asked| {
            shown
                .seen
                .windows(asked.len())
                .position(|window| window == asked)
        });
        match (term, marked) {
            ("dumb", [None, None]) => {}
            ("dumb", _) => panic!("a terminal that marks no paste was asked to: {marked:?}"),
            (_, [Some(on), Some(off)]) if on < off => {}
            _ => panic!("the marks of a paste did not go on and off: {marked:?}"),
        }
    }
    Prompted { seen: shown.seen }
}

/// What came is a value only where the line ended and nothing else came. In every other case the
/// error says why, whatever the buffer holds of the line.
#[test]
fn a_line_is_a_value_only_where_it_ended_and_nothing_else_came() {
    let given = |read| {
        value_of(read, b"plum and what stood there before".to_vec())
            .map(|value| value.expose(<[u8]>::to_vec))
    };
    let whole = Came {
        filled: 4,
        ended: true,
        ..Came::default()
    };
    assert_eq!(given(Ok(whole)), Ok(b"plum".to_vec()));
    for (came, why) in [
        (
            Came {
                ended: false,
                ..whole
            },
            NoValue::Unended,
        ),
        (
            Came {
                long: true,
                ..whole
            },
            NoValue::TooLong,
        ),
        (
            Came {
                more: true,
                ..whole
            },
            NoValue::SeveralLines,
        ),
        (
            Came {
                unknown: true,
                ..whole
            },
            NoValue::UnknownKey,
        ),
        (Came { cut: true, ..whole }, NoValue::CutPaste),
        (Came { filled: 0, ..whole }, NoValue::Blank),
    ] {
        assert_eq!(given(Ok(came)), Err(why), "{came:?}");
    }
    for (kind, why) in [
        (std::io::ErrorKind::Interrupted, NoValue::Stopped),
        (
            std::io::ErrorKind::BrokenPipe,
            NoValue::Unprompted(std::io::ErrorKind::BrokenPipe),
        ),
        (std::io::ErrorKind::InvalidData, NoValue::NoText),
    ] {
        assert_eq!(given(Err(kind.into())), Err(why));
    }
}

/// A value typed at the prompt is not shown by the terminal and reaches the program whole.
#[test]
fn a_value_typed_at_the_prompt_is_not_shown_and_is_read_whole() {
    let canary = Canary::new(29, 1);
    let value = String::from_utf8(canary.values()[0].clone()).expect("a canary value is text");
    let keys = [value.as_bytes(), b"\r"].concat();
    let said = format!("{READ} {} bytes, the same: true", value.len());
    prompted(TERMS[0], &value, &keys, &said).shows_none_of(&canary);
}

/// An empty line at the prompt is no value, and the prompt says so, not that the standard input
/// gave none.
#[test]
fn an_empty_line_at_the_prompt_is_no_value() {
    prompted(
        TERMS[0],
        "an empty line",
        b"\r",
        "the prompt failed: the line typed at the prompt is empty, which is no value",
    );
}

/// What was typed before the prompt was shown by the terminal and meant for something else, so it
/// is no part of the value.
#[cfg(unix)]
#[test]
fn what_was_typed_before_the_prompt_is_no_part_of_the_value() {
    for ahead in [&b"typed ahead"[..], b"typed ahead\r"] {
        prompted_by(
            TERMS[0],
            "a value",
            ahead.trim_ascii_end(),
            |shown, _| shown.type_in(b"a value\r"),
            &format!("{READ} 7 bytes, the same: true"),
        );
    }
}

/// What the helper says of a key that types no text.
const NO_TEXT: &str = "the prompt failed: a key that types no text came in the line";

/// A key with Ctrl that edits nothing gives no value, as nobody sees what it gave: Ctrl-A and
/// Ctrl-E, which move the cursor of a shell, Ctrl-V, those that hold the output of a program, and
/// the one that suspends it, which stops nothing here. Enter after it ends the line as ever.
#[test]
fn a_line_with_a_key_with_ctrl_that_edits_nothing_is_no_value() {
    for keys in [
        &b"a value\x01\r"[..],
        b"a \x05value\r",
        b"a\x13 va\x11lue\r",
        b"a va\x1alue\r",
        b"\x1a\r",
        b"\x16\r\r",
        // Ctrl with the blank, which a console of Windows gives as another key on each layout of the
        // keyboard: the test runs with the one in use, and `prompt/windows.rs` holds the others.
        b"a value\x00\r",
    ] {
        println!("the keys {:?}", String::from_utf8_lossy(keys));
        prompted(TERMS[0], "a value", keys, NO_TEXT);
    }
}

/// In a paste that the terminal marks, such a character is text, and a tab always is.
#[test]
fn a_control_character_in_a_marked_paste_is_text() {
    let said = format!("{READ} 8 bytes, the same: true");
    let keys = b"\x1b[200~a\x11b\x1ac\x13d\x01\x1b[201~\r";
    prompted(TERMS[0], "a\x11b\x1ac\x13d\x01", keys, &said);
    prompted(TERMS[0], "plum\tjam", b"plum\tjam\r", &said);
}

/// A paste whose first mark comes in two pieces, cut at each of its places, is read whole or gives
/// no value, and never another one: the pseudo-console of Windows takes the first piece of a mark
/// away and hands the rest on as text. It reads 4096 bytes at once, so what is typed before the
/// paste, and taken away by Ctrl-U, puts the cut into the mark with no wait between two pieces.
#[test]
fn a_paste_whose_first_mark_is_cut_is_whole_or_no_value() {
    const AT_ONCE: usize = 4096;
    let whole = format!("{READ} 3 bytes, the same: true");
    for cut in 1..PASTED.len() {
        let mut keys = vec![b'x'; AT_ONCE - cut - 1];
        keys.push(0x15);
        keys.extend([&PASTED[..], b"one", &PASTE_ENDS, b"\r"].concat());
        let seen = prompted(TERMS[0], "one", &keys, SHELL).seen;
        let seen = String::from_utf8_lossy(&seen);
        let refused = cfg!(windows)
            && seen.contains("the prompt failed: a paste came to the prompt in pieces");
        assert!(seen.contains(&whole) || refused, "cut after {cut}: {seen}");
    }
}

/// A key that types no character, as an arrow, gives no value, since the prompt moves no cursor.
#[test]
fn a_line_with_an_arrow_in_it_is_no_value() {
    prompted(TERMS[0], "a value", b"a value\x1b[D\r", NO_TEXT);
}

/// Sends the signal `name` to the process `id`.
#[cfg(unix)]
fn signal(name: &str, id: u32) {
    let sent = std::process::Command::new("kill")
        .args([name, &id.to_string()])
        .status()
        .expect("kill runs");
    assert!(sent.success(), "{sent:?}");
}

/// A prompt that another process stops keeps nothing of the line that was typed in part: once it
/// goes on it ends with an error, and what comes then is no value.
#[cfg(unix)]
#[test]
fn a_prompt_that_was_stopped_gives_no_value() {
    for signals in [&["-TSTP"][..], &["-STOP", "-CONT"]] {
        prompted_by(
            TERMS[0],
            "half of a value",
            b"",
            |shown, id| {
                shown.type_in(b"half of ");
                for name in signals {
                    signal(name, id);
                }
            },
            STOPPED,
        );
    }
}

/// Starts a prompt in the background of a new terminal, and does with it what `what` says.
#[cfg(unix)]
fn in_the_background(what: &str) -> (Shown, Started) {
    let (shown, slave) = Shown::open();
    let job = helper(
        "a_helper_that_starts_a_prompt_in_the_background",
        JOB_HELPER,
        what,
    );
    let started = Started::start(slave.as_ref(), job);
    (shown, started)
}

/// A prompt that a shell starts in the background stands still until it comes to the front, and
/// reads there: that it goes on is no word that it was stopped, as nothing was typed at it yet.
#[cfg(unix)]
#[test]
fn a_prompt_that_was_started_in_the_background_reads_in_front() {
    let (mut shown, mut started) = in_the_background("reads");
    shown.until(b"it is not shown as it is typed");
    shown.type_in(b"a value\r");
    shown.until(format!("{READ} 7 bytes, the same: true").as_bytes());
    shown.until(SHELL.as_bytes());
    shown.type_in(&[NEXT.as_bytes(), b"\r"].concat());
    let status = started.ended();
    assert!(status.success(), "the helper ended with {status:?}");
}

/// A signal that asks a prompt in the background to end ends it there, as `kill` of a shell does.
#[cfg(unix)]
#[test]
fn a_prompt_in_the_background_is_ended_there() {
    let (_shown, mut started) = in_the_background(JOB_ENDS);
    let status = started.ended();
    assert!(status.success(), "the helper ended with {status:?}");
}

/// The line ends that a terminal gives for those of a paste.
const LINE_ENDS: [&[u8]; 3] = [b"\r", b"\n", b"\r\n"];

/// What a terminal gives for a paste of `text`: each of its line ends as `line_end`, and where
/// `term` marks a paste, the marks before and after it.
fn pasted(term: &str, text: &[u8], line_end: &[u8]) -> Vec<u8> {
    let text = text.split(|&byte| byte == b'\n').collect::<Vec<_>>();
    let text = text.join(line_end);
    if term == TERMS[0] {
        [&PASTED[..], &text, &PASTE_ENDS].concat()
    } else {
        text
    }
}

/// A value of several lines that is pasted at the prompt gives no value, and nothing of it is shown
/// or reaches the shell after the prompt: whatever its line ends are, also where its last line has
/// no line end, where its first line is empty, where its first line ends with what the prompt reads
/// at once, so that the next line is met by the look after the line end alone, and where it is
/// longer than what a terminal holds.
#[test]
fn a_pasted_value_of_several_lines_is_refused_and_none_of_it_reaches_the_shell() {
    let canary = Canary::new(29, 120);
    let lines = canary.values();
    let value = String::from_utf8(lines[0].clone()).expect("a canary value is text");
    let mut at_once = lines.concat();
    at_once.truncate(super::terminal::PIECE - 1);
    let three = lines[..3].join(&b'\n');
    let all = [&lines.join(&b'\n')[..], b"\n"].concat();
    let mut cases = vec![
        (TERMS[1], [&three[..], b"\n"].concat(), LINE_ENDS[0]),
        (TERMS[1], [b"\n", &lines[1][..]].concat(), LINE_ENDS[0]),
        (
            TERMS[1],
            [&at_once[..], b"\n", &lines[1]].concat(),
            LINE_ENDS[0],
        ),
        (TERMS[0], all.clone(), LINE_ENDS[0]),
        (TERMS[1], all, LINE_ENDS[1]),
    ];
    for term in TERMS {
        cases.extend(LINE_ENDS.map(|line_end| (term, three.clone(), line_end)));
    }
    for (term, text, line_end) in cases {
        let keys = pasted(term, &text, line_end);
        prompted(term, &value, &keys, SEVERAL).shows_none_of(&canary);
    }
}

/// A pasted value of one line is read whole, whatever its line end is and whether the paste holds
/// it, also with letters past the first plane of Unicode, and where the line is longer than a
/// terminal that reads by lines takes.
#[test]
fn a_pasted_value_of_one_line_is_read_whole() {
    let canary = Canary::new(29, 200);
    let short = canary.values()[0].clone();
    let wide = [
        "\u{1f351}".as_bytes(),
        &short,
        "\u{e9}\u{4e2d}\u{1f351}".as_bytes(),
    ]
    .concat();
    let long = canary.values().concat();
    let mut cases = vec![
        (TERMS[0], &short, false, LINE_ENDS[0]),
        (TERMS[0], &long, true, LINE_ENDS[0]),
        (TERMS[1], &long, true, LINE_ENDS[1]),
    ];
    for term in TERMS {
        cases.extend(LINE_ENDS.map(|line_end| (term, &wide, true, line_end)));
    }
    for (term, value, whole_line, line_end) in cases {
        let end = if whole_line { &b"\n"[..] } else { b"" };
        let mut keys = pasted(term, &[value, end].concat(), line_end);
        if !whole_line {
            keys.push(b'\r');
        }
        let expected = String::from_utf8(value.clone()).expect("the value is text");
        let said = format!("{READ} {} bytes, the same: true", value.len());
        prompted(term, &expected, &keys, &said).shows_none_of(&canary);
    }
}

/// A line that is longer than any value, and what comes after it, give no value, and nothing of
/// them reaches the shell.
#[test]
fn a_line_longer_than_any_value_is_refused_and_none_of_it_reaches_the_shell() {
    let canary = Canary::new(29, 2);
    let value = String::from_utf8(canary.values()[1].clone()).expect("a canary value is text");
    let long = value.repeat(super::MOST / value.len() + 1);
    let text = format!("{long}\n{value}");
    let keys = pasted(TERMS[0], text.as_bytes(), LINE_ENDS[0]);
    let said = "the prompt failed: the value is longer than any store keeps";
    prompted(TERMS[0], &value, &keys, said).shows_none_of(&canary);
}

/// A second reader of a pseudo-terminal. Linux alone keeps what waits for one once the leader of
/// the session ends.
#[cfg(target_os = "linux")]
struct Second(std::fs::File);

#[cfg(target_os = "linux")]
impl Second {
    fn of(shown: &Shown) -> Self {
        use std::os::unix::fs::OpenOptionsExt as _;
        let name = shown.master.tty_name().expect("the terminal has a name");
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOCTTY)
            .open(name)
            .expect("the terminal opens a second time");
        Self(file)
    }

    /// Whether anything waits in the terminal.
    fn waits(&self) -> bool {
        use std::os::fd::AsRawFd as _;
        super::terminal::waits_at(self.0.as_raw_fd()).expect("the terminal says it") > 0
    }

    /// Waits until as many bytes wait in the terminal.
    #[cfg(target_os = "linux")]
    fn holds(&self, bytes: usize) {
        use std::os::fd::AsRawFd as _;
        let deadline = hive_testkit::runner::process::Deadline::after(WAIT);
        loop {
            let waits =
                super::terminal::waits_at(self.0.as_raw_fd()).expect("the terminal says it");
            if usize::try_from(waits).is_ok_and(|waits| waits == bytes) {
                return;
            }
            assert!(!deadline.passed(), "{waits} bytes wait, and not {bytes}");
            thread::yield_now();
        }
    }

    /// Waits until something waits in the terminal, or nothing does.
    fn until(&self, waits: bool) {
        let deadline = hive_testkit::runner::process::Deadline::after(WAIT);
        while self.waits() != waits {
            assert!(!deadline.passed(), "what was typed waits: {}", !waits);
            thread::yield_now();
        }
    }

    /// Holds that nothing waits in the terminal and that it echoes, as it did before the prompt.
    fn is_as_before(&self) {
        use std::os::fd::AsRawFd as _;
        assert!(!self.waits(), "something waits in the terminal");
        let echoes = super::terminal::echoes_at(self.0.as_raw_fd());
        assert!(echoes.expect("the terminal says it"));
    }
}

/// A prompt that another process ends, or whose terminal ends, takes what waits in the terminal
/// away, so that a value that was typed in part does not reach the shell, and turns the echo on
/// again. The helper waits with the echo off and reads nothing.
#[cfg(target_os = "linux")]
#[test]
fn a_prompt_that_another_process_ends_leaves_nothing_in_the_terminal() {
    for name in ["-TERM", "-HUP", "-QUIT"] {
        let (mut shown, slave) = Shown::open();
        let second = Second::of(&shown);
        let quiet = helper(
            "a_helper_that_waits_with_the_echo_off",
            QUIET_HELPER,
            RAISES,
        );
        let mut started = Started::start(slave.as_ref(), quiet);
        shown.until(QUIET.as_bytes());
        shown.type_in(b"half of a value");
        second.until(true);
        signal(name, started.id);
        let status = started.ended();
        assert!(!status.success(), "{name} ends the prompt: {status:?}");
        second.is_as_before();
        shown.until(MARKED[1]);
    }
}

/// Ctrl-C in the middle of a paste that comes slowly takes the rest of the paste away before the
/// prompt ends, also where the prompt had read nothing of the paste as Ctrl-C came: the terminal
/// keeps what waits in it at Ctrl-C, or the prompt would not know that a paste began.
#[cfg(target_os = "linux")]
#[test]
fn ctrl_c_inside_a_paste_leaves_nothing_of_it_in_the_terminal() {
    const BEGINS: &[u8] = b"\x1b[200~the first line\rthe next";
    const GOES_ON: &[u8] = b" line";
    for stands_still in [false, true] {
        let (mut shown, slave) = Shown::open();
        let second = Second::of(&shown);
        let reads = helper(
            "a_helper_that_reads_one_value_at_the_prompt",
            HELPER,
            "a value",
        );
        let mut started = Started::start(slave.as_ref(), reads);
        shown.until(b"it is not shown as it is typed");
        if stands_still {
            signal("-STOP", started.id);
            started.stands_still();
        }
        shown.type_in(BEGINS);
        if !stands_still {
            second.until(false);
        }
        shown.type_in(b"\x03");
        shown.type_in(GOES_ON);
        if stands_still {
            second.holds(BEGINS.len() + GOES_ON.len());
            signal("-CONT", started.id);
        }
        shown.type_in(b"\rthe third line\r\x1b[201~");
        let status = started.ended();
        assert!(!status.success(), "Ctrl-C ends the prompt: {status:?}");
        second.is_as_before();
    }
}

/// A prompt that Ctrl-C ends gives the terminal its settings back, so that the shell after it
/// echoes: on Linux and macOS the settings, read from the master of the pseudo-terminal, are as
/// they were before and echo, and on Windows a second helper in the same console finds it
/// echoing. No second helper starts on macOS, which takes the terminal from every descriptor of
/// its session once the leader of the session ends. One helper waits with the echo off and reads
/// nothing, so that the end of the process is the only way back, and on Windows it raises the
/// Ctrl-C of the console itself, as a pseudo-console raises none for a process that does not read.
/// The other reads at the prompt, where half of a value was typed. A pseudo-console also gives the
/// input its mode back when the process that set it ends, so on Windows this test does not tell the
/// handler of the prompt apart: the host of a console of its own does.
#[test]
fn a_prompt_that_ctrl_c_ends_leaves_the_terminal_echoing() {
    let waits = helper(
        "a_helper_that_waits_with_the_echo_off",
        QUIET_HELPER,
        RAISES,
    );
    let reads = helper(
        "a_helper_that_reads_one_value_at_the_prompt",
        HELPER,
        "half of a value",
    );
    ctrl_c_ends(waits, QUIET, b"\x03");
    ctrl_c_ends(
        reads,
        "it is not shown as it is typed",
        b"half of a value\x03",
    );
}

/// Starts `quiet` in a pseudo-terminal, types `keys` once it shows `words`, and holds that Ctrl-C
/// ends it and that the terminal echoes after it.
fn ctrl_c_ends(quiet: CommandBuilder, words: &str, keys: &[u8]) {
    let (mut shown, slave) = Shown::open();
    let before = settings(shown.master.as_ref());
    let mut started = Started::start(slave.as_ref(), quiet);
    shown.until(words.as_bytes());
    shown.type_in(keys);
    let status = started.ended();
    assert!(!status.success(), "Ctrl-C ends the prompt: {status:?}");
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
    {
        let echo = helper(
            "a_helper_that_says_whether_its_terminal_echoes",
            ECHO_HELPER,
            "1",
        );
        let mut started = Started::start(slave.as_ref(), echo);
        shown.until(format!("{ECHOES}true.").as_bytes());
        started.ended();
    }
}

/// A console of Windows of its own, with no window and no pseudo-console.
#[cfg(windows)]
mod console {
    use std::fs::OpenOptions;
    use std::io::{Read as _, Write as _};
    use std::os::windows::process::CommandExt as _;
    use std::process::{Child, Command, ExitStatus, Stdio};
    use std::sync::mpsc::{self, Receiver};
    use std::thread;

    use hive_testkit::runner::process::Deadline;
    use windows_sys::Win32::Foundation::STATUS_CONTROL_C_EXIT;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    use super::super::terminal::{
        echoes, gives_marks, let_ctrl_c_pass, modes, raise_ctrl_c, row_of_the_cursor, type_in,
        waits,
    };
    use super::{
        HEARS_NOTHING, HELPER, HOST_HELPER, LINE, LINE_ENDS, NEXT, QUIET, QUIET_HELPER, READ,
        SEVERAL, SHELL, TERMS, WAIT, WORDS, pasted,
    };

    /// What the host does, by the value of [`HOST_HELPER`].
    const READS: &str = "reads";
    const ENDS: &str = "ends";

    /// The test `name` of this binary, to start as a process with `variable` set to `value`.
    fn test(name: &str, variable: &str, value: &str) -> Command {
        let mut test = Command::new(std::env::current_exe().expect("the test binary"));
        test.args([
            &format!("cli::secrets::prompt::tests::{name}"),
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env_remove(HOST_HELPER)
        .env(variable, value);
        test
    }

    /// Runs the host in a console of its own, which does `what`, and holds what it says.
    fn hosted(what: &str) {
        let host = test("console::a_host_of_a_console_of_its_own", HOST_HELPER, what)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .output()
            .expect("the host starts in a console of its own");
        let said = [host.stdout, host.stderr].concat();
        let said = String::from_utf8_lossy(&said);
        assert!(host.status.success(), "{said}");
        assert!(said.contains(&format!("the host {what}.")), "{said}");
    }

    /// Waits until `holds` is true.
    fn until(what: &str, holds: impl Fn() -> bool) {
        let deadline = Deadline::after(WAIT);
        while !holds() {
            assert!(!deadline.passed(), "{what}");
            thread::yield_now();
        }
    }

    /// A helper at its prompt in this console.
    struct Prompt {
        /// The modes of the console before the prompt.
        before: [u32; 2],
        helper: Child,
        says: Receiver<Vec<u8>>,
        said: String,
    }

    /// A helper holds the output of its host open, so one that outlasted a host that failed would
    /// keep the test that reads that output waiting, and no failure would show.
    impl Drop for Prompt {
        fn drop(&mut self) {
            let _ = self.helper.kill();
            let _ = self.helper.wait();
        }
    }

    impl Prompt {
        /// Starts the helper that reads one value, to compare it with `expected`.
        fn reading(expected: &str) -> Self {
            let name = "a_helper_that_reads_one_value_at_the_prompt";
            Self::start(test(name, HELPER, expected), WORDS.trim_end())
        }

        /// Starts the helper that waits with the echo off and reads nothing, until what `ends` names.
        fn waiting(ends: &str) -> Self {
            let name = "a_helper_that_waits_with_the_echo_off";
            Self::start(test(name, QUIET_HELPER, ends), QUIET)
        }

        /// Starts `helper` and waits until the console shows `words`, after which it takes keys.
        fn start(mut helper: Command, words: &str) -> Self {
            let before = modes().expect("the console says its modes");
            let console = OpenOptions::new()
                .read(true)
                .write(true)
                .open("CONIN$")
                .expect("the console of the host opens");
            let mut helper = helper
                .stdin(Stdio::from(console))
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .expect("the helper starts in the console of the host");
            let mut output = helper.stdout.take().expect("the helper says something");
            let (piece, says) = mpsc::channel();
            thread::spawn(move || {
                let mut buffer = [0; 1024];
                while let Ok(count @ 1..) = output.read(&mut buffer) {
                    if piece.send(buffer[..count].to_vec()).is_err() {
                        break;
                    }
                }
            });
            let prompt = Self {
                before,
                helper,
                says,
                said: String::new(),
            };
            until("the prompt shows", || {
                row_of_the_cursor().expect("the console shows") == words
            });
            assert!(!echoes().expect("the console says it"));
            assert!(gives_marks().expect("the console says it"));
            prompt
        }

        /// Reads what the helper says until it said `wanted`.
        fn until(&mut self, wanted: &str) {
            while !self.said.contains(wanted) {
                match self.says.recv_timeout(WAIT) {
                    Ok(piece) => self.said.push_str(&String::from_utf8_lossy(&piece)),
                    Err(why) => panic!("no {wanted:?} ({why}): {}", self.said),
                }
            }
        }

        /// How the helper ended. The console has the modes then that it had before the prompt.
        fn ended(&mut self) -> ExitStatus {
            let deadline = Deadline::after(WAIT);
            loop {
                if let Some(status) = self.helper.try_wait().expect("the helper reads") {
                    let after = modes().expect("the console says its modes");
                    assert_eq!(after, self.before, "the modes of the input and the output");
                    return status;
                }
                assert!(!deadline.passed(), "the helper ends");
                thread::yield_now();
            }
        }
    }

    /// The units of UTF-16 of `keys`.
    fn units(keys: &[u8]) -> Vec<u16> {
        let text = std::str::from_utf8(keys).expect("the keys are text");
        text.encode_utf16().collect()
    }

    /// Types `text` into this console.
    fn types(text: &str) {
        type_in(&text.encode_utf16().collect::<Vec<_>>()).expect("the console takes what is typed");
    }

    /// Types `keys`, in units of UTF-16, at a prompt of this console, in which `ahead` was typed
    /// before, and holds that the helper says `said`, that the console shows none of the keys, and
    /// that the shell after the prompt reads the next line alone.
    fn reads(expected: &str, ahead: &str, keys: &[u16], said: &str) {
        types(ahead);
        let mut prompt = Prompt::reading(expected);
        type_in(keys).expect("the console takes what is typed");
        prompt.until(&format!("{SHELL}."));
        assert!(prompt.said.contains(said), "{keys:?}: {}", prompt.said);
        assert_eq!(row_of_the_cursor().expect("the console shows"), "");
        assert!(echoes().expect("the console says it"));
        types(&format!("{NEXT}\r"));
        prompt.until(&format!("{LINE}{NEXT:?}."));
        prompt.ended();
    }

    /// Ends `prompt` by Ctrl-C after `typed` was typed at it, types `rest` as the prompt ends, and
    /// holds that the console echoes after it and that nothing waits in it.
    fn ends(mut prompt: Prompt, typed: &str, rest: &str) {
        types(typed);
        raise_ctrl_c().expect("Ctrl-C is raised");
        types(rest);
        let status = prompt.ended();
        assert_eq!(status.code(), Some(STATUS_CONTROL_C_EXIT));
        assert!(echoes().expect("the console says it"));
        assert_eq!(waits().expect("the console says it"), 0);
        // The words of this prompt still stand on the row of the cursor, for which the next waits.
        OpenOptions::new()
            .write(true)
            .open("CONOUT$")
            .and_then(|mut console| console.write_all(b"\r\n"))
            .expect("the console takes a line end");
    }

    /// In a console of its own, does what [`HOST_HELPER`] names, and says so.
    #[test]
    fn a_host_of_a_console_of_its_own() {
        let Ok(what) = std::env::var(HOST_HELPER) else {
            return;
        };
        assert!(echoes().expect("the console says it"));
        if what == ENDS {
            let_ctrl_c_pass().expect("Ctrl-C passes the host by");
            for hears in ["the Ctrl-C of its host", HEARS_NOTHING] {
                ends(Prompt::waiting(hears), "half of a value", "");
            }
            ends(Prompt::reading("a value"), "half of a value", "");
            for begins in ["\x1b[200~the next", "\x1b[200~the first line\nthe next"] {
                ends(Prompt::reading("a value"), begins, " line\nand\n\x1b[201~");
            }
        } else {
            let value = "\u{1f351} pl\u{fc}m \u{4e2d}\u{1f351}";
            let whole = format!("{READ} {} bytes, the same: true", value.len());
            for term in TERMS {
                for line_end in LINE_ENDS {
                    let one = pasted(term, format!("{value}\n").as_bytes(), line_end);
                    reads(value, "", &units(&one), &whole);
                    let two = pasted(term, format!("{value}\n{value}").as_bytes(), line_end);
                    reads(value, "", &units(&two), SEVERAL);
                }
            }
            let typed = units(format!("{value}\r").as_bytes());
            reads(value, "typed ahead", &typed, &whole);
            reads(value, "typed ahead\r", &typed, &whole);
        }
        println!("the host {what}.");
    }

    /// In a console of its own the prompt reads a pasted line whole and refuses several, whatever
    /// their line ends are and whether the console marks the paste, and what was typed before the
    /// prompt is no part of the value.
    #[test]
    fn a_console_of_its_own_gives_one_line_and_refuses_several() {
        hosted(READS);
    }

    /// A prompt that Ctrl-C ends leaves its console echoing and nothing in it of what was typed or
    /// pasted, also where the rest of a paste is still to come, and where the prompt does not hear
    /// that it is to end, for which the handler gives the modes back: a console keeps the mode that a
    /// process left and what waits in it, so only the handler of the prompt turns the echo on
    /// again there.
    #[test]
    fn a_console_of_its_own_echoes_again_after_a_prompt_that_ctrl_c_ends() {
        hosted(ENDS);
    }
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
