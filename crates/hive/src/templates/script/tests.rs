//! Real programs on the system that runs the test. The program is this test binary, started again
//! for one test that plays the script that the variable [`PLAYS`] names, so that nothing depends on
//! what a machine has installed. Nothing waits for a time to pass: a script says over a connection
//! that it stands where the test wants it, and the end of a process is seen as the end of its
//! connection.

use std::collections::BTreeSet;
use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::time::Duration as Real;

use hive_core::clock::SimulatedClock;

use super::*;

/// The variable that says what the test binary plays.
const PLAYS: &str = "SCRIPT_TEST_PLAYS";
/// The variable that says where the test listens.
const TELLS: &str = "SCRIPT_TEST_TELLS";
/// The variable that names a group of processes.
#[cfg(unix)]
const GROUP: &str = "SCRIPT_TEST_GROUP";
/// How long the test waits for another process at the most.
const BOUND: Real = Real::from_secs(60);

/// What the test binary does when a test here starts it as a script. In a run of the tests by
/// themselves it plays nothing.
#[test]
fn plays_a_script() {
    let Ok(play) = std::env::var(PLAYS) else {
        return;
    };
    match play.as_str() {
        "passes" => {
            println!("out one");
            eprintln!("err one");
            println!("out two");
            std::process::exit(0);
        }
        "fails" => {
            println!("it does not hold");
            std::process::exit(3);
        }
        "prints much" => {
            let line = [b'x'; 1023];
            let mut out = std::io::stdout().lock();
            for _ in 0..8 * 1024 {
                let _ = out.write_all(&line);
                let _ = out.write_all(b"\n");
            }
            let _ = out.write_all(b"the last line\n");
            let _ = out.flush();
            std::process::exit(0);
        }
        "says its variables" => {
            for (name, value) in std::env::vars() {
                println!("{name}={value}");
            }
            println!(
                "folder={}",
                std::env::current_dir().expect("a folder").display()
            );
            let mut input = String::new();
            let _ = std::io::stdin().read_to_string(&mut input);
            println!("input={}", input.len());
            std::process::exit(0);
        }
        "hangs" => hang(),
        // Runs until the test lets go of it, wherever it stands.
        "waits for the test" => {
            let _ = tell().read(&mut [0]);
            std::process::exit(0);
        }
        // Says that it is there whenever it is asked, and fails at the end of the connection.
        "answers the test" => {
            let mut test = tell();
            let mut asked = [0];
            while test.read(&mut asked).is_ok_and(|read| read == 1) {
                let _ = test.write_all(&asked);
            }
            std::process::exit(3);
        }
        // Goes into the group that the test names, by which the end of its own would miss it.
        #[cfg(unix)]
        "leaves its group" | "leaves its group and hangs" => {
            use std::os::unix::process::CommandExt as _;
            let group = std::env::var(GROUP).expect("a group");
            let to = group.parse().expect("a number");
            let error = again("hangs").process_group(to).exec();
            println!("left: {:?}", error.kind());
            println!("terminal: {}", std::fs::File::open("/dev/tty").is_ok());
            if play == "leaves its group and hangs" {
                hang();
            }
            std::process::exit(0);
        }
        // Ends, and leaves a child in a group of its own, which holds what the script prints.
        #[cfg(unix)]
        "leaves one outside" => {
            use std::os::unix::process::CommandExt as _;
            let _child = again("waits for the test")
                .process_group(0)
                .spawn()
                .expect("a child");
            std::process::exit(0);
        }
        // Asks for a child outside of its job, and says what the system answered.
        #[cfg(windows)]
        "starts one that breaks away" => {
            use std::os::windows::process::CommandExt as _;
            const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
            let child = again("passes")
                .creation_flags(CREATE_BREAKAWAY_FROM_JOB)
                .spawn();
            println!(
                "{:?}",
                child.map(drop).map_err(|error| error.raw_os_error())
            );
            std::process::exit(0);
        }
        // A daemon with an input and variables of its own, which starts a script.
        "is a daemon" => {
            let ended = started(&wanted("says its variables", "")).end(&clock());
            println!("{}", ended.printed.text());
            std::process::exit(0);
        }
        // Starts a child that hangs, and goes on in its own way: it hangs too, or ends.
        "starts one and hangs" | "starts one and ends" => {
            let _child = again("hangs").spawn().expect("a child");
            if play == "starts one and hangs" {
                hang();
            }
            // It ends once the test says that it met the child.
            let mut told = [0];
            let _ = tell().read_exact(&mut told);
            std::process::exit(0);
        }
        other => panic!("no script plays {other}"),
    }
}

/// The arguments that start this test binary as a script.
const ARGUMENTS: [&str; 3] = [
    "--exact",
    "templates::script::tests::plays_a_script",
    "--nocapture",
];

/// This test binary once more, which plays `play`.
fn again(play: &str) -> std::process::Command {
    let program = std::env::current_exe().expect("this program");
    let mut command = std::process::Command::new(program);
    command.args(ARGUMENTS).env(PLAYS, play);
    command
}

/// Tells the test that this process stands, on a connection that ends with it.
fn tell() -> TcpStream {
    TcpStream::connect(std::env::var(TELLS).expect("where the test listens")).expect("the test")
}

/// Tells the test, and then runs until it is ended.
fn hang() -> ! {
    let _held = tell();
    loop {
        std::thread::park();
    }
}

fn millis(count: u64) -> Duration {
    Duration::from_millis(count).expect("a duration")
}

fn clock() -> SimulatedClock {
    SimulatedClock::new(Timestamp::from_unix_millis(1_767_225_600_000).expect("a time"))
}

fn yes() -> Yes {
    Yes::Rule("a-test".parse().expect("a name"))
}

/// A listener for the processes of a script, and where it listens.
fn listener() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let at = listener.local_addr().expect("an address").to_string();
    (listener, at)
}

/// This test binary as a script that plays `play`.
fn wanted(play: &str, tells: &str) -> Start {
    let program = std::env::current_exe().expect("the test binary");
    Start {
        script: Script::Words {
            program: program.to_str().expect("a path of text").to_owned(),
            arguments: ARGUMENTS.map(str::to_owned).to_vec(),
        },
        folder: std::env::temp_dir(),
        added: vec![(PLAYS.into(), play.into()), (TELLS.into(), tells.into())],
        within: millis(BOUND.as_secs() * 1000),
        kept: 64 * 1024,
    }
}

fn started(wanted: &Start) -> Running {
    start(wanted, &yes(), std::env::vars_os(), &clock()).expect("the script starts")
}

/// Whether the process at the other end of a connection ends.
fn is_gone(mut stream: TcpStream) -> bool {
    match stream.set_read_timeout(Some(BOUND)) {
        Ok(()) => {}
        // macOS takes no option for a connection that is closed on both sides, and nothing here closes
        // one: the process at the other end is gone already.
        Err(error) if error.kind() == io::ErrorKind::InvalidInput => return true,
        Err(error) => panic!("a timeout: {error}"),
    }
    match stream.read(&mut [0]) {
        Ok(read) => read == 0,
        Err(error) => !matches!(
            error.kind(),
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
        ),
    }
}

#[test]
fn a_script_ends_with_its_code_and_what_it_printed() {
    let clock = clock();
    let running = start(&wanted("passes", ""), &yes(), std::env::vars_os(), &clock)
        .expect("the script starts");
    clock.advance(millis(1200));
    let ended = running.end(&clock);
    assert_eq!(ended.how, How::Exited(ExitStatus::Code { code: 0 }));
    assert_eq!(ended.took, millis(1200));
    assert!(ended.closed && ended.tree_ended);
    let printed = ended.printed.text();
    let output = ended.output.text();
    for line in ["out one", "out two"] {
        assert!(printed.contains(line) && output.contains(line), "{printed}");
    }
    assert!(
        printed.contains("err one") && !output.contains("err one"),
        "{output}"
    );

    let failed = started(&wanted("fails", "")).end(&clock);
    assert_eq!(failed.how, How::Exited(ExitStatus::Code { code: 3 }));
    assert!(last_lines(&failed.printed.text(), 1).contains("it does not hold"));
}

#[test]
fn megabytes_are_read_and_their_end_is_kept() {
    let wanted = Start {
        kept: 4096,
        ..wanted("prints much", "")
    };
    let ended = started(&wanted).end(&clock());
    assert_eq!(ended.how, How::Exited(ExitStatus::Code { code: 0 }));
    assert!(ended.printed.of > 8 * 1024 * 1024, "{}", ended.printed.of);
    assert_eq!(ended.printed.bytes.len(), 4096);
    assert_eq!(last_lines(&ended.printed.text(), 1), "the last line");
}

#[test]
fn a_script_that_hangs_is_ended_at_its_limit() {
    let (_listener, at) = listener();
    let wanted = Start {
        within: millis(1),
        ..wanted("hangs", &at)
    };
    let ended = started(&wanted).end(&clock());
    // The end that is given is the one that the system gave to the program: a kill, and no 0.
    let How::TimedOut { exit: Some(exit) } = ended.how else {
        panic!("{:?}", ended.how);
    };
    assert!(!exit.passed(), "{exit:?}");
    assert_eq!(
        cfg!(unix),
        matches!(exit, ExitStatus::Signal { signal } if signal.get() == 9)
    );
    assert!(ended.closed, "nothing holds what it printed");
    assert!(ended.tree_ended);
}

#[test]
fn a_stop_ends_the_script_and_what_it_started() {
    let (listener, at) = listener();
    let running = started(&wanted("starts one and hangs", &at));
    let met = [0, 1].map(|_| listener.accept().expect("a process of the script").0);
    let stopper = running.stopper();
    stopper.stop();
    let ended = running.end(&clock());
    assert_eq!(ended.how, How::Stopped);
    assert!(ended.closed);
    for process in met {
        assert!(is_gone(process), "a process of the script runs on");
    }
    // A stop that comes late finds nobody.
    stopper.stop();
}

#[test]
fn a_script_that_ended_leaves_no_process_behind() {
    let (listener, at) = listener();
    let running = started(&wanted("starts one and ends", &at));
    let mut met = [0, 1].map(|_| listener.accept().expect("a process of the script").0);
    // Both stand. The one that waits for a word ends by itself, and the other hangs.
    for process in &mut met {
        let _ = process.write_all(&[1]);
    }
    let ended = running.end(&clock());
    assert_eq!(ended.how, How::Exited(ExitStatus::Code { code: 0 }));
    assert!(ended.closed);
    for process in met {
        assert!(is_gone(process), "a process of the script runs on");
    }
}

#[test]
fn dropping_a_running_script_ends_it() {
    let (listener, at) = listener();
    let running = started(&wanted("hangs", &at));
    assert_eq!(running.began(), clock().now());
    assert!(running.id() > 1 && running.id() != std::process::id());
    let (process, _) = listener.accept().expect("the script");
    drop(running);
    assert!(is_gone(process), "the script runs on");
}

#[test]
fn a_script_gets_its_folder_no_input_and_no_variable_of_the_daemon() {
    let folder = std::env::temp_dir();
    let own = std::env::vars_os().chain([
        ("HIVE_HOME".into(), "of-the-daemon".into()),
        ("HIVE_TOKEN".into(), "of-the-daemon".into()),
        ("SOME_KEY".into(), "of-the-daemon".into()),
    ]);
    let ended = start(&wanted("says its variables", ""), &yes(), own, &clock())
        .expect("the script starts")
        .end(&clock());
    let said = ended.printed.text();
    assert!(!said.contains("of-the-daemon"), "{said}");
    // Cargo gives this one to every test, so the process that starts the script has it.
    let has = "CARGO_PKG_NAME";
    assert!(std::env::var_os(has).is_some() && !KEPT.contains(&has));
    assert!(!said.contains(has), "{said}");
    assert!(
        said.contains(&format!("{PLAYS}=says its variables")),
        "{said}"
    );
    assert!(said.contains("input=0"), "{said}");
    let line = said
        .lines()
        .find_map(|line| line.strip_prefix("folder="))
        .expect("the folder");
    assert_eq!(
        Path::new(line).canonicalize().expect("the folder it says"),
        folder.canonicalize().expect("the folder")
    );
}

/// The input of a daemon is not the script's, whatever stands in it.
#[test]
fn a_script_does_not_read_the_input_of_the_daemon() {
    let mut daemon = again("is a daemon")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("a daemon");
    let mut input = daemon.stdin.take().expect("its input");
    // It reads none, so it may have ended by now.
    let _ = input.write_all(b"words of the person\n");
    drop(input);
    let output = daemon.wait_with_output().expect("its end");
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(said.contains("input=0"), "{said}");
}

/// A process that is out of the tree and holds what the script prints is seen by just that.
#[cfg(unix)]
#[test]
fn a_process_that_left_the_tree_and_holds_the_pipe_is_said() {
    let (listener, at) = listener();
    let mut running = started(&wanted("leaves one outside", &at));
    // The one outside, which runs for as long as this connection stands.
    let (met, _) = listener.accept().expect("the one outside");
    running.gone = Real::from_millis(50);
    let ended = running.end(&clock());
    assert_eq!(ended.how, How::Exited(ExitStatus::Code { code: 0 }));
    assert!(!ended.closed, "the one outside holds it");
    drop(met);
}

/// A program that the test started itself, in a group of its own, and the connection that holds it.
#[cfg(unix)]
fn another_group(listener: &TcpListener, at: &str) -> (std::process::Child, TcpStream) {
    use std::os::unix::process::CommandExt as _;
    let other = again("waits for the test")
        .env(TELLS, at)
        .stdout(Stdio::null())
        .process_group(0)
        .spawn()
        .expect("another process");
    (other, listener.accept().expect("the other one").0)
}

/// The program itself cannot leave the group that is ended with it, and it has no terminal.
#[cfg(unix)]
#[test]
fn the_program_stays_in_its_group() {
    let (listener, at) = listener();
    let (mut other, met) = another_group(&listener, &at);
    let mut wanted = wanted("leaves its group", &at);
    let group = other.id().to_string();
    wanted.added.push((GROUP.into(), group.into()));
    // Where it left its group, it hangs there until this.
    wanted.within = millis(10_000);
    let ended = started(&wanted).end(&clock());
    drop(met);
    other.wait().expect("its end");
    assert_eq!(ended.how, How::Exited(ExitStatus::Code { code: 0 }));
    let said = ended.output.text();
    assert!(said.contains("left: PermissionDenied"), "{said}");
    assert!(said.contains("terminal: false"), "{said}");
}

/// A stop ends a program that tried to get out of its reach.
#[cfg(unix)]
#[test]
fn a_stop_ends_a_program_that_tries_to_leave_its_group() {
    let (listener, at) = listener();
    let (mut other, met) = another_group(&listener, &at);
    let mut wanted = wanted("leaves its group and hangs", &at);
    let group = other.id().to_string();
    wanted.added.push((GROUP.into(), group.into()));
    let running = started(&wanted);
    let (process, _) = listener.accept().expect("the script");
    running.stopper().stop();
    let ended = running.end(&clock());
    drop(met);
    other.wait().expect("its end");
    assert!(is_gone(process), "the script runs on");
    assert_eq!(ended.how, How::Stopped);
    assert!(ended.closed && ended.tree_ended);
}

/// A stop between the end of a script and the call that takes that end changes nothing: a check that
/// failed is not made one that was stopped, which is no failure.
#[test]
fn a_stop_after_the_end_of_a_script_leaves_it_as_it_ended() {
    let running = started(&wanted("fails", ""));
    drop(running.shared.wait(BOUND, |state| state.ended.is_none()));
    running.stopper().stop();
    let ended = running.end(&clock());
    assert_eq!(ended.how, How::Exited(ExitStatus::Code { code: 3 }));
    assert!(ended.tree_ended);
}

/// Where the wait for the program failed, its id may be another's by now: nothing is ended by it, and
/// the end says that the tree was not.
#[cfg(unix)]
#[test]
fn nothing_is_ended_by_an_id_that_may_belong_to_another() {
    let (listener, at) = listener();
    let mut running = started(&wanted("answers the test", &at));
    let (mut process, _) = listener.accept().expect("the script");
    let gone = again("fails").stdout(Stdio::null()).spawn();
    let failed = Err(io::Error::other("the wait failed"));
    let program = Unreaped(gone.expect("a child"));
    (running.shared).tell(|state| state.ended = Some((program, failed)));
    running.gone = Real::from_millis(50);
    let ended = running.end(&clock());
    assert!(!ended.tree_ended);
    let code = u32::MAX;
    assert_eq!(ended.how, How::Exited(ExitStatus::Code { code }));
    process.write_all(&[7]).expect("the script stands");
    let mut said = [0];
    process.read_exact(&mut said).expect("the script answers");
    assert_eq!(said, [7]);
}

/// A program that is not gone in time is said, whatever the system said to the signal.
#[test]
fn a_program_that_is_not_gone_leaves_the_tree_unended() {
    let (_listener, at) = listener();
    let mut running = started(&wanted("hangs", &at));
    running.within = millis(1);
    // No time for it to go, as where the system holds a program that it has ended.
    running.gone = Real::ZERO;
    let ended = running.end(&clock());
    let How::TimedOut { exit } = ended.how else {
        panic!("{:?}", ended.how);
    };
    assert_eq!(ended.tree_ended, exit.is_some());
}

/// The job lets no process out of it.
#[cfg(windows)]
#[test]
fn no_process_breaks_away_from_the_job() {
    let ended = started(&wanted("starts one that breaks away", "")).end(&clock());
    let said = ended.output.text();
    assert!(said.contains("Err(Some(5))"), "{said}");
}

/// A program that lies in the folder of the work is not the one of the system.
#[cfg(windows)]
#[test]
fn cmd_takes_no_program_of_the_folder_it_runs_in() {
    let folder = Folder::new("cmd");
    std::fs::write(folder.0.join("planted-tool.bat"), "@echo planted\r\n").expect("a file");
    let wanted = Start {
        script: Script::Shell {
            shell: Shell::Cmd,
            text: "planted-tool".to_owned(),
        },
        folder: folder.0.clone(),
        ..wanted("passes", "")
    };
    let ended = started(&wanted).end(&clock());
    assert!(!ended.output.text().contains("planted"));
    assert_ne!(ended.how, How::Exited(ExitStatus::Code { code: 0 }));
}

/// The `bash` of the folder of Windows starts another system.
#[cfg(windows)]
#[test]
fn the_bash_of_windows_is_not_taken() {
    let folder = Folder::new("bash");
    let program = folder.0.join("bash.exe");
    std::fs::write(&program, "").expect("a file");
    let variables = |root: &Path| {
        BTreeMap::from([
            ("PATH".into(), folder.0.clone().into_os_string()),
            ("SYSTEMROOT".into(), root.as_os_str().to_owned()),
        ])
    };
    let elsewhere = std::env::temp_dir().join("no-such-folder-of-hive");
    let missed = |name: &str| {
        find(name, &folder.0, &variables(&folder.0))
            .expect_err("it is not taken")
            .to_string()
    };
    // It is named only where it stands there.
    for (name, named) in [("bash", true), ("sh", false)] {
        let said = missed(name);
        assert_eq!(said.contains("the one of Windows"), named, "{said}");
        assert!(
            said.ends_with("put the folder `bin` of Git for Windows into PATH"),
            "{said}"
        );
    }
    let found = find("bash", &folder.0, &variables(&elsewhere)).ok();
    assert_eq!(
        found.map(|found| found.to_string_lossy().to_lowercase()),
        Some(program.to_string_lossy().to_lowercase())
    );
}

#[cfg(unix)]
#[test]
fn a_file_that_nobody_may_run_is_no_program() {
    use std::os::unix::fs::PermissionsExt as _;
    let folder = Folder::new("mode");
    let program = folder.0.join("a-tool");
    std::fs::write(&program, "").expect("a file");
    let mode = |mode: u32| {
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(&program, mode).expect("its mode");
        find("./a-tool", &folder.0, &BTreeMap::new()).is_ok()
    };
    assert!(!mode(0o644));
    assert!(mode(0o755));
}

/// Dropping what is left of a program takes its last trace out of the system.
#[cfg(target_os = "linux")]
#[test]
fn a_program_that_ended_is_reaped_as_it_is_dropped() {
    let child = again("fails").stdout(Stdio::null()).spawn();
    let mut program = Unreaped(child.expect("a child"));
    tree::wait_unreaped(&mut program.0).expect("its end");
    let trace = PathBuf::from(format!("/proc/{}", program.0.id()));
    assert!(trace.exists(), "it ended and is not reaped");
    drop(program);
    assert!(!trace.exists());
}

#[test]
fn an_end_that_cannot_be_read_is_no_pass() {
    let code = u32::MAX;
    assert_eq!(how(Cut::No, None), How::Exited(ExitStatus::Code { code }));
    assert_eq!(how(Cut::Limit, None), How::TimedOut { exit: None });
}

#[test]
fn a_log_gets_no_word_of_the_command_and_no_value() {
    let start = Start {
        script: Script::Words {
            program: "a-command".to_owned(),
            arguments: vec!["an-argument".to_owned()],
        },
        added: vec![("A_NAME".into(), "a-value".into())],
        ..wanted("passes", "")
    };
    let said = format!("{start:?}");
    assert!(said.contains("A_NAME"), "{said}");
    for word in ["a-command", "an-argument", "a-value"] {
        assert!(!said.contains(word), "{said}");
    }
}

/// A folder of a test, removed with it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("hive-script-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).expect("a folder");
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Writes a program by a process of its own. Where this one wrote it, a process that another test starts
/// at that moment may still hold it open for writing, and the system then starts it for nobody.
#[cfg(unix)]
fn write_program(program: &Path, text: &str) {
    let mut writer = Command::new("/bin/sh")
        .args(["-c", "cat > \"$0\" && chmod 755 \"$0\""])
        .arg(program)
        .stdin(Stdio::piped())
        .spawn()
        .expect("a shell");
    let mut input = writer.stdin.take().expect("its input");
    input.write_all(text.as_bytes()).expect("the text");
    drop(input);
    assert!(writer.wait().expect("its end").success());
}

/// What a script gets of the daemon's variables, written out once more: a name that joins the list
/// is one that every script of a project then reads.
#[test]
fn the_variables_that_pass_are_these() {
    let these: BTreeSet<&str> = [
        "APPDATA",
        "CARGO_HOME",
        "COMSPEC",
        "HOME",
        "HOMEDRIVE",
        "HOMEPATH",
        "LANG",
        "LC_ALL",
        "LOCALAPPDATA",
        "LOGNAME",
        "NUMBER_OF_PROCESSORS",
        "PATH",
        "PATHEXT",
        "PROCESSOR_ARCHITECTURE",
        "PROGRAMDATA",
        "PROGRAMFILES",
        "PROGRAMFILES(X86)",
        "RUSTUP_HOME",
        "SHELL",
        "SYSTEMDRIVE",
        "SYSTEMROOT",
        "TEMP",
        "TMP",
        "TMPDIR",
        "USER",
        "USERNAME",
        "USERPROFILE",
        "WINDIR",
    ]
    .into();
    assert_eq!(KEPT.iter().copied().collect::<BTreeSet<_>>(), these);
}

/// A folder of `PATH` that is not absolute is one of the work, for the runner and for the script.
#[test]
fn the_script_gets_the_absolute_folders_of_path_alone() {
    let absolute = std::env::temp_dir();
    let all = ["", ".", "tools", "../bin"].map(PathBuf::from);
    let all = all.into_iter().chain([absolute.clone()]);
    let path = std::env::join_paths(all).expect("a PATH");
    let one = std::slice::from_ref(&absolute);
    assert_eq!(folders(&path), one);
    let own = [(OsString::from("PATH"), path.clone())];
    for made in [environment(own.clone(), &[]), environment([], &own)] {
        assert_eq!(folders(&made[OsStr::new("PATH")]), one);
        let left = std::env::split_paths(&made[OsStr::new("PATH")]).count();
        assert_eq!(left, 1, "nothing else is left in it");
    }
    // Where none is left, those of the system stand there: an empty one is the folder of the work.
    let root = ("SYSTEMROOT".into(), absolute.clone().into_os_string());
    for path in ["", ".", "tools"] {
        let own = [("PATH".into(), path.into()), root.clone()];
        let made = environment(own, &[]);
        let system = of_the_system(&made);
        assert_eq!(system.len(), 2);
        assert_eq!(folders(&made[OsStr::new("PATH")]), system, "{path}");
    }
}

/// A `PATH` that names folders of the work alone finds nothing that lies there.
#[cfg(unix)]
#[test]
fn a_shell_finds_no_program_of_the_folder_it_runs_in() {
    let folder = Folder::new("planted");
    let program = folder.0.join("planted-tool");
    write_program(&program, "#!/bin/sh\necho planted\n");
    for path in [None, Some(""), Some("."), Some("tools:.")] {
        let wanted = Start {
            script: Script::Shell {
                shell: Shell::Sh,
                text: "planted-tool".to_owned(),
            },
            folder: folder.0.clone(),
            ..wanted("passes", "")
        };
        let own = path.map(|path| (OsString::from("PATH"), OsString::from(path)));
        let ended = start(&wanted, &yes(), own, &clock())
            .expect("the shell of the system")
            .end(&clock());
        assert!(!ended.output.text().contains("planted"), "{path:?}");
        assert_eq!(ended.how, How::Exited(ExitStatus::Code { code: 127 }));
    }
}

#[test]
fn the_environment_is_what_is_named_and_what_is_added() {
    let pair = |name: &str, value: &str| (OsString::from(name), OsString::from(value));
    let made = environment(
        [
            pair("LANG", "a"),
            pair("HOME", "b"),
            pair("HIVE_HOME", "c"),
            pair("ANYTHING", "d"),
        ],
        &[pair("LANG", "e"), pair("HIVE_ANSWER", "f")],
    );
    let names: Vec<(&str, &str)> = made
        .iter()
        .map(|(name, value)| (name.to_str().unwrap_or(""), value.to_str().unwrap_or("")))
        // What `cmd` is told on Windows, and the folders of the system.
        .filter(|(name, _)| !matches!(*name, "NoDefaultCurrentDirectoryInExePath" | "PATH"))
        .collect();
    assert_eq!(names, [("HIVE_ANSWER", "f"), ("HOME", "b"), ("LANG", "e")]);
    let nothing = environment([], &[]).len();
    assert_eq!(nothing, 1 + usize::from(cfg!(windows)));
    let other_case = environment([pair("Lang", "a")], &[pair("LANG", "b")]);
    assert_eq!(other_case.len(), nothing + 1, "{other_case:?}");
    assert_eq!(
        environment([pair("Lang", "a")], &[]).len(),
        nothing + usize::from(cfg!(windows))
    );
}

#[test]
fn what_is_not_there_is_said_and_the_command_is_not() {
    let words = |program: &str| Start {
        script: Script::Words {
            program: program.to_owned(),
            arguments: vec!["an-argument".to_owned()],
        },
        ..wanted("passes", "")
    };
    let refused = |wanted: &Start| {
        let error = start(wanted, &yes(), std::env::vars_os(), &clock());
        let error = error.expect_err("it is not there");
        let said = error.to_string();
        assert!(!said.contains("no-such") && !said.contains("argument"));
        error
    };
    let error = refused(&words("no-such-program-anywhere"));
    assert!(matches!(error, NotStarted::NotInPath), "{error:?}");
    let error = refused(&words("tools/no-such-program"));
    assert!(matches!(error, NotStarted::NotThere), "{error:?}");
    let nowhere = Start {
        folder: std::env::temp_dir().join("no-such-folder-of-hive"),
        ..wanted("passes", "")
    };
    assert!(matches!(
        start(&nowhere, &yes(), std::env::vars_os(), &clock()),
        Err(NotStarted::Folder)
    ));
}

/// A script whose first line was written on Windows is there, and what it asks for is not.
#[cfg(unix)]
#[test]
fn a_program_whose_interpreter_is_not_there_is_said_to_be_there() {
    let folder = Folder::new("interpreter");
    let program = folder.0.join("a-tool");
    write_program(&program, "#!/bin/sh\r\nexit 0\r\n");
    let wanted = Start {
        script: Script::Words {
            program: "./a-tool".to_owned(),
            arguments: Vec::new(),
        },
        folder: folder.0.clone(),
        ..wanted("passes", "")
    };
    let error = start(&wanted, &yes(), std::env::vars_os(), &clock());
    let error = error.expect_err("nothing runs it");
    assert!(matches!(error, NotStarted::NoInterpreter), "{error:?}");
}

/// The folders are told apart as Windows does it, on every system that runs this test.
#[test]
fn a_bash_of_windows_is_known_by_its_folder_in_any_case() {
    let root = Some(Path::new("/WINDOWS"));
    for (folder, other) in [
        ("/Windows/System32", true),
        ("/windows", true),
        ("/Users/a/AppData/Local/Microsoft/WindowsApps", true),
        ("/Program Files/Git/bin", false),
        ("/Windows Tools/bin", false),
    ] {
        assert_eq!(
            starts_another_system(Path::new(folder), root),
            other,
            "{folder}"
        );
    }
}

/// The shell of the system, which every machine has: `sh`, and `cmd` on Windows.
#[test]
fn a_shell_reads_the_text_where_the_definition_names_one() {
    let (shell, text) = if cfg!(windows) {
        (Shell::Cmd, r#"echo "one two" & exit 5"#)
    } else {
        (Shell::Sh, r#"echo "one two" | cat; exit 5"#)
    };
    let wanted = Start {
        script: Script::Shell {
            shell,
            text: text.to_owned(),
        },
        ..wanted("passes", "")
    };
    let ended = started(&wanted).end(&clock());
    assert_eq!(ended.how, How::Exited(ExitStatus::Code { code: 5 }));
    assert!(last_lines(&ended.output.text(), 1).contains("one two"));
}

#[test]
fn a_program_is_looked_for_in_path_and_one_with_a_folder_below_the_script() {
    let program = std::env::current_exe().expect("the test binary");
    let folder = program.parent().expect("its folder");
    let name = program.file_name().and_then(OsStr::to_str).expect("a name");
    let path = |value: &OsStr| BTreeMap::from([(OsString::from("PATH"), value.to_owned())]);
    let found = |name: &str, below: &Path, path: &BTreeMap<OsString, OsString>| {
        find(name, below, path).ok()
    };
    let elsewhere = std::env::temp_dir();
    let on_path = path(folder.as_os_str());
    assert_eq!(found(name, &elsewhere, &on_path), Some(program.clone()));
    // On Windows a name without its ending is found by the endings of the system.
    if let Some(stem) = name.strip_suffix(".exe") {
        assert!(found(stem, &elsewhere, &on_path).is_some());
    }
    assert_eq!(found(name, folder, &BTreeMap::new()), None);
    let below = format!("./{name}");
    assert!(found(&below, folder, &BTreeMap::new()).is_some());
    assert_eq!(found(&below, &elsewhere, &on_path), None);
}
