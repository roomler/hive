//! The twenty seeded faults of the ticket, each with the finding and the advice that the doctor
//! must give.
//!
//! Each fault is seeded into a clean install of its own ([`Clean`]), with the daemon of this
//! build serving the home but where the fault is of the daemon. The check of the fault must give
//! its state and say what it found, and no other check may fail. A fault that a system cannot hold
//! (a download mark on Linux) gives `skip` there. Then the test does what the advice says, with the
//! commands that it names, and the check must be better than before, with no other that fails: an
//! advice that leads nowhere, or breaks something else, fails the test.

use std::fs;
use std::io::{Seek as _, SeekFrom, Write as _};
use std::net::{Ipv4Addr, TcpListener};
use std::thread;

use hive::daemon::home::write_api_file;
use hive::doctor::report::{Id, State};
use hive_api::contract::MAJOR;
use hive_api::contract::door::{ApiFile, Token};
use hive_api::contract::proof::ProofKey;
use hive_core::clock::SimulatedClock;
use hive_core::place::System;
use hive_core::time::Timestamp;
use hive_store::sqlite::local::Roots;
use serde_json::json;

use super::seeded::{Clean, NOW, Pretender, Put, hive};

/// A seeded fault (the module doc).
pub(crate) struct Fault {
    /// What the fault is.
    pub(crate) name: &'static str,
    /// The check that must find it.
    pub(crate) check: Id,
    /// The state that the check must give on a system.
    pub(crate) state: fn(System) -> State,
    /// What the finding must say, where the check does not skip.
    pub(crate) says: &'static str,
    /// What its advice must say, where the check does not skip.
    pub(crate) advice: &'static str,
    /// Whether the daemon of this build serves the home.
    pub(crate) serving: bool,
    /// How the program is put in place.
    pub(crate) put: Put,
    /// Seeds the fault into a clean install.
    pub(crate) seed: fn(&mut Clean),
    /// Does what the advice says, or `None` where it asks for what no test has: a newer Hive, a
    /// backup, a folder that no sync client copies, or nothing at all.
    pub(crate) follow: Option<fn(&mut Clean)>,
}

fn fail(_: System) -> State {
    State::Fail
}

fn warn(_: System) -> State {
    State::Warn
}

/// A download mark: a `warn` on Windows, a `fail` on macOS, and nothing on Linux.
fn marked(system: System) -> State {
    match system {
        System::Windows => State::Warn,
        System::MacOs => State::Fail,
        System::Linux => State::Skip,
    }
}

/// The faults, in the order of the checks.
pub(crate) const FAULTS: [Fault; 20] = [
    Fault {
        name: "the installed binary is gone",
        check: Id::Binary,
        state: fail,
        says: "is not there",
        advice: "install it with hive setup",
        serving: true,
        put: Put::Linked,
        seed: binary_gone,
        follow: Some(set_up_from_the_download),
    },
    Fault {
        name: "another hive is first on the path",
        check: Id::Binary,
        state: fail,
        says: "another program is the first hive on the path",
        advice: "before its folder on the path",
        serving: true,
        put: Put::Linked,
        seed: another_hive_first,
        follow: Some(folder_first_on_the_path),
    },
    Fault {
        name: "an old binary is left beside the installed one",
        check: Id::Binary,
        state: warn,
        says: "left files beside it",
        advice: "run hive setup again once no hook runs them",
        serving: true,
        put: Put::Linked,
        seed: old_binary_beside,
        follow: Some(set_up_again),
    },
    Fault {
        name: "the binary bears the mark of a download",
        check: Id::Marks,
        state: marked,
        says: "the mark of a download",
        advice: "take the mark off with",
        serving: true,
        put: Put::Copied,
        seed: download_mark,
        follow: Some(mark_taken_off),
    },
    Fault {
        name: "others may write the home",
        check: Id::Home,
        state: fail,
        says: "others may write into the home",
        advice: "to you",
        serving: true,
        put: Put::Linked,
        seed: others_may_write,
        follow: Some(home_of_the_user_alone),
    },
    Fault {
        name: "the home lies in a synced folder",
        check: Id::Home,
        state: fail,
        says: "OneDrive",
        advice: "move the home to a local folder",
        serving: true,
        put: Put::Linked,
        seed: synced,
        follow: None,
    },
    Fault {
        name: "a newer hive wrote the database",
        check: Id::Database,
        state: fail,
        says: "newer Hive",
        advice: "run the newer Hive that wrote it",
        serving: true,
        put: Put::Linked,
        seed: newer_database,
        follow: None,
    },
    Fault {
        name: "a page of the database is damaged",
        check: Id::Database,
        state: fail,
        says: "database",
        advice: "hive db check",
        serving: true,
        put: Put::Linked,
        seed: damaged_page,
        follow: None,
    },
    Fault {
        name: "the folder of the bodies does not list",
        check: Id::Bodies,
        state: fail,
        says: "does not list",
        advice: "give the folder back to the user of the home",
        serving: true,
        put: Put::Linked,
        seed: bodies_do_not_list,
        follow: Some(bodies_a_folder_again),
    },
    Fault {
        name: "an entry of the bodies does not read",
        check: Id::Bodies,
        state: fail,
        says: "an entry of the bodies does not read",
        advice: "give the entry back to the user of the home",
        serving: true,
        put: Put::Linked,
        seed: entry_does_not_read,
        follow: Some(entry_given_back),
    },
    Fault {
        name: "no daemon runs",
        check: Id::Daemon,
        state: fail,
        says: "no daemon runs",
        advice: "start it with hive daemon start",
        serving: false,
        put: Put::Linked,
        seed: nothing,
        follow: Some(Clean::start),
    },
    Fault {
        name: "the api file names a port that nobody answers",
        check: Id::Daemon,
        state: fail,
        says: "names a port where no daemon answers",
        advice: "start the daemon again with hive daemon start",
        serving: false,
        put: Put::Linked,
        seed: stale_port,
        follow: Some(Clean::start),
    },
    Fault {
        name: "another program holds the port without the proof",
        check: Id::Daemon,
        state: fail,
        says: "another program holds the port",
        advice: "stop the program that holds the port",
        serving: false,
        put: Put::Linked,
        seed: pretender,
        follow: Some(port_free_and_started),
    },
    Fault {
        name: "the harness is of a version that was not tested",
        check: Id::Harness,
        state: warn,
        says: "0.0.1",
        advice: "nothing is to be done",
        serving: true,
        put: Put::Linked,
        seed: untested_version,
        follow: None,
    },
    Fault {
        name: "a point of the hooks is missing",
        check: Id::Hooks,
        state: fail,
        says: "lacks Hive's hook at",
        advice: "set it with hive setup",
        serving: true,
        put: Put::Linked,
        seed: point_missing,
        follow: Some(set_up_again),
    },
    Fault {
        name: "the hooks name another program",
        check: Id::Hooks,
        state: fail,
        says: "another program",
        advice: "again, which names the installed program",
        serving: true,
        put: Put::Linked,
        seed: hooks_of_another_program,
        follow: Some(set_up_again),
    },
    Fault {
        name: "the project's settings turn every hook off",
        check: Id::Hooks,
        state: fail,
        says: "disableAllHooks",
        advice: "take disableAllHooks out of",
        serving: true,
        put: Put::Linked,
        seed: project_turns_hooks_off,
        follow: Some(project_lets_hooks_run),
    },
    Fault {
        name: "the clock is behind the build",
        check: Id::Clock,
        state: fail,
        says: "before this build was made",
        advice: "set the system's clock right",
        serving: true,
        put: Put::Linked,
        seed: clock_behind,
        follow: Some(clock_right),
    },
    Fault {
        name: "a proxy takes the loopback address",
        check: Id::Proxy,
        state: warn,
        says: "no NO_PROXY spares the loopback address",
        advice: "set NO_PROXY and no_proxy to localhost,127.0.0.1",
        serving: true,
        put: Put::Linked,
        seed: proxy_without_exceptions,
        follow: Some(loopback_spared),
    },
    Fault {
        name: "the file of trusted certificates is missing",
        check: Id::Trust,
        state: warn,
        says: "SSL_CERT_FILE",
        advice: "point SSL_CERT_FILE at the certificates of the proxy",
        serving: true,
        put: Put::Linked,
        seed: trust_file_missing,
        follow: Some(trust_file_there),
    },
];

fn nothing(_: &mut Clean) {}

fn binary_gone(clean: &mut Clean) {
    fs::remove_file(&clean.program).expect("the program is removed");
}

fn another_hive_first(clean: &mut Clean) {
    let other = clean.folder().join("other");
    fs::create_dir_all(&other).expect("another folder");
    let name = clean.program.file_name().expect("a name").to_owned();
    fs::copy(
        hive_testkit::fake::args::program().expect("a program"),
        other.join(name),
    )
    .expect("another hive");
    let path = clean.machine.vars.get("PATH").cloned().expect("a path");
    let mut folders = vec![other];
    folders.extend(std::env::split_paths(&path));
    clean
        .machine
        .set("PATH", std::env::join_paths(folders).expect("a path"));
}

fn old_binary_beside(clean: &mut Clean) {
    let mut old = clean.program.clone().into_os_string();
    old.push(".old");
    fs::write(old, b"the program before the upgrade").expect("an old binary");
}

fn download_mark(clean: &mut Clean) {
    match System::here() {
        System::Windows => {
            let stream = format!("{}:Zone.Identifier", clean.program.display());
            fs::write(stream, b"[ZoneTransfer]\r\nZoneId=3\r\n").expect("the mark of a download");
        }
        System::MacOs => {
            let status = std::process::Command::new("/usr/bin/xattr")
                .args(["-w", "com.apple.quarantine", "0081;00000000;Browser;"])
                .arg(&clean.program)
                .status()
                .expect("xattr runs");
            assert!(status.success(), "xattr marks the program");
        }
        System::Linux => {}
    }
}

fn others_may_write(clean: &mut Clean) {
    let home = clean.home();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&home, fs::Permissions::from_mode(0o777))
            .expect("the mode of the home");
    }
    #[cfg(windows)]
    {
        // Everyone, by its well-known security identifier, may change what the home holds.
        let status = std::process::Command::new("icacls")
            .arg(&home)
            .args(["/grant", "*S-1-1-0:(OI)(CI)M"])
            .stdout(std::process::Stdio::null())
            .status()
            .expect("icacls runs");
        assert!(status.success(), "icacls gives everyone the right to write");
    }
}

fn synced(clean: &mut Clean) {
    clean.machine.roots = Roots {
        synced: vec![(clean.home(), "OneDrive")],
    };
}

/// The database of the home, with the bytes from `at` written over in place.
fn write_into_database(clean: &Clean, at: u64, bytes: &[u8]) {
    let file = clean.home().join(hive_store::sqlite::FILE);
    let mut opened = fs::OpenOptions::new()
        .write(true)
        .open(&file)
        .expect("the database opens to be written");
    opened
        .seek(SeekFrom::Start(at))
        .and_then(|_| opened.write_all(bytes))
        .expect("the database is written");
}

fn newer_database(clean: &mut Clean) {
    // The user version of the header, which the store keeps its schema in, at byte 60. The file
    // holds the header that the store of the test wrote before the daemon opened it.
    let newer = hive_store::sqlite::schema::known() + 1;
    write_into_database(clean, 60, &newer.to_be_bytes());
}

fn damaged_page(clean: &mut Clean) {
    let file = clean.home().join(hive_store::sqlite::FILE);
    let held = fs::read(&file).expect("the database reads");
    let size = match u16::from_be_bytes([held[16], held[17]]) {
        1 => 65536,
        size => usize::from(size),
    };
    let pages = held.len() / size;
    assert!(pages >= 2, "the database has a second page");
    // Every page after the header's is no page: the pages that the log of the daemon's store
    // holds read from there, and the others are damaged.
    write_into_database(clean, size as u64, &vec![0xA5; (pages - 1) * size]);
}

fn bodies_do_not_list(clean: &mut Clean) {
    let folder = clean.home().join(hive_store::blobs::FOLDER);
    if folder.is_dir() {
        fs::remove_dir_all(&folder).expect("the folder of the bodies is removed");
    }
    fs::write(&folder, b"no folder").expect("a file where the folder of the bodies lies");
}

fn entry_does_not_read(clean: &mut Clean) {
    let folder = clean
        .home()
        .join(hive_store::blobs::FOLDER)
        .join("sha256")
        .join("ab");
    fs::create_dir_all(&folder).expect("a folder of the bodies");
    let entry = folder.join("c".repeat(62));
    fs::write(&entry, b"a body").expect("an entry of the bodies");
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        // Held open with no share, the entry opens for no other.
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&entry)
            .expect("the entry is held");
        clean.held.push(held);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&entry, fs::Permissions::from_mode(0o000))
            .expect("the mode of the entry");
    }
}

/// Writes an `api.json` into the home that names `port`.
fn api_file_naming(clean: &Clean, port: u16) {
    let file = ApiFile {
        api: MAJOR,
        port,
        token: Token::from_bytes([7; 32]),
        proof: ProofKey::from_bytes([9; 32]),
    };
    write_api_file(&clean.home(), &file).expect("the api file is written");
}

fn stale_port(clean: &mut Clean) {
    let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .and_then(|listener| listener.local_addr())
        .expect("a free port")
        .port();
    api_file_naming(clean, port);
}

fn pretender(clean: &mut Clean) {
    let pretender = Pretender::start().expect("a program holds a port");
    api_file_naming(clean, pretender.port());
    clean.pretender = Some(pretender);
}

fn untested_version(clean: &mut Clean) {
    clean
        .fake
        .install(Some("0.0.1"))
        .expect("a version that was not tested");
}

/// `hive setup` of the installed program, for the profile of the test.
fn set_up_again(clean: &mut Clean) {
    let (program, profile) = (clean.program.clone(), clean.profile.clone());
    clean.setup(&program, &[], Some(&profile));
}

/// `hive setup` of a download, for the profile of the test.
fn set_up_from_the_download(clean: &mut Clean) {
    let profile = clean.profile.clone();
    clean.setup(&hive(), &[], Some(&profile));
}

fn folder_first_on_the_path(clean: &mut Clean) {
    let path = clean.machine.vars.get("PATH").cloned().expect("a path");
    let mut folders = vec![clean.program.parent().expect("a folder").to_owned()];
    folders.extend(std::env::split_paths(&path));
    clean
        .machine
        .set("PATH", std::env::join_paths(folders).expect("a path"));
}

fn mark_taken_off(clean: &mut Clean) {
    match System::here() {
        System::Windows => {
            let stream = format!("{}:Zone.Identifier", clean.program.display());
            fs::remove_file(stream).expect("the mark is taken off");
        }
        System::MacOs => {
            let status = std::process::Command::new("/usr/bin/xattr")
                .args(["-d", "com.apple.quarantine"])
                .arg(&clean.program)
                .status()
                .expect("xattr runs");
            assert!(status.success(), "xattr takes the mark off");
        }
        System::Linux => {}
    }
}

/// Runs the commands of the advice as it words them, in the shells that a person has: on Windows
/// PowerShell, and the command prompt where the words do not name PowerShell alone.
fn home_of_the_user_alone(clean: &mut Clean) {
    let report = clean.report();
    let advice = report
        .checks
        .iter()
        .find(|check| check.id == Id::Home)
        .and_then(|check| check.advice.clone())
        .expect("the home has an advice");
    let commands = advice
        .strip_prefix("run ")
        .and_then(|advice| advice.split_once(", which"))
        .map(|(commands, _)| commands)
        .unwrap_or_else(|| panic!("the advice names commands: {advice}"));
    #[cfg(windows)]
    let (commands, both) = commands
        .strip_suffix(" in PowerShell")
        .map_or((commands, true), |commands| (commands, false));
    for command in commands.split(" and then ") {
        #[cfg(unix)]
        let shells = [std::process::Command::new("sh")
            .args(["-c", command])
            .status()];
        #[cfg(windows)]
        let shells = {
            use std::os::windows::process::CommandExt as _;
            let powershell = std::process::Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", command])
                .stdout(std::process::Stdio::null())
                .status();
            let prompt = both.then(|| {
                std::process::Command::new("cmd")
                    .raw_arg(format!("/D /S /C \"{command}\""))
                    .stdout(std::process::Stdio::null())
                    .status()
            });
            [Some(powershell), prompt].into_iter().flatten()
        };
        for ran in shells {
            let status = ran.expect("the shell runs");
            assert!(status.success(), "{command}: {status}");
        }
    }
}

fn bodies_a_folder_again(clean: &mut Clean) {
    let folder = clean.home().join(hive_store::blobs::FOLDER);
    fs::remove_file(&folder).expect("the file goes");
    fs::create_dir(&folder).expect("the folder of the bodies");
}

fn entry_given_back(clean: &mut Clean) {
    #[cfg(windows)]
    clean.held.clear();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let entry = clean
            .home()
            .join(hive_store::blobs::FOLDER)
            .join("sha256")
            .join("ab")
            .join("c".repeat(62));
        fs::set_permissions(&entry, fs::Permissions::from_mode(0o600))
            .expect("the mode of the entry");
    }
}

fn port_free_and_started(clean: &mut Clean) {
    clean.pretender = None;
    clean.start();
}

fn project_lets_hooks_run(clean: &mut Clean) {
    let file = clean.machine.here.join(".claude").join("settings.json");
    fs::write(file, "{}").expect("the project's settings");
}

fn clock_right(clean: &mut Clean) {
    clean.machine.clock = SimulatedClock::new(Timestamp::from_unix_millis(NOW).expect("a time"));
}

fn loopback_spared(clean: &mut Clean) {
    for name in ["NO_PROXY", "no_proxy"] {
        clean.machine.set(name, "localhost,127.0.0.1");
    }
}

fn trust_file_there(clean: &mut Clean) {
    let file = clean.folder().join("missing.pem");
    fs::write(
        file,
        "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n",
    )
    .expect("the certificates");
}

fn point_missing(clean: &mut Clean) {
    // The entries of a real `hive setup claude`, whose record in the home the undo of them reads.
    let file = clean.profile.join("settings.json");
    fs::remove_file(&file).expect("the settings of the test go");
    let (program, profile) = (clean.program.clone(), clean.profile.clone());
    clean.done(&program, &["setup", "claude"], Some(&profile));
    let mut settings: serde_json::Value =
        serde_json::from_slice(&fs::read(&file).expect("the settings")).expect("JSON");
    let hooks = settings["hooks"].as_object_mut().expect("the hooks");
    let first = hooks.keys().next().cloned().expect("a point");
    hooks.remove(&first);
    write_settings(clean, &settings);
}

fn hooks_of_another_program(clean: &mut Clean) {
    // A setup under a prefix, for this home and this profile: a copy of the program is put in
    // another folder, and the hooks name it.
    fs::remove_file(clean.profile.join("settings.json")).expect("the settings of the test go");
    let (prefix, home) = (clean.folder().join("other"), clean.home());
    let profile = clean.profile.clone();
    let words = [
        "--prefix",
        prefix.to_str().expect("a path of the test is text"),
        "--home",
        home.to_str().expect("a path of the test is text"),
    ];
    clean.setup(&hive(), &words, Some(&profile));
}

fn write_settings(clean: &Clean, settings: &serde_json::Value) {
    fs::write(
        clean.profile.join("settings.json"),
        format!("{settings:#}\n"),
    )
    .expect("the settings of the profile");
}

fn project_turns_hooks_off(clean: &mut Clean) {
    let folder = clean.machine.here.join(".claude");
    fs::create_dir_all(&folder).expect("the folder of the project's settings");
    fs::write(
        folder.join("settings.json"),
        json!({"disableAllHooks": true}).to_string(),
    )
    .expect("the project's settings");
}

fn clock_behind(clean: &mut Clean) {
    let day_before = Timestamp::from_unix_millis(NOW - 86_400_000).expect("a time");
    clean.machine.clock = SimulatedClock::new(day_before);
}

fn proxy_without_exceptions(clean: &mut Clean) {
    clean
        .machine
        .set("HTTPS_PROXY", "http://proxy.example:3128");
}

fn trust_file_missing(clean: &mut Clean) {
    let missing = clean.folder().join("missing.pem");
    clean.machine.set("SSL_CERT_FILE", missing);
}

/// What is wrong with the report of the doctor on a clean install with one fault seeded into it
/// (the module doc), each in a line.
fn wrong(fault: &Fault, system: System) -> Vec<String> {
    let mut clean = Clean::new(fault.serving, fault.put);
    (fault.seed)(&mut clean);
    let report = clean.report();
    let state = (fault.state)(system);
    let mut wrong = Vec::new();
    let found = report
        .checks
        .iter()
        .find(|check| check.id == fault.check)
        .expect("each check runs");
    if found.state != state || (state != State::Skip && !found.says.contains(fault.says)) {
        wrong.push(format!(
            "{}: {} gives {} and says {:?}, not {state} with {:?}",
            fault.name, fault.check, found.state, found.says, fault.says
        ));
    }
    if state != State::Skip
        && !found
            .advice
            .as_deref()
            .is_some_and(|advice| advice.contains(fault.advice))
    {
        wrong.push(format!(
            "{}: {} advises {:?}, not {:?}",
            fault.name, fault.check, found.advice, fault.advice
        ));
    }
    for other in report.checks.iter().filter(|check| check.id != fault.check) {
        if other.state == State::Fail {
            wrong.push(format!(
                "{}: {} fails as well: {}",
                fault.name, other.id, other.says
            ));
        }
    }
    let Some(follow) = fault.follow.filter(|_| state != State::Skip) else {
        return wrong;
    };
    follow(&mut clean);
    let after = clean.report();
    for check in &after.checks {
        let better = check.id != fault.check || check.state < found.state;
        if check.state == State::Fail || !better {
            wrong.push(format!(
                "{}: with its advice followed, {:?}, {} gives {} and says {:?}",
                fault.name, found.advice, check.id, check.state, check.says
            ));
        }
    }
    wrong
}

/// How many faults are seeded at once, each into an install of its own with a daemon of its own,
/// so that the twenty end well within the bound of the runner of the tests on a loaded machine.
const AT_ONCE: usize = 4;

/// Seeds each fault into a clean install of its own, [`AT_ONCE`] at a time,
/// and holds the report of each to what the fault must give (the module doc). Every finding that
/// is wrong is said, then the test fails.
fn seeded() {
    let system = System::here();
    let faults: Vec<&Fault> = FAULTS.iter().collect();
    let mut wrongs = Vec::new();
    for some in faults.chunks(AT_ONCE) {
        thread::scope(|scope| {
            let seeding: Vec<_> = some
                .iter()
                .map(|fault| scope.spawn(move || wrong(fault, system)))
                .collect();
            for (fault, seeded) in some.iter().zip(seeding) {
                match seeded.join() {
                    Ok(wrong) => wrongs.extend(wrong),
                    Err(_) => wrongs.push(format!("{}: its test panicked", fault.name)),
                }
            }
        });
    }
    assert!(wrongs.is_empty(), "{}", wrongs.join("\n"));
}

#[test]
fn each_seeded_fault_gives_its_finding_and_no_other_check_fails() {
    assert_eq!(FAULTS.len(), 20);
    let on = |id: Id| FAULTS.iter().filter(|fault| fault.check == id).count();
    assert_eq!(
        [
            on(Id::Binary),
            on(Id::Marks),
            on(Id::Home),
            on(Id::Database),
            on(Id::Bodies),
            on(Id::Daemon),
            on(Id::Harness),
            on(Id::Hooks),
            on(Id::Clock),
            on(Id::Proxy),
            on(Id::Trust),
        ],
        [3, 1, 2, 2, 2, 3, 1, 3, 1, 1, 1],
        "the faults of the ticket, by check"
    );
    seeded();
}
