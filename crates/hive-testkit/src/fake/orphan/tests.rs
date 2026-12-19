use std::ffi::OsString;

use hive_adapter::HarnessVersion;
use hive_adapter::suite::StandIn;

use super::*;
use crate::fake::args::HOME;
use crate::fake::args::live::{Process, Scratch, the_program};
use crate::fake::claude::{self, Claude};
use crate::fake::engine::{Engine, Next, Surface, Surfaces};
use crate::fake::install::{Folder, Install};
use crate::fake::script::example::script;
use crate::fake::script::{Script, Step};

/// A session of one turn that starts an orphan, in a session of its own where `new_session`.
fn orphaned(new_session: bool) -> Script {
    script(vec![
        (0, Step::Start { resumed_from: None }),
        (0, Step::Orphan { new_session }),
        (
            0,
            Step::Prompt {
                text: "Run the build in the background.".into(),
                nobody: false,
            },
        ),
        (1000, Step::Stop),
        (2000, Step::End { exit: 0 }),
    ])
}

/// Plays `script` to its end in a process of the program, in an installed harness of the native
/// dialect, and gives the exit code of the process, its id, the ids of the orphans that it started,
/// and those orphans, which the test kills as it ends.
fn played(scratch: &Scratch, script: &Script) -> (i32, u32, Vec<u32>, Orphans) {
    let folder = Folder::new(scratch.path().join("harness"), the_program())
        .unwrap_or_else(|error| panic!("the installed harness of the test: {error}"));
    let version = HarnessVersion::from_reported("1.0.0")
        .unwrap_or_else(|error| panic!("1.0.0 is a version: {error:?}"));
    folder.install(Some(version));
    folder.script(script.clone());
    let installed = folder.installed().folder().to_owned();
    let vars: Vec<(&str, OsString)> = vec![(HOME, installed.as_os_str().to_owned())];
    let orphans = Orphans::of(&installed);
    let mut process = Process::start(&["--session-id", "coordinator"], &vars);
    let (_, code) = process.rest();
    let ids = orphans.ids().unwrap_or_else(|why| panic!("{why}"));
    (code, process.id(), ids, orphans)
}

/// The session and the process group of the process `id`, by the calls `getsid` and `getpgid`,
/// which Linux and macOS give alike. Not `ps`: Linux names the session `sid`, and the `ps` of
/// macOS has no keyword for it and prints nothing.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "getsid and getpgid, the calls of the system that read the session and the process group of a process, which the standard library does not give"
)]
fn session_and_group(id: u32) -> (u32, u32) {
    let pid = libc::pid_t::try_from(id).unwrap_or_else(|_| panic!("{id} is no id of a process"));
    let read = |name: &str, number: libc::pid_t| {
        u32::try_from(number).unwrap_or_else(|_| {
            panic!(
                "`{name}` gave no number of {id}: {}",
                std::io::Error::last_os_error()
            )
        })
    };
    // SAFETY: the call takes a number and reads the session of the process it names, and touches
    // no memory of this one.
    let session = read("getsid", unsafe { libc::getsid(pid) });
    // SAFETY: as above, for the process group.
    let group = read("getpgid", unsafe { libc::getpgid(pid) });
    (session, group)
}

#[test]
fn an_orphan_runs_on_after_the_session_that_started_it_has_ended() {
    let scratch = Scratch::new();
    let (code, session, orphans, _killed) = played(&scratch, &orphaned(false));
    assert_eq!(code, 0, "the session did not end as its script says");
    assert_eq!(
        runs(session),
        Ok(false),
        "the session that ended still runs: look at runs in crates/hive-testkit/src/fake/orphan.rs"
    );
    assert_eq!(
        orphans.len(),
        1,
        "the step started no orphan, or more than one: look at Session::place in crates/hive-testkit/src/fake/program.rs"
    );
    assert_eq!(
        runs(orphans[0]),
        Ok(true),
        "the orphan did not run on after its session: look at between and stay in crates/hive-testkit/src/fake/orphan.rs"
    );
    #[cfg(unix)]
    assert_ne!(
        session_and_group(orphans[0]).0,
        orphans[0],
        "an orphan without a session of its own leads one"
    );
}

#[test]
fn a_harness_whose_sessions_started_no_orphan_has_none() {
    let scratch = Scratch::new();
    assert_eq!(of(&scratch.path().join("nowhere")), Ok(Vec::new()));
}

#[cfg(target_os = "linux")]
#[test]
fn an_orphan_in_a_session_of_its_own_leads_that_session() {
    let scratch = Scratch::new();
    let (code, _, orphans, _killed) = played(&scratch, &orphaned(true));
    assert_eq!(code, 0, "the session did not end as its script says");
    let id = orphans[0];
    assert_eq!(
        runs(id),
        Ok(true),
        "the orphan did not run on after its session"
    );
    assert_eq!(
        session_and_group(id),
        (id, id),
        "the orphan did not call setsid: look at between in crates/hive-testkit/src/fake/orphan.rs"
    );
}

#[cfg(not(target_os = "linux"))]
#[test]
fn an_orphan_in_a_session_of_its_own_is_refused_off_linux() {
    let scratch = Scratch::new();
    let (code, _, orphans, _killed) = played(&scratch, &orphaned(true));
    assert_ne!(code, 0, "a step that calls setsid played off Linux");
    assert_eq!(orphans, Vec::<u32>::new());
}

#[test]
fn the_dialect_of_claude_code_writes_no_line_for_the_step() {
    let script = Script {
        harness: claude::HARNESS.into(),
        ..orphaned(false)
    };
    let mut engine = Engine::new(script, Box::new(Claude), Surfaces(Surface::ALL.to_vec()));
    let mut said = Vec::new();
    while let Some(step) = engine.next_step().cloned() {
        match engine.step() {
            Next::Say(emitted) => said.push((step, emitted.len())),
            Next::Wait(_) | Next::Done(_) => break,
        }
    }
    assert!(
        said.contains(&(Step::Orphan { new_session: false }, 0)),
        "the step was said on a surface, or not at all: {said:?}"
    );
}

#[test]
fn a_dropped_guard_kills_only_a_process_that_bears_the_mark_of_its_orphan() {
    let scratch = Scratch::new();
    let (code, _, _, killed) = played(&scratch, &orphaned(false));
    assert_eq!(code, 0, "the session did not end as its script says");
    let marks = marked(&killed.installed).unwrap_or_else(|why| panic!("{why}"));
    let [(id, written)] = marks.as_slice() else {
        panic!("the step started no orphan, or more than one: {marks:?}");
    };
    assert_eq!(
        mark(*id).as_ref(),
        Some(written),
        "the orphan does not bear the mark that it wrote, so a guard would not kill it: look at mark in crates/hive-testkit/src/fake/orphan.rs"
    );
    let folder = killed.installed.join(FOLDER);
    let files: Vec<PathBuf> = fs::read_dir(&folder)
        .unwrap_or_else(|error| panic!("{} could not be read: {error}", folder.display()))
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()
        .unwrap_or_else(|error| panic!("{} could not be read: {error}", folder.display()));
    let [file] = files.as_slice() else {
        panic!("the orphans have more than one file: {files:?}");
    };
    // The id as another process bears it, as where the orphan ended and the system gave its id
    // to another process: a guard lets that process be.
    fs::write(file, format!("{id}\nanother process\n"))
        .unwrap_or_else(|error| panic!("{} could not be written: {error}", file.display()));
    drop(Orphans::of(&killed.installed));
    assert_eq!(
        runs(*id),
        Ok(true),
        "a guard killed a process that does not bear the mark of the orphan: look at Drop for Orphans in crates/hive-testkit/src/fake/orphan.rs"
    );
    fs::write(file, format!("{id}\n{written}\n"))
        .unwrap_or_else(|error| panic!("{} could not be written: {error}", file.display()));
}

#[cfg(windows)]
#[test]
fn a_handle_withheld_gets_back_the_inheritance_that_it_had_and_no_other() {
    use std::os::windows::io::AsRawHandle as _;

    let scratch = Scratch::new();
    let create = |name: &str| {
        fs::File::create(scratch.path().join(name))
            .unwrap_or_else(|error| panic!("the file {name} of the test: {error}"))
    };
    let (inherited, kept) = (create("inherited"), create("kept"));
    let handles = [inherited.as_raw_handle(), kept.as_raw_handle()];
    // The standard library opens a file that no child inherits: the first is made inheritable.
    restore(&handles[..1], &[true]);
    let before = withhold(&handles);
    assert_eq!(before, [true, false]);
    assert_eq!(
        withhold(&handles),
        [false, false],
        "a withheld handle is still inherited"
    );
    restore(&handles, &before);
    assert_eq!(
        withhold(&handles),
        [true, false],
        "the handles did not get back the inheritance that they had: look at restore in crates/hive-testkit/src/fake/orphan.rs"
    );
}
