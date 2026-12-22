//! The program `hive-pty` on the system that runs the test: what it passes each way, and how its
//! end ends the program and every process that the program started (`hive_testkit::pty`).
//!
//! The program in the terminal is this test executable, run with the test `stands_for_a_program`
//! alone, in a role that its environment names. The program reports to the test over a connection
//! of the loopback with the size of its terminal, starts a child, which starts a grandchild, and
//! reads a line of the terminal.
//! Each of the three holds its connection until it ends, so the test knows the end of each by the
//! end of its connection, which the system closes as the process ends, within the timeout of a
//! socket. The child is started with nothing of the terminal, and on a system with signals it
//! ignores the hang-up of the terminal, so that only the end of its tree by `hive-pty`, or by the
//! guard of the group on such a system, ends it. A role that still holds its connection when a
//! test ends, as where the test failed, is ended by the id of its process that it reported.
//!
//! A panic of `hive-pty` is held with the same executable in the place of `hive-pty`: the stand-in
//! of `hive-pty` runs it through `hive_testkit::pty::binary`, as the program `hive-pty` does, with
//! a seam that panics on a word of the test once the roles have reported and names the program
//! `hive-pty` itself as the guard of the group on a system with signals. The program `hive-pty` itself has no way to panic on purpose.
//!
//! The environment of the program is held with a stand-in of its own,
//! `stands_for_a_program_that_says_its_environment`, which reports each of its variables. A failure
//! names a variable and never says its value, since the variables are those of the machine that
//! runs the test.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use hive_testkit::pty::{ENDED, NOT_STARTED, NOT_TAKEN, PANICKED};
use hive_testkit::runner::process::Deadline;

/// The program under test.
const PTY: &str = env!("CARGO_BIN_EXE_hive-pty");

/// The variable that names the role of the stand-in.
const ROLE: &str = "HIVE_PTY_TEST_ROLE";

/// The variable that names the address of the test, which the stand-in reports to.
const TO: &str = "HIVE_PTY_TEST_TO";

/// The name of the stand-in among the tests of this executable.
const STAND_IN: &str = "stands_for_a_program";

/// The name of the stand-in of `hive-pty` that panics.
const PANICKING: &str = "stands_for_a_hive_pty_that_panics";

/// The variable that gives the stand-in of `hive-pty` its arguments, one on each line.
const PTY_ARGS: &str = "HIVE_PTY_TEST_ARGS";

/// The variable that names the address where the stand-in of `hive-pty` awaits the word to panic.
const PANIC_AT: &str = "HIVE_PTY_TEST_PANIC_AT";

/// The variable that has the program start the child in a process group of its own, with the
/// terminal as its output, so that the end of the group of the program leaves it and the screen.
const APART: &str = "HIVE_PTY_TEST_APART";

/// The name of the stand-in that says its environment.
const SAYS_ITS_ENVIRONMENT: &str = "stands_for_a_program_that_says_its_environment";

/// The variable that names the address where the stand-in says its environment.
const ENVIRONMENT_TO: &str = "HIVE_PTY_TEST_ENVIRONMENT_TO";

/// A variable that a test gives to the process of `hive-pty`.
const GIVEN: &str = "HIVE_PTY_TEST_GIVEN";

/// The bound of every wait of a test.
const WAIT: Duration = Duration::from_secs(60);

/// The roles of the stand-in, each started by the one before.
const ROLES: [&str; 3] = ["program", "child", "grandchild"];

/// The stand-in: in the role that [`ROLE`] names, it reports its role, its id and its folder to
/// the address that [`TO`] names, the program the size of its terminal too, and starts the next
/// role, the program its child apart from its group where [`APART`] is set. The program then reads one line of
/// its terminal, reports it and shows it as `heard-<line>`, and ends with the code of a line
/// `end <code>`. Every role then holds its connection until it is ended. It does nothing where no
/// role is named, as in a run of every test.
#[test]
#[ignore = "the program that the tests of hive-pty run in its terminal; alone it does nothing"]
fn stands_for_a_program() {
    let (Ok(role), Ok(to)) = (std::env::var(ROLE), std::env::var(TO)) else {
        return;
    };
    let mut report = TcpStream::connect(&to).expect("the stand-in reaches the test");
    let folder = std::env::current_dir().expect("the stand-in knows its folder");
    writeln!(report, "{role} {} {}", std::process::id(), folder.display())
        .expect("the stand-in reports");
    if role == ROLES[0] {
        let (columns, rows) = terminal_size();
        writeln!(report, "size {columns} {rows}").expect("the program reports its size");
    }
    let leaves = role == ROLES[0] && std::env::var_os(APART).is_some();
    let next = ROLES
        .iter()
        .position(|one| *one == role)
        .and_then(|at| ROLES.get(at + 1));
    let _next = next.map(|next| {
        let program = std::env::current_exe().expect("the stand-in knows its program");
        let mut command = if cfg!(unix) && !leaves {
            let mut command = Command::new("nohup");
            command.arg(program);
            command
        } else {
            Command::new(program)
        };
        command
            .args([STAND_IN, "--exact", "--ignored"])
            .env(ROLE, next)
            .env(TO, &to)
            .stdin(Stdio::null())
            .stdout(if leaves {
                Stdio::inherit()
            } else {
                Stdio::null()
            })
            .stderr(Stdio::null());
        if leaves {
            own_group(&mut command);
        } else {
            apart(&mut command);
        }
        command.spawn().expect("the stand-in starts the next role")
    });
    if role == ROLES[0] {
        let mut line = String::new();
        std::io::stdin()
            .read_line(&mut line)
            .expect("the program reads a line of its terminal");
        let line = line.trim();
        writeln!(report, "heard {line}").expect("the program reports what it heard");
        // Written to the standard output itself: the harness of the tests keeps what a test
        // prints with println! for its own report.
        let mut out = std::io::stdout().lock();
        out.write_all(format!("heard-{line}\n").as_bytes())
            .and_then(|()| out.flush())
            .expect("the program shows what it heard");
        drop(out);
        if let Some(code) = line.strip_prefix("end ") {
            std::process::exit(code.parse().expect("a code after end"));
        }
    }
    loop {
        thread::park();
    }
}

/// The stand-in of `hive-pty`: it runs `hive-pty` with the arguments that [`PTY_ARGS`] gives
/// through `hive_testkit::pty::binary`, as the program `hive-pty` does, with `hive-pty` itself
/// as the guard of the group, and panics on the thread that drives the program once it reads a
/// byte from the address that [`PANIC_AT`] names. It does nothing where they are not named.
#[test]
#[ignore = "hive-pty with a panic after the start of its program, for the test of its panic; alone it does nothing"]
fn stands_for_a_hive_pty_that_panics() {
    let (Ok(args), Ok(at)) = (std::env::var(PTY_ARGS), std::env::var(PANIC_AT)) else {
        return;
    };
    let seam = hive_testkit::pty::Seam {
        guard: Path::new(PTY),
        after_start: Box::new(move || {
            let mut word =
                TcpStream::connect(&at).expect("the stand-in of hive-pty reaches the test");
            let mut byte = [0_u8; 1];
            let _ = word.read(&mut byte);
            panic!("the stand-in of hive-pty panics, as the test asks");
        }),
    };
    let code = hive_testkit::pty::binary(args.lines().map(OsString::from), Some(seam));
    std::process::exit(code);
}

/// The stand-in that says its environment: it writes the name and the value of each of its
/// variables to the address that [`ENVIRONMENT_TO`] names, each with a zero byte after it, which
/// neither holds, and ends. It does nothing where no address is named.
#[test]
#[ignore = "the program that says its environment, for the tests of hive-pty; alone it does nothing"]
fn stands_for_a_program_that_says_its_environment() {
    let Ok(to) = std::env::var(ENVIRONMENT_TO) else {
        return;
    };
    let mut said = Vec::new();
    for (name, value) in std::env::vars_os() {
        for part in [name, value] {
            said.extend_from_slice(part.as_encoded_bytes());
            said.push(0);
        }
    }
    TcpStream::connect(&to)
        .and_then(|mut report| report.write_all(&said))
        .expect("the stand-in says its environment to the test");
}

/// The size of the terminal of the stand-in, in columns and rows: `stty` reads it from the
/// terminal.
#[cfg(unix)]
fn terminal_size() -> (u16, u16) {
    let output = Command::new("stty")
        .arg("size")
        .stdin(Stdio::inherit())
        .stderr(Stdio::null())
        .output()
        .expect("stty runs");
    let said = String::from_utf8_lossy(&output.stdout);
    let counts: Vec<u16> = said
        .split_whitespace()
        .map(|count| count.parse().expect("stty gives counts"))
        .collect();
    let [rows, columns] = counts[..] else {
        panic!("stty gives the rows and the columns: {said:?}");
    };
    (columns, rows)
}

/// The size of the terminal of the stand-in, in columns and rows: the window of its console.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the call of Windows that reads the size of a console, which the standard library does not give"
)]
fn terminal_size() -> (u16, u16) {
    use windows_sys::Win32::System::Console::{
        CONSOLE_SCREEN_BUFFER_INFO, GetConsoleScreenBufferInfo, GetStdHandle, STD_OUTPUT_HANDLE,
    };
    let mut info = CONSOLE_SCREEN_BUFFER_INFO::default();
    // SAFETY: the handle is the output of this process, which the call does not close, and the
    // information lives through the call.
    let read =
        unsafe { GetConsoleScreenBufferInfo(GetStdHandle(STD_OUTPUT_HANDLE), &raw mut info) };
    assert_ne!(
        read,
        0,
        "the console says its size: {}",
        std::io::Error::last_os_error()
    );
    let window = info.srWindow;
    let count = |low: i16, high: i16| u16::try_from(high - low + 1).expect("a size of a window");
    (
        count(window.Left, window.Right),
        count(window.Top, window.Bottom),
    )
}

/// Starts a role with nothing of the console of its parent on Windows, so that the close of the
/// terminal does not end it: the job of `hive-pty` alone does.
#[cfg(windows)]
fn apart(command: &mut Command) {
    use std::os::windows::process::CommandExt as _;
    /// `DETACHED_PROCESS`: the process has no console.
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    command.creation_flags(DETACHED_PROCESS);
}

/// Nothing on a system with signals: `nohup` keeps the hang-up of the terminal from the role.
#[cfg(unix)]
fn apart(_: &mut Command) {}

/// Starts `hive-pty` as the leader of a process group of its own on a system with signals, so
/// that a test can kill that group, as a runner that ends a tree by its group does; and a child
/// apart from the group of the program.
#[cfg(unix)]
fn own_group(command: &mut Command) {
    use std::os::unix::process::CommandExt as _;
    command.process_group(0);
}

/// Nothing on Windows, where a test ends `hive-pty` alone.
#[cfg(windows)]
fn own_group(_: &mut Command) {}

/// A folder of a test's own under the folder of temporary files, gone at its end.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("hive-pty-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("a scratch folder is made");
        Self(folder)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A role of the stand-in that reported: its name, the id of its process, its folder, and the
/// connection that it holds until it ends.
struct Role {
    name: String,
    id: u32,
    folder: PathBuf,
    report: BufReader<TcpStream>,
}

impl Role {
    /// Whether the role still holds its connection: it neither closed it nor was reset.
    fn holds_on(&mut self) -> bool {
        let stream = self.report.get_mut();
        if stream.set_nonblocking(true).is_err() {
            return false;
        }
        let mut byte = [0_u8; 1];
        let open = match stream.peek(&mut byte) {
            Ok(count) => count > 0,
            Err(error) => error.kind() == ErrorKind::WouldBlock,
        };
        let _ = stream.set_nonblocking(false);
        open
    }
}

/// The roles that reported. A test that fails leaves none of them running: each role that still
/// holds its connection as the test ends is ended by the id of its process, so that a role that
/// has ended, whose id the system may give to another process, is never named.
struct Roles(Vec<Role>);

impl Drop for Roles {
    fn drop(&mut self) {
        for role in &mut self.0 {
            if role.holds_on() {
                let mut end = if cfg!(windows) {
                    let mut end = Command::new("taskkill");
                    end.args(["/F", "/PID"]);
                    end
                } else {
                    let mut end = Command::new("kill");
                    end.args(["-s", "KILL"]);
                    end
                };
                let _ = end
                    .arg(role.id.to_string())
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        }
    }
}

/// `hive-pty` as the test started it, ended where the test ends before it.
struct Pty(Child);

impl Drop for Pty {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

/// How a test starts `hive-pty`.
#[derive(Default)]
struct How {
    /// The size of the terminal that `hive-pty` is given, in columns and rows, or none for its
    /// own.
    size: Option<(u16, u16)>,
    /// The address where the stand-in of `hive-pty` that panics awaits the word to panic: it then
    /// runs in the place of `hive-pty`.
    panics_at: Option<SocketAddr>,
    /// Whether the program starts its child apart from its group ([`APART`]).
    apart: bool,
}

/// One run of `hive-pty` with the stand-in in its terminal, the three roles that reported, and
/// the size of its terminal that the program reported.
struct Run {
    pty: Pty,
    keys: Option<ChildStdin>,
    screen: Receiver<Vec<u8>>,
    shown: Vec<u8>,
    roles: Roles,
    size: (u16, u16),
}

impl Run {
    /// Starts `hive-pty` with the stand-in in the folder `cwd`, as `how` says, and takes the
    /// reports of the three roles.
    fn start(cwd: &Path, how: &How) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("the test binds a port");
        let to = listener.local_addr().expect("the port has an address");
        let test = std::env::current_exe().expect("the test knows its program");
        let mut args: Vec<OsString> = Vec::new();
        if let Some((columns, rows)) = how.size {
            args.extend(
                [
                    "--columns",
                    &columns.to_string(),
                    "--rows",
                    &rows.to_string(),
                ]
                .map(OsString::from),
            );
        }
        args.extend([
            OsString::from("--cwd"),
            cwd.as_os_str().to_owned(),
            OsString::from("--"),
            test.clone().into_os_string(),
        ]);
        args.extend([STAND_IN, "--exact", "--ignored"].map(OsString::from));
        let mut command = match how.panics_at {
            None => {
                let mut command = Command::new(PTY);
                command.args(&args);
                command
            }
            Some(at) => {
                let lines: Vec<&str> = args
                    .iter()
                    .map(|arg| arg.to_str().expect("an argument of the test is text"))
                    .collect();
                let mut command = Command::new(&test);
                command
                    .args([PANICKING, "--exact", "--ignored"])
                    .env(PTY_ARGS, lines.join("\n"))
                    .env(PANIC_AT, at.to_string());
                command
            }
        };
        if how.apart {
            command.env(APART, "1");
        }
        command
            .env(ROLE, ROLES[0])
            .env(TO, to.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        own_group(&mut command);
        let mut pty = Pty(command.spawn().expect("hive-pty starts"));
        let keys = pty.0.stdin.take();
        let mut out = pty.0.stdout.take().expect("the screen of hive-pty");
        let (show, screen) = mpsc::channel();
        thread::spawn(move || {
            let mut bytes = [0_u8; 4096];
            while let Ok(count @ 1..) = out.read(&mut bytes) {
                if show.send(bytes[..count].to_vec()).is_err() {
                    return;
                }
            }
        });
        let (came, reports) = mpsc::channel();
        thread::spawn(move || {
            for stream in listener.incoming().take(ROLES.len()) {
                if came.send(stream).is_err() {
                    return;
                }
            }
        });
        let mut roles = Roles(Vec::new());
        let mut size = None;
        for _ in ROLES {
            let stream = reports
                .recv_timeout(WAIT)
                .unwrap_or_else(|_| {
                    panic!(
                        "only {roles:?} reported within {WAIT:?}",
                        roles = roles.0.iter().map(|role| &role.name).collect::<Vec<_>>()
                    )
                })
                .expect("a role connects");
            stream
                .set_read_timeout(Some(WAIT))
                .expect("a connection takes a timeout");
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            reader.read_line(&mut line).expect("a role reports");
            let mut words = line.trim_end().splitn(3, ' ');
            let (Some(name), Some(id), Some(folder)) = (words.next(), words.next(), words.next())
            else {
                panic!("a role reports its name, its id and its folder: {line:?}");
            };
            if name == ROLES[0] {
                let mut line = String::new();
                reader
                    .read_line(&mut line)
                    .expect("the program reports its size");
                let counts: Vec<u16> = line
                    .trim_end()
                    .strip_prefix("size ")
                    .unwrap_or_else(|| panic!("the program reports its size: {line:?}"))
                    .split(' ')
                    .map(|count| count.parse().expect("a count of cells"))
                    .collect();
                let [columns, rows] = counts[..] else {
                    panic!("the size is its columns and its rows: {line:?}");
                };
                size = Some((columns, rows));
            }
            roles.0.push(Role {
                name: name.to_owned(),
                id: id.parse().expect("the id of a process"),
                folder: PathBuf::from(folder),
                report: reader,
            });
        }
        roles
            .0
            .sort_by_key(|role| ROLES.iter().position(|one| *one == role.name));
        assert_eq!(
            roles
                .0
                .iter()
                .map(|role| role.name.as_str())
                .collect::<Vec<_>>(),
            ROLES,
            "each role reports once"
        );
        Self {
            pty,
            keys,
            screen,
            shown: Vec::new(),
            roles,
            size: size.expect("the program reported its size"),
        }
    }

    /// Types a line into the terminal, and waits for the program to report it and for the screen
    /// to show it.
    fn type_line(&mut self, line: &str) {
        let keys = self.keys.as_mut().expect("the input of hive-pty is open");
        keys.write_all(format!("{line}\r").as_bytes())
            .and_then(|()| keys.flush())
            .expect("hive-pty takes keys");
        let mut heard = String::new();
        self.roles.0[0]
            .report
            .read_line(&mut heard)
            .expect("the program reports what it heard");
        assert_eq!(
            heard.trim_end(),
            format!("heard {line}"),
            "the program heard the line typed"
        );
        let shown = format!("heard-{line}");
        let by = Deadline::after(WAIT);
        while !String::from_utf8_lossy(&self.shown).contains(&shown) {
            match self.screen.recv_timeout(by.left()) {
                Ok(bytes) => self.shown.extend(bytes),
                Err(_) => panic!(
                    "the screen did not show {shown:?} within {WAIT:?}: {:?}",
                    String::from_utf8_lossy(&self.shown)
                ),
            }
        }
    }

    /// Ends `hive-pty` itself, with no word to it: on Windows its process, elsewhere the process
    /// group that it leads, with `SIGKILL`.
    fn end_hive_pty(&mut self) {
        if cfg!(windows) {
            self.pty.0.kill().expect("hive-pty is ended");
        } else {
            let status = Command::new("kill")
                .args(["-s", "KILL", "--"])
                .arg(format!("-{}", self.pty.0.id()))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .expect("the program kill runs");
            assert!(status.success(), "the group of hive-pty is killed");
        }
    }

    /// The end of `hive-pty`, within the bound.
    fn ended(&mut self) -> ExitStatus {
        let by = Deadline::after(WAIT);
        loop {
            if let Some(status) = self
                .pty
                .0
                .try_wait()
                .expect("the system says whether hive-pty runs")
            {
                return status;
            }
            // A hive-pty that does not end is ended as the test ends (Pty).
            assert!(!by.passed(), "hive-pty did not end within {WAIT:?}");
            // The screen is read on, so that hive-pty never waits for its reader.
            if let Ok(bytes) = self.screen.recv_timeout(Duration::from_millis(50)) {
                self.shown.extend(bytes);
            }
        }
    }

    /// Holds that each role has ended: its connection reaches its end within the bound.
    fn every_role_ended(&mut self) {
        for role in &mut self.roles.0 {
            let mut rest = Vec::new();
            match role.report.read_to_end(&mut rest) {
                Ok(_) => {}
                Err(error)
                    if matches!(
                        error.kind(),
                        ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted
                    ) => {}
                Err(error) => {
                    panic!(
                        "the {} still runs {WAIT:?} after the end of hive-pty: {error}",
                        role.name
                    )
                }
            }
        }
    }
}

#[test]
fn the_end_of_its_input_ends_the_program_and_every_process_it_started() {
    let scratch = Scratch::new("input");
    let mut run = Run::start(
        &scratch.0,
        &How {
            size: Some((100, 30)),
            ..How::default()
        },
    );
    assert_eq!(run.size, (100, 30), "the terminal has the size given");
    let folder = std::fs::canonicalize(&scratch.0).expect("the folder of the test");
    assert_eq!(
        std::fs::canonicalize(&run.roles.0[0].folder).ok(),
        Some(folder),
        "the program starts in the folder of --cwd"
    );
    run.type_line("hello");
    drop(run.keys.take());
    let ended = run.ended();
    assert_eq!(
        ended.code(),
        Some(ENDED),
        "hive-pty ends with 1 where it ended the program"
    );
    run.every_role_ended();
}

#[test]
fn a_program_that_ends_by_itself_leaves_nothing_and_gives_its_code() {
    let scratch = Scratch::new("itself");
    let mut run = Run::start(&scratch.0, &How::default());
    assert_eq!(
        run.size,
        (80, 24),
        "a terminal of no size given has 80 by 24 cells"
    );
    run.type_line("end 7");
    let ended = run.ended();
    assert_eq!(
        ended.code(),
        Some(7),
        "hive-pty ends with the code of the program"
    );
    run.every_role_ended();
}

#[test]
fn the_end_of_hive_pty_itself_ends_the_program_and_every_process_it_started() {
    let scratch = Scratch::new("ended");
    let mut run = Run::start(
        &scratch.0,
        &How {
            size: Some((120, 40)),
            ..How::default()
        },
    );
    assert_eq!(run.size, (120, 40), "the terminal has the size given");
    run.type_line("hello");
    run.end_hive_pty();
    let ended = run.ended();
    assert!(!ended.success(), "hive-pty was ended: {ended:?}");
    run.every_role_ended();
}

#[test]
fn a_panic_of_hive_pty_ends_it_with_101_and_every_process_that_the_program_started() {
    let scratch = Scratch::new("panic");
    let word = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("the test binds a port");
    let at = word.local_addr().expect("the port has an address");
    let (came, waiting) = mpsc::channel();
    thread::spawn(move || {
        let _ = came.send(word.accept());
    });
    let mut run = Run::start(
        &scratch.0,
        &How {
            panics_at: Some(at),
            ..How::default()
        },
    );
    run.type_line("hello");
    let (mut asked, _) = waiting
        .recv_timeout(WAIT)
        .expect("the stand-in of hive-pty awaits the word")
        .expect("the stand-in of hive-pty connects");
    asked.write_all(b"!").expect("the word is sent");
    let ended = run.ended();
    assert_eq!(
        ended.code(),
        Some(PANICKED),
        "hive-pty that panics ends with 101, and not with the code that the close of its job gives"
    );
    run.every_role_ended();
}

/// Holds what the end of the program does where its child leaves its group and holds the
/// terminal, which differs between the two systems with signals. That no process of the group of
/// the program is left is held by the tests of the end above, on every system.
///
/// On Linux the terminal stays open while the child holds it, so `hive-pty` waits for the screen
/// to the end of its bound and ends with 3, as the module doc says of such a process. The guard
/// of the group, a child of `hive-pty`, is gone before `hive-pty` ends: it lets go of the group
/// as soon as the end of `hive-pty` has ended it, and not at the end of `hive-pty`.
///
/// macOS takes the terminal back from every process that holds it as the leader of its session
/// ends, and the leader is the program. There the screen ends with the program, `hive-pty` waits
/// for nothing and ends at once with the code of the program, and no screen is awaited while the
/// guard could hold a group.
#[cfg(unix)]
#[test]
fn the_guard_lets_go_of_the_group_once_the_end_of_hive_pty_has_ended_it() {
    let scratch = Scratch::new("forget");
    let mut run = Run::start(
        &scratch.0,
        &How {
            apart: true,
            ..How::default()
        },
    );
    run.type_line("end 7");
    if cfg!(target_os = "macos") {
        let by = Deadline::after(hive_testkit::pty::END_WAIT);
        let ended = run.ended();
        assert!(
            !by.passed(),
            "hive-pty ends at once as the program ends, on macOS"
        );
        assert_eq!(
            ended.code(),
            Some(7),
            "on macOS the screen ends with the program, so hive-pty ends with its code"
        );
    } else {
        guard_gone_before_the_end(&mut run);
        let ended = run.ended();
        assert_eq!(
            ended.code(),
            Some(hive_testkit::pty::LATE),
            "a process outside the group that holds the terminal makes hive-pty end with 3"
        );
    }
}

/// Waits until `hive-pty` has no child, and holds that this comes within half the bound of its
/// end after the program has ended, while `hive-pty` runs on and waits for the screen: the guard,
/// its child, has let go of the group as soon as the group ended, and not at the end of
/// `hive-pty`, which comes at the bound.
#[cfg(unix)]
fn guard_gone_before_the_end(run: &mut Run) {
    let pty = run.pty.0.id();
    let by = Deadline::after(hive_testkit::pty::END_WAIT / 2);
    loop {
        let ended = run
            .pty
            .0
            .try_wait()
            .expect("the system says whether hive-pty runs");
        assert!(
            ended.is_none(),
            "the guard was a child of hive-pty until hive-pty ended with {ended:?}"
        );
        let listed = Command::new("ps")
            .args(["-A", "-o", "ppid="])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .expect("ps lists the processes");
        let children = String::from_utf8_lossy(&listed.stdout)
            .split_whitespace()
            .filter(|parent| parent.parse() == Ok(pty))
            .count();
        if children == 0 {
            break;
        }
        assert!(
            !by.passed(),
            "the guard of hive-pty is still there {:?} after the program ended",
            hive_testkit::pty::END_WAIT / 2
        );
        if let Ok(bytes) = run.screen.recv_timeout(Duration::from_millis(50)) {
            run.shown.extend(bytes);
        }
    }
}

/// An environment as a program said it: each value by its name, which on Windows is in small
/// letters, since a name there is one in any case.
type Said = BTreeMap<String, Vec<u8>>;

/// The name of a variable as [`Said`] holds it.
fn name_of(name: &OsStr) -> String {
    let name = name.to_string_lossy();
    if cfg!(windows) {
        name.to_lowercase()
    } else {
        name.into_owned()
    }
}

/// The environment that the stand-in says, started by `command`, whose own arguments stand before
/// those of the stand-in, with the variables that `change` gives it or takes from it.
fn said_by(mut command: Command, change: &dyn Fn(&mut Command)) -> Said {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("the test binds a port");
    let to = listener.local_addr().expect("the port has an address");
    change(&mut command);
    command
        .args([SAYS_ITS_ENVIRONMENT, "--exact", "--ignored"])
        .env(ENVIRONMENT_TO, to.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Its input stays open until the stand-in has said all, since its end ends the program.
    let _started = Pty(command.spawn().expect("the program starts"));
    let (came, report) = mpsc::channel();
    thread::spawn(move || {
        let _ = came.send(listener.accept());
    });
    let (mut stream, _) = report
        .recv_timeout(WAIT)
        .unwrap_or_else(|_| panic!("the program said no environment within {WAIT:?}"))
        .expect("the program connects");
    stream
        .set_read_timeout(Some(WAIT))
        .expect("a connection takes a timeout");
    let mut said = Vec::new();
    stream
        .read_to_end(&mut said)
        .expect("the program says its environment to its end");
    let mut parts: Vec<&[u8]> = said.split(|byte| *byte == 0).collect();
    assert!(
        parts.pop().is_some_and(<[u8]>::is_empty) && parts.len().is_multiple_of(2),
        "each variable is a name and a value"
    );
    let mut variables = Said::new();
    for [name, value] in parts.as_chunks::<2>().0 {
        let mut name = String::from_utf8_lossy(name).into_owned();
        if cfg!(windows) {
            name = name.to_lowercase();
        }
        // The address of the report is another in each run.
        if name != name_of(OsStr::new(ENVIRONMENT_TO)) {
            variables.insert(name, value.to_vec());
        }
    }
    variables
}

/// The environment of the stand-in in the terminal of `hive-pty`, whose own process `change` gives
/// its variables.
fn said_through_hive_pty(change: &dyn Fn(&mut Command)) -> Said {
    let mut command = Command::new(PTY);
    command
        .arg("--")
        .arg(std::env::current_exe().expect("the test knows its program"));
    said_by(command, change)
}

/// Holds the environment of the program to that of the same program with no `hive-pty` between it
/// and the test: the same variables with the same values, one given and one empty among them, and
/// one removed that is not there. `SHELL` is removed for both, and macOS and Linux alone give it
/// to the program again, as the module doc of `pty` says.
#[test]
fn the_program_has_the_environment_of_the_process_of_hive_pty_and_nothing_beside_it() {
    let removed = std::env::vars_os()
        .map(|(name, _)| name)
        .find(|name| name.to_str().is_some_and(|name| name.starts_with("CARGO_")))
        .expect("cargo and nextest give a test variables of cargo");
    let empty = "HIVE_PTY_TEST_EMPTY";
    let change = |command: &mut Command| {
        command
            .env(GIVEN, "a value = of; the \"test\" %PATH% $PATH")
            .env(empty, "")
            .env_remove(&removed)
            .env_remove("SHELL");
        if cfg!(windows) {
            // How Windows keeps the folder of a drive in an environment.
            command.env("=Q:", "Q:\\work");
        }
    };
    let direct = said_by(
        Command::new(std::env::current_exe().expect("the test knows its program")),
        &change,
    );
    let through = said_through_hive_pty(&change);
    let mut expected = vec![name_of(OsStr::new(GIVEN)), name_of(OsStr::new(empty))];
    if cfg!(windows) {
        expected.push("=q:".to_owned());
    }
    for name in &expected {
        assert!(direct.contains_key(name), "the test gives {name}");
        assert!(through.contains_key(name), "{name} reaches the program");
    }
    let removed = name_of(&removed);
    assert!(!direct.contains_key(&removed), "the test removes {removed}");
    assert!(
        !through.contains_key(&removed),
        "{removed}, which the process does not have, reaches the program"
    );
    let missing: Vec<_> = direct
        .keys()
        .filter(|name| !through.contains_key(*name))
        .collect();
    assert!(missing.is_empty(), "the program lacks {missing:?}");
    let other: Vec<_> = direct
        .iter()
        .filter(|(name, value)| through.get(*name) != Some(value))
        .map(|(name, _)| name)
        .collect();
    assert!(
        other.is_empty(),
        "the program has another value than the process for {other:?}"
    );
    let beside: Vec<_> = through
        .keys()
        .filter(|name| !direct.contains_key(*name))
        .map(String::as_str)
        .collect();
    let shell: &[&str] = if cfg!(windows) { &[] } else { &["SHELL"] };
    assert_eq!(beside, shell, "the program has variables beside those");
}

/// The names of the variables that the registry of Windows keeps for the environment of a user
/// and of the machine. It reads no value, and opens each key for reading alone.
#[cfg(windows)]
mod registry {
    #![allow(
        unsafe_code,
        reason = "the calls of Windows that read the names of the values of a key of the registry, which the standard library does not give"
    )]

    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt as _;
    use std::ptr;

    use windows_sys::Win32::Foundation::{
        ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS,
    };
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegEnumValueW,
        RegOpenKeyExW,
    };

    /// The most characters of the name of a value of the registry, and the zero after it.
    const NAME: usize = 16_384;

    /// A key that is open, closed as it is dropped.
    struct Key(HKEY);

    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: the key was opened by `names` and is closed once.
            unsafe { RegCloseKey(self.0) };
        }
    }

    /// The names that the user keeps.
    pub fn of_the_user() -> Vec<OsString> {
        names(HKEY_CURRENT_USER, "Environment")
    }

    /// The names that the machine keeps.
    pub fn of_the_machine() -> Vec<OsString> {
        names(
            HKEY_LOCAL_MACHINE,
            r"System\CurrentControlSet\Control\Session Manager\Environment",
        )
    }

    /// The names of the values of a key, but the one with no name, or none where there is no key.
    fn names(root: HKEY, path: &str) -> Vec<OsString> {
        let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
        let mut key = ptr::null_mut();
        // SAFETY: the path ends with a zero, and both live through the call.
        let opened = unsafe { RegOpenKeyExW(root, path.as_ptr(), 0, KEY_READ, &raw mut key) };
        if opened == ERROR_FILE_NOT_FOUND {
            return Vec::new();
        }
        assert_eq!(opened, ERROR_SUCCESS, "the key of the environment opens");
        let key = Key(key);
        let mut names = Vec::new();
        let mut name = vec![0_u16; NAME];
        for at in 0.. {
            let mut length = u32::try_from(name.len()).expect("the length of a name");
            // SAFETY: the key is open, the name has the length given, and no value is asked for.
            let read = unsafe {
                RegEnumValueW(
                    key.0,
                    at,
                    name.as_mut_ptr(),
                    &raw mut length,
                    ptr::null(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            if read == ERROR_NO_MORE_ITEMS {
                break;
            }
            assert_eq!(read, ERROR_SUCCESS, "the name of a value reads");
            let length = usize::try_from(length).expect("the length of a name");
            if length > 0 {
                names.push(OsString::from_wide(&name[..length]));
            }
        }
        names
    }
}

/// Holds that no variable which the registry keeps for the user or for the machine reaches the
/// program by itself: each of them reaches it with the value that the process of `hive-pty` has,
/// and not at all where that process does not have it. Windows alone keeps an environment there.
/// The test reads the names alone, writes nothing there, and gives every variable a value of the
/// test's own, so that no value of the person's is in what it says. Where the registry keeps no
/// variable, it says so and holds nothing.
#[cfg(windows)]
#[test]
fn no_variable_of_the_registry_reaches_the_program_by_itself() {
    let (user, machine) = (registry::of_the_user(), registry::of_the_machine());
    for (whose, names) in [("user", &user), ("machine", &machine)] {
        if names.is_empty() {
            println!("the registry of the {whose} keeps no variable, so none is judged here");
        } else {
            println!("{} variables of the {whose} are judged", names.len());
        }
    }
    let kept: Vec<&OsString> = user.iter().chain(&machine).collect();
    if kept.is_empty() {
        return;
    }
    let value = "the value of the process";
    let given = said_through_hive_pty(&|command| {
        for name in &kept {
            command.env(name, value);
        }
    });
    let other: Vec<_> = kept
        .iter()
        .map(|name| name_of(name))
        .filter(|name| given.get(name).map(Vec::as_slice) != Some(value.as_bytes()))
        .collect();
    assert!(
        other.is_empty(),
        "the program has not the value of the process for {other:?}"
    );
    let removed = said_through_hive_pty(&|command| {
        for name in &kept {
            command.env_remove(name);
        }
    });
    let there: Vec<_> = kept
        .iter()
        .map(|name| name_of(name))
        .filter(|name| removed.contains_key(name))
        .collect();
    assert!(
        there.is_empty(),
        "the program has {there:?}, which the process does not have"
    );
}

#[test]
fn a_program_that_does_not_start_and_a_command_line_not_taken_are_said() {
    let scratch = Scratch::new("not");
    let ended = |args: &[&std::ffi::OsStr]| {
        let output = Command::new(PTY)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .expect("hive-pty starts");
        (
            output.status.code(),
            output.stdout,
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    let gone = scratch.0.join("no-such-program");
    let (code, shown, said) = ended(&["--".as_ref(), gone.as_os_str()]);
    assert_eq!(code, Some(NOT_STARTED), "{said}");
    assert!(
        said.contains("hive-pty: the program did not start"),
        "{said}"
    );
    assert!(shown.is_empty(), "nothing goes to the screen: {shown:?}");
    let (code, shown, said) =
        ended(&["--rows".as_ref(), "0".as_ref(), "--".as_ref(), "x".as_ref()]);
    assert_eq!(code, Some(NOT_TAKEN), "{said}");
    assert!(said.contains("usage: hive-pty"), "{said}");
    assert!(shown.is_empty(), "nothing goes to the screen: {shown:?}");
}
