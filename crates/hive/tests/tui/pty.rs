//! The binary in a pseudo-terminal, on the three systems: it starts, draws, takes a key, quits,
//! and leaves the terminal as it found it; a cockpit that panics leaves it so too, and a panic of
//! any of its threads ends it, after which nothing draws. Ctrl+C ends it while its first load
//! waits on a daemon that does not answer.
//!
//! Each test opens a pseudo-terminal of its own with `portable-pty` (openpty on Linux and macOS,
//! ConPTY on Windows), so no test touches the terminal of the session that runs it. A thread reads
//! what the program writes and passes it on a channel, and every wait is the timeout of a channel:
//! for output, and for the end of the program, which a thread of its own waits for. A test ends
//! the program it started whatever happens: the drop of [`Pty`] kills a program that still runs.
//!
//! ConPTY draws the screen again in its own words, so the tests read the text with the sequences
//! taken out, and the sequences of the alternate screen and of the cursor ([`term::restored`]),
//! never the bytes as the program wrote them. On Linux and macOS the settings of the terminal
//! (termios) are the same before the program and after it. On Windows the mode of the console's
//! input is: a program of the test's own runs the program under test in the same pseudo-terminal
//! and writes the mode before it and after it ([`a_helper_that_measures_the_console`]), and the
//! two are the same. The product holds no switch for a test.
//!
//! The cockpit runs against `hive daemon` of this build, over a home whose store holds the seed log
//! of the kit ([`served`]), so that its first frame has rows and a key selects one. The smoke asks
//! the installation of that home, which names the node of the home's ids, as the mock server of the
//! kit does not.

use std::io::{Read as _, Write as _};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use hive_testkit::mock_api::logs;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::server::Server;
use hive_tui::term;
use portable_pty::{ChildKiller, CommandBuilder, ExitStatus, MasterPty, PtySize};

/// The most that a test waits for the first frame: a bound far past what a start takes, which
/// only a failure reaches, since a debug build on a loaded machine starts slowly.
const START_WAIT: Duration = Duration::from_secs(90);

/// The most that a test waits for any later output, and for the end of the program.
const WAIT: Duration = Duration::from_secs(30);

/// The most output that a test reads before it gives up looking for a text.
const OUTPUT_MOST: usize = 16 * 1024 * 1024;

/// The variable that makes [`a_helper_that_panics_inside_the_guard`] panic: unset, it does
/// nothing.
const HELPER: &str = "HIVE_TUI_PANIC_HELPER";

/// What the helper's panic says.
const PANIC: &str = "the helper panics inside the guard";

/// The variable that makes [`a_helper_whose_other_thread_panics`] run: unset, it does nothing.
const THREAD_HELPER: &str = "HIVE_TUI_THREAD_PANIC_HELPER";

/// What the panic of the helper's other thread says.
const THREAD_PANIC: &str = "a thread beside the drawing panics";

/// What the helper draws for each key that it reads.
const DRAWN: &str = "drawn after";

/// The variable that makes [`a_helper_that_measures_the_console`] run the program whose words it
/// holds, split by [`WORDS`]: unset, the helper does nothing.
#[cfg(windows)]
const MEASURE: &str = "HIVE_TUI_MEASURE_HELPER";

/// What splits the words of the program that the measuring helper runs.
#[cfg(windows)]
const WORDS: char = '\u{1f}';

/// What the measuring helper writes before the mode of the console's input before the program, and
/// after it: words without a space, which ConPTY may draw as a move of the cursor.
#[cfg(windows)]
const MODE_BEFORE: &str = "console-input-mode-before=";
#[cfg(windows)]
const MODE_AFTER: &str = "console-input-mode-after=";

/// The sequence that draws in reverse, as the selected row is drawn.
const REVERSE: &[u8] = b"\x1b[7m";

/// The request of the position of the cursor, which ConPTY sends as it starts and waits on.
const ASKS_POSITION: &[u8] = b"\x1b[6n";

/// The server that the cockpit under test reads: `hive daemon` of this build, a program of its own
/// as a person starts it, over a home whose store holds the seed log of the kit
/// ([`crate::served::daemon`]). It serves within [`START_WAIT`], a bound for a debug build on a
/// loaded machine.
fn served() -> Box<dyn Server> {
    Box::new(crate::served::daemon(&logs().join("seed"), START_WAIT))
}

/// A program in a pseudo-terminal of its own.
struct Pty {
    /// The side of the terminal that the test holds. Dropped, it ends the pseudo-terminal, after
    /// which the reader sees the end of the output.
    master: Option<Box<dyn MasterPty + Send>>,
    /// What the test types.
    writer: Option<Box<dyn std::io::Write + Send>>,
    /// What ends the program.
    killer: Box<dyn ChildKiller + Send + Sync>,
    /// The output, in the pieces that the reader read. Closed at the end of the output.
    output: Receiver<Vec<u8>>,
    /// The end of the program.
    exit: Receiver<std::io::Result<ExitStatus>>,
    /// How the program ended, once it did.
    ended: Option<ExitStatus>,
    /// All the output so far.
    seen: Vec<u8>,
    /// Whether the end of the output came.
    closed: bool,
    /// The settings of the terminal before the program started, where the system has them.
    before: Option<String>,
}

impl Pty {
    /// Starts the command in a pseudo-terminal of this many columns and rows: on Windows, under the
    /// measuring helper ([`measured`]).
    fn start(command: CommandBuilder, cols: u16, rows: u16) -> Self {
        #[cfg(windows)]
        let command = measured(command);
        let pair = portable_pty::native_pty_system()
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("a pseudo-terminal opens");
        let before = settings(pair.master.as_ref());
        let mut child = pair
            .slave
            .spawn_command(command)
            .expect("the program starts in the pseudo-terminal");
        // The program holds the other side now: the test lets its own go, so that the end of the
        // program ends the output on Linux and macOS.
        drop(pair.slave);
        let killer = child.clone_killer();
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
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if piece.send(buffer[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        let writer = pair
            .master
            .take_writer()
            .expect("the input of the pseudo-terminal writes");
        Self {
            master: Some(pair.master),
            writer: Some(writer),
            killer,
            output,
            exit,
            ended: None,
            seen: Vec::new(),
            closed: false,
            before,
        }
    }

    /// Types these bytes.
    fn send(&mut self, bytes: &[u8]) {
        let writer = self.writer.as_mut().expect("the input is open");
        writer
            .write_all(bytes)
            .expect("the pseudo-terminal takes input");
        writer.flush().expect("the pseudo-terminal takes input");
    }

    /// Types these bytes where the input still takes them: after the end of the program, a system
    /// may refuse them.
    fn try_send(&mut self, bytes: &[u8]) {
        if let Some(writer) = self.writer.as_mut() {
            let _ = writer.write_all(bytes).and_then(|()| writer.flush());
        }
    }

    /// Takes the next piece of output within `wait`, answering ConPTY's request of the position
    /// of the cursor, or says that none came or that the output ended.
    fn take(&mut self, wait: Duration) -> Result<(), String> {
        match self.output.recv_timeout(wait) {
            Ok(piece) => {
                let from = self.seen.len().saturating_sub(ASKS_POSITION.len() - 1);
                self.seen.extend_from_slice(&piece);
                let asked = self.seen[from..]
                    .windows(ASKS_POSITION.len())
                    .filter(|window| *window == ASKS_POSITION)
                    .count();
                for _ in 0..asked {
                    if self.writer.is_some() {
                        self.send(b"\x1b[1;1R");
                    }
                }
                Ok(())
            }
            Err(RecvTimeoutError::Timeout) => Err(format!("no output came within {wait:?}")),
            Err(RecvTimeoutError::Disconnected) => {
                self.closed = true;
                Err("the output ended".to_owned())
            }
        }
    }

    /// Reads until the text of the output after `from` holds every one of `texts`, each piece
    /// within `wait`, and gives where the output stands then.
    fn until(&mut self, from: usize, texts: &[&str], wait: Duration) -> usize {
        loop {
            let text = plain(&self.seen[from.min(self.seen.len())..]);
            if texts.iter().all(|wanted| text.contains(wanted)) {
                return self.seen.len();
            }
            assert!(
                self.seen.len() < OUTPUT_MOST,
                "{OUTPUT_MOST} bytes came and not {texts:?}"
            );
            if let Err(why) = self.take(wait) {
                panic!(
                    "waiting for {texts:?}: {why}; the text so far:\n{}",
                    plain(&self.seen)
                );
            }
        }
    }

    /// Reads until the output after `from` holds these bytes, each piece within `wait`.
    fn until_bytes(&mut self, from: usize, wanted: &[u8], wait: Duration) {
        while !self.seen[from.min(self.seen.len())..]
            .windows(wanted.len())
            .any(|window| window == wanted)
        {
            assert!(
                self.seen.len() < OUTPUT_MOST,
                "{OUTPUT_MOST} bytes came and not {wanted:?}"
            );
            if let Err(why) = self.take(wait) {
                panic!("waiting for {:?}: {why}", String::from_utf8_lossy(wanted));
            }
        }
    }

    /// Waits within `wait` for the program to end, then ends the pseudo-terminal and reads the
    /// output to its end. Gives how the program ended.
    fn finish(&mut self, wait: Duration) -> ExitStatus {
        let status = match self.exit.recv_timeout(wait) {
            Ok(status) => status.expect("the end of the program reads"),
            Err(why) => panic!(
                "the program did not end within {wait:?} ({why:?}); the text so far:\n{}",
                plain(&self.seen)
            ),
        };
        self.ended = Some(status.clone());
        // The settings stay readable while the test holds its side.
        let after = self
            .master
            .as_ref()
            .and_then(|master| settings(master.as_ref()));
        assert_eq!(
            self.before, after,
            "the settings of the terminal are as they were before the program"
        );
        self.writer = None;
        self.master = None;
        while !self.closed {
            if let Err(why) = self.take(wait)
                && !self.closed
            {
                panic!("the output did not end after the program: {why}");
            }
        }
        #[cfg(windows)]
        {
            let text = plain(&self.seen);
            let before = mode(&text, MODE_BEFORE, false);
            let after = mode(&text, MODE_AFTER, true);
            assert!(
                before.is_some() && after.is_some(),
                "the measuring helper wrote the mode of the console's input before and after; the text:\n{text}"
            );
            assert_eq!(
                before, after,
                "the mode of the console's input is as it was before the program"
            );
        }
        status
    }
}

impl Drop for Pty {
    /// Ends the program where it still runs, and waits for its end, whatever the test found.
    fn drop(&mut self) {
        if self.ended.is_none() {
            let _ = self.killer.kill();
            let _ = self.exit.recv_timeout(WAIT);
        }
        self.writer = None;
        self.master = None;
    }
}

/// The command run by the measuring helper of this test binary in the same pseudo-terminal, which
/// writes the mode of the console's input before and after it, and ends with its code
/// ([`a_helper_that_measures_the_console`]). Its environment and its folder stay the command's.
#[cfg(windows)]
fn measured(mut command: CommandBuilder) -> CommandBuilder {
    let words: Vec<String> = command
        .get_argv()
        .iter()
        .map(|word| {
            word.to_str()
                .expect("the words of the command are text")
                .to_owned()
        })
        .collect();
    let helper = std::env::current_exe().expect("the test binary");
    *command.get_argv_mut() = vec![
        helper.into_os_string(),
        "pty::a_helper_that_measures_the_console".into(),
        "--exact".into(),
        "--nocapture".into(),
        "--quiet".into(),
        "--test-threads=1".into(),
    ];
    command.env(MEASURE, words.join(&WORDS.to_string()));
    command
}

/// The mode that the measuring helper wrote after `label` in `text`, the first or the last time.
#[cfg(windows)]
fn mode(text: &str, label: &str, last: bool) -> Option<String> {
    let at = if last {
        text.rfind(label)
    } else {
        text.find(label)
    }?;
    let value: String = text[at + label.len()..]
        .chars()
        .take_while(char::is_ascii_hexdigit)
        .collect();
    (!value.is_empty()).then_some(value)
}

/// The settings of the terminal (termios) as text, where the system has them: Linux and macOS.
fn settings(master: &dyn MasterPty) -> Option<String> {
    #[cfg(unix)]
    {
        master.get_termios().map(|termios| {
            format!(
                "{:?} {:?} {:?} {:?} {:?}",
                termios.input_flags,
                termios.output_flags,
                termios.control_flags,
                termios.local_flags,
                termios.control_chars
            )
        })
    }
    #[cfg(not(unix))]
    {
        let _ = master;
        None
    }
}

/// The text of the output with the sequences of the terminal taken out: what a person reads.
fn plain(output: &[u8]) -> String {
    let text = String::from_utf8_lossy(output);
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => match chars.next() {
                // A control sequence: parameters and intermediates, then a final byte.
                Some('[') => {
                    for c in chars.by_ref() {
                        if ('\x40'..='\x7e').contains(&c) {
                            break;
                        }
                    }
                }
                // A command of the operating system, to BEL or ST.
                Some(']') => {
                    while let Some(c) = chars.next() {
                        if c == '\x07' || (c == '\x1b' && chars.next_if_eq(&'\\').is_some()) {
                            break;
                        }
                    }
                }
                // A sequence of two characters, or one that names a character set.
                Some('(' | ')') => {
                    chars.next();
                }
                _ => {}
            },
            '\r' | '\n' => plain.push('\n'),
            c if c.is_control() => {}
            c => plain.push(c),
        }
    }
    plain
}

/// The command of `hive tui` in the home of a server, with nothing of the environment that would
/// change what it draws, and in a folder of the test's own.
fn cockpit(home: &Path) -> CommandBuilder {
    let mut command = CommandBuilder::new(env!("CARGO_BIN_EXE_hive"));
    command.arg("tui");
    command.env("HIVE_HOME", home);
    command.env("TERM", "xterm-256color");
    command.env_remove("NO_COLOR");
    command.cwd(home);
    command
}

/// The last place in `output` of a sequence that starts with `start` and ends with `mode`.
fn last_at(output: &[u8], start: &[u8], mode: u8) -> Option<usize> {
    let sequence = [start, &[mode]].concat();
    output
        .windows(sequence.len())
        .rposition(|window| window == sequence.as_slice())
}

#[test]
fn the_cockpit_starts_draws_takes_a_key_and_quits_leaving_the_terminal_as_found() {
    let server = served();
    // The home is the daemon's: its installation names the node of the home's ids, and not the
    // node of the seed log's installation, which the mock server of the kit names.
    assert_eq!(
        crate::served::node_of(server.as_ref(), WAIT),
        crate::served::node(),
        "the server of the home is hive daemon over the home's ids"
    );
    let mut pty = Pty::start(cockpit(server.home()), 120, 40);

    // The first frame, down to its key line, with no row selected.
    let drawn = pty.until(0, &["HIVE", "NEEDS YOU", "RUNS", "quit"], START_WAIT);
    assert!(
        !pty.seen
            .windows(REVERSE.len())
            .any(|window| window == REVERSE),
        "no row is selected before a key"
    );
    // j selects the first row, which the next frame draws in reverse.
    pty.send(b"j");
    pty.until_bytes(drawn, REVERSE, WAIT);
    pty.send(b"q");
    let status = pty.finish(WAIT);

    assert!(
        status.success(),
        "q ends the cockpit with 0: {status:?}; the text:\n{}",
        plain(&pty.seen)
    );
    assert!(
        term::restored(&pty.seen),
        "the terminal is left as the cockpit found it"
    );
    // Where the sequences of the alternate screen came through, the screen was entered and left.
    if let Some(entered) = last_at(&pty.seen, term::ALTERNATE, b'h') {
        assert!(last_at(&pty.seen, term::ALTERNATE, b'l') > Some(entered));
    }
    // Bracketed paste was switched on, so that a paste comes as a text and not as keys, and off at
    // the end. The pseudo-terminal of an older Windows keeps the mode to itself.
    let pasted = last_at(&pty.seen, term::PASTE, b'h');
    assert!(
        pasted.is_some() || cfg!(windows),
        "bracketed paste is switched on"
    );
    assert!(last_at(&pty.seen, term::PASTE, b'l') >= pasted);
}

/// The command of the helper `name` of this test binary, which runs where `variable` is set.
fn helper(name: &str, variable: &str) -> CommandBuilder {
    let mut helper = CommandBuilder::new(std::env::current_exe().expect("the test binary"));
    helper.args([name, "--exact", "--nocapture", "--test-threads=1"]);
    helper.env(variable, "1");
    helper.env("TERM", "xterm-256color");
    helper.cwd(std::env::temp_dir());
    helper
}

#[test]
fn a_cockpit_that_panics_leaves_the_terminal_as_found() {
    let helper = helper("pty::a_helper_that_panics_inside_the_guard", HELPER);
    let mut pty = Pty::start(helper, 120, 40);

    pty.until(0, &["inside the guard", PANIC], START_WAIT);
    let status = pty.finish(WAIT);

    assert!(!status.success(), "the helper fails: {status:?}");
    assert!(
        term::restored(&pty.seen),
        "the terminal is left as the helper found it; the text:\n{}",
        plain(&pty.seen)
    );
    // The message of the panic stands after the restoring, on the terminal as it was found.
    let message = pty
        .seen
        .windows(PANIC.len())
        .rposition(|window| window == PANIC.as_bytes())
        .expect("the message of the panic");
    if let Some(left) = last_at(&pty.seen, term::ALTERNATE, b'l') {
        assert!(
            left < message,
            "the terminal is restored before the message of the panic prints"
        );
    }
}

#[test]
fn a_panic_of_another_thread_ends_the_cockpit_and_nothing_draws_after_its_message() {
    let helper = helper("pty::a_helper_whose_other_thread_panics", THREAD_HELPER);
    let mut pty = Pty::start(helper, 120, 40);

    let ready = pty.until(0, &["inside the guard"], START_WAIT);
    // A key: the drawing draws it, and the thread beside it panics.
    pty.send(b"j");
    pty.until(ready, &[THREAD_PANIC], WAIT);
    // A key after the message: nothing reads it to draw.
    pty.try_send(b"k");
    let status = pty.finish(WAIT);

    assert_eq!(
        status.exit_code(),
        u32::try_from(term::PANICKED).expect("a code"),
        "the panic of a thread ends the process with the code of a failure: {status:?}"
    );
    assert!(
        term::restored(&pty.seen),
        "the terminal is left as the helper found it; the text:\n{}",
        plain(&pty.seen)
    );
    let message = pty
        .seen
        .windows(THREAD_PANIC.len())
        .rposition(|window| window == THREAD_PANIC.as_bytes())
        .expect("the message of the panic");
    let after = plain(&pty.seen[message..]);
    assert!(
        !after.contains(DRAWN),
        "nothing draws after the message of the panic; the text after it:\n{after}"
    );
    if let Some(left) = last_at(&pty.seen, term::ALTERNATE, b'l') {
        assert!(
            left < message,
            "the terminal is restored before the message of the panic prints"
        );
    }
}

#[test]
fn ctrl_c_ends_the_cockpit_while_its_first_load_waits() {
    use hive::daemon::home::write_api_file;
    use hive_api::contract::door::{ApiFile, Token};
    use hive_api::contract::proof::ProofKey;

    let home = hive_testkit::runner::home::Home::new("tui-pty-hung").expect("a home");
    // A server that takes every connection, holds it and answers none, and says when it took one.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("an address").port();
    let (took, taken) = mpsc::channel();
    thread::spawn(move || {
        let mut held = Vec::new();
        for connection in listener.incoming().flatten() {
            held.push(connection);
            if took.send(()).is_err() {
                break;
            }
        }
    });
    let file = ApiFile {
        api: 1,
        port,
        token: Token::from_bytes([7; 32]),
        proof: ProofKey::from_bytes([8; 32]),
    };
    write_api_file(home.folder(), &file).expect("api.json is written");
    let mut pty = Pty::start(cockpit(home.folder()), 120, 40);

    // The first load asks, and waits: the output is read meanwhile, as ConPTY asks for the place
    // of the cursor as it starts.
    let mut looks = 0;
    while taken.recv_timeout(Duration::from_millis(50)).is_err() {
        let _ = pty.take(Duration::from_millis(50));
        looks += 1;
        assert!(
            !pty.closed && looks < 1_800,
            "the cockpit did not ask the server; the text:\n{}",
            plain(&pty.seen)
        );
    }
    pty.send(b"\x03");
    let status = pty.finish(WAIT);

    let text = plain(&pty.seen);
    assert!(
        !text.contains("hive tui:"),
        "Ctrl+C ends the cockpit, and no load waits out its wait first: {status:?}; the text:\n{text}"
    );
    assert!(!status.success(), "Ctrl+C ends the command: {status:?}");
    assert!(term::restored(&pty.seen), "the terminal is as found");
}

/// A failure in a terminal that the cockpit did not open ends at once and asks for no key: the
/// sentence stays there after the program, and the shell goes on.
#[test]
fn a_failure_in_the_terminal_of_a_shell_waits_for_no_key() {
    let home = Home::new("tui-no-daemon").expect("a home of the test");
    let mut pty = Pty::start(cockpit(home.folder()), 120, 40);
    // Words without a space, which ConPTY may draw as a move of the cursor.
    pty.until(0, &["daemon"], START_WAIT);
    let status = pty.finish(WAIT);
    let text = plain(&pty.seen);
    assert_eq!(status.exit_code(), 1, "{status:?}; the text:\n{text}");
    assert!(!text.contains("Enter"), "{text}");
}

#[test]
fn a_terminal_of_79_columns_is_asked_for_80() {
    let server = served();
    let mut pty = Pty::start(cockpit(server.home()), 79, 40);

    pty.until(0, &["needs 80 columns"], START_WAIT);
    pty.send(b"q");
    let status = pty.finish(WAIT);

    assert!(status.success(), "q ends the cockpit with 0: {status:?}");
    assert!(term::restored(&pty.seen));
}

#[test]
fn a_cockpit_whose_output_is_no_terminal_ends_with_2() {
    let server = served();
    // Standard output is a pipe: the cockpit takes no terminal, and says so.
    let ended = std::process::Command::new(env!("CARGO_BIN_EXE_hive"))
        .arg("tui")
        .env("HIVE_HOME", server.home())
        .current_dir(server.home())
        .stdin(std::process::Stdio::null())
        .output()
        .expect("hive tui runs");
    assert_eq!(ended.status.code(), Some(2));
    assert!(ended.stdout.is_empty(), "it writes nothing on the pipe");
    let said = String::from_utf8_lossy(&ended.stderr);
    assert!(said.contains("no terminal"), "{said}");
}

/// Not a test of its own: the helper of [`a_cockpit_that_panics_leaves_the_terminal_as_found`],
/// which runs it in a pseudo-terminal with [`HELPER`] set. It takes the terminal as the cockpit
/// does and panics inside the guard. Without the variable it does nothing.
#[test]
fn a_helper_that_panics_inside_the_guard() {
    if std::env::var_os(HELPER).is_none() {
        return;
    }
    term::hook();
    let _guard = term::Guard::enter().expect("the helper takes the terminal");
    let mut out = std::io::stdout();
    write!(out, "inside the guard\r\n").expect("the helper writes");
    out.flush().expect("the helper writes");
    panic!("{PANIC}");
}

/// Not a test of its own: the helper of
/// [`a_panic_of_another_thread_ends_the_cockpit_and_nothing_draws_after_its_message`], which runs it
/// in a pseudo-terminal with [`THREAD_HELPER`] set. It takes the terminal as the cockpit does, and
/// draws a line for each key that it reads, as the cockpit draws a frame, while a thread beside it,
/// as the stream and the loader are, panics at the first key. Without the variable it does nothing.
#[test]
fn a_helper_whose_other_thread_panics() {
    if std::env::var_os(THREAD_HELPER).is_none() {
        return;
    }
    term::hook();
    let _guard = term::Guard::enter().expect("the helper takes the terminal");
    let (pressed, keys) = mpsc::channel::<()>();
    thread::spawn(move || {
        if keys.recv().is_ok() {
            panic!("{THREAD_PANIC}");
        }
    });
    let mut out = std::io::stdout();
    write!(out, "inside the guard\r\n").expect("the helper writes");
    out.flush().expect("the helper writes");
    // The helper asks nothing of the time, so its keys are read by a clock that stands.
    let clock = hive_core::clock::SimulatedClock::new(hive_core::time::Timestamp::MIN);
    while let Ok(came) = term::read(&clock) {
        if let Some(hive_tui::cockpit::Input::Key(key, _)) = came {
            write!(out, "{DRAWN} {key:?}\r\n").expect("the helper writes");
            out.flush().expect("the helper writes");
            let _ = pressed.send(());
        }
    }
}

/// Not a test of its own: on Windows, the measuring helper of [`Pty::start`], which runs in the
/// pseudo-terminal with [`MEASURE`] set to the words of the program under test. It writes the mode
/// of the console's input, runs the program in the same console and waits for its end, writes the
/// mode again, and ends with the program's code. Without the variable it does nothing.
#[cfg(windows)]
#[test]
fn a_helper_that_measures_the_console() {
    let Some(words) = std::env::var_os(MEASURE) else {
        return;
    };
    let words = words.into_string().expect("the words are text");
    let mut words = words.split(WORDS);
    let program = words.next().expect("a program");
    // Ctrl+C reaches every program of the console: the helper outlives it, to write the mode after
    // the program that it ends.
    console::outlive_ctrl_c();
    let mut out = std::io::stdout();
    write!(out, "{MODE_BEFORE}{:x}\r\n", console::input_mode()).expect("the helper writes");
    out.flush().expect("the helper writes");
    let ended = std::process::Command::new(program)
        .args(words)
        .env_remove(MEASURE)
        .status()
        .expect("the program runs");
    write!(out, "{MODE_AFTER}{:x}\r\n", console::input_mode()).expect("the helper writes");
    out.flush().expect("the helper writes");
    std::process::exit(ended.code().unwrap_or(1));
}

/// The mode of the console's input, and Ctrl+C, on Windows.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that read the mode of the console's input and take Ctrl+C, which the standard library does not give"
)]
mod console {
    use windows_sys::Win32::System::Console::{
        CONSOLE_MODE, GetConsoleMode, GetStdHandle, STD_INPUT_HANDLE, SetConsoleCtrlHandler,
    };
    use windows_sys::core::BOOL;

    /// Takes Ctrl+C and the like as handled, so that this process outlives them, and has the
    /// program that the helper runs end at Ctrl+C as it would in a console of its own. A process
    /// that ignores Ctrl+C hands that on to the processes that it starts, as a runner of the tests
    /// may: the helper takes it back, which its child inherits. A child does not inherit a handler.
    pub(super) fn outlive_ctrl_c() {
        /// Handles every event of the console by doing nothing.
        unsafe extern "system" fn handled(_event: u32) -> BOOL {
            1
        }
        // SAFETY: no handler is named: the call sets whether this process, and the processes that
        // it starts, ignore Ctrl+C.
        let normal = unsafe { SetConsoleCtrlHandler(None, 0) };
        assert_ne!(normal, 0, "Ctrl+C is taken as a console takes it");
        // SAFETY: the handler is a function of the program, which lives as long as the process.
        let set = unsafe { SetConsoleCtrlHandler(Some(handled), 1) };
        assert_ne!(set, 0, "the handler of Ctrl+C is set");
    }

    /// The mode of the console's input of this process, which its children share.
    pub(super) fn input_mode() -> CONSOLE_MODE {
        let mut mode: CONSOLE_MODE = 0;
        // SAFETY: the handle is the process's own standard input, which the call only reads, and
        // `mode` outlives the call that writes it.
        let read = unsafe { GetConsoleMode(GetStdHandle(STD_INPUT_HANDLE), &raw mut mode) };
        assert_ne!(read, 0, "the mode of the console's input reads");
        mode
    }
}
