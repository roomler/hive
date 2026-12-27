//! The binary put in place while a hook runs the one that is installed: the hook of a harness
//! starts the installed program for each event, so an upgrade meets a program that runs.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use hive::daemon::sources;
use hive::setup::binary::{self, Placed};
use hive_testkit::runner::home::Home;

use crate::starts;

/// Starts the installed program as a hook does: the shim reads its input until it ends, so it runs
/// until the test closes that input.
fn hook(program: &Path, home: &Path) -> Child {
    let _starts = starts();
    Command::new(program)
        .args(["hook", "claude-code"])
        .env("HIVE_HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|error| panic!("{} starts: {error}", program.display()))
}

/// Ends a hook of the test: its input ends, and the shim ends with it.
fn end(mut hook: Child) {
    drop(hook.stdin.take());
    let ended = hook.wait().expect("the hook ends");
    assert!(ended.success(), "the shim never fails its harness: {ended}");
}

/// The folder of the binary of a test, with a copy of the binary of this build installed in it.
fn installed(test: &Home) -> std::path::PathBuf {
    let bin = test.folder().join("bin");
    fs::create_dir_all(&bin).expect("the folder of the binary is made");
    let target = bin.join(if cfg!(windows) { "hive.exe" } else { "hive" });
    let starts = starts();
    fs::copy(env!("CARGO_BIN_EXE_hive"), &target).expect("the binary is installed");
    drop(starts);
    target
}

#[test]
fn a_held_binary_is_moved_aside_and_removed_once_free() {
    let test = Home::new("setup-held").expect("a folder of the test");
    let target = installed(&test);
    let source = Path::new(env!("CARGO_BIN_EXE_hive"));
    let running = RefCell::new(Some(hook(&target, &test.folder().join("home"))));
    let paused = Cell::new(0_u32);
    // The pause between two tries of the removal ends the hook, as a hook ends on its own.
    // After that a scanner of the system may still hold a file for a moment.
    let pause = |by: Duration| {
        paused.set(paused.get() + 1);
        if let Some(running) = running.borrow_mut().take() {
            end(running);
        } else {
            sources::pause(by);
        }
    };
    let starts = starts();
    let placed = binary::place(source, &target, &pause).expect("the binary is placed");
    drop(starts);
    assert_eq!(placed, Placed::Replaced { left: None });
    if cfg!(windows) {
        assert!(
            paused.get() >= 1,
            "Windows refuses the removal of the old program while the hook runs it"
        );
    } else {
        assert_eq!(
            paused.get(),
            0,
            "the new file is moved onto the running one"
        );
        if let Some(running) = running.borrow_mut().take() {
            end(running);
        }
    }
    assert!(
        binary::leftovers(&target).is_empty(),
        "nothing is left beside it"
    );
    assert_eq!(
        fs::read(&target).expect("the program reads"),
        fs::read(source).expect("the source reads")
    );
}

#[test]
fn a_binary_held_past_every_try_is_left_and_said() {
    let test = Home::new("setup-held-long").expect("a folder of the test");
    let target = installed(&test);
    let source = Path::new(env!("CARGO_BIN_EXE_hive"));
    let running = hook(&target, &test.folder().join("home"));
    let starts = starts();
    // A scanner of the system may hold the new program for a moment, and nothing says when it lets go.
    let placed = binary::place(source, &target, &sources::pause).expect("the binary is placed");
    drop(starts);
    if cfg!(windows) {
        let old = binary::beside(&target, binary::OLD);
        assert_eq!(
            placed,
            Placed::Replaced {
                left: Some(old.clone())
            }
        );
        assert_eq!(binary::leftovers(&target), [old]);
    } else {
        assert_eq!(placed, Placed::Replaced { left: None });
    }
    end(running);
    binary::remove(&target, &|_| {}).expect("once free, the program and what is left go");
    assert!(!target.exists());
    assert!(binary::leftovers(&target).is_empty());
}
