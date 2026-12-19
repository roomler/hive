//! The tests of the node runner, each part in a file of its own. They live inside `src/nodes/`
//! because the folders `tests/` and `fixtures/` of the crate are another block's.
//!
//! The fixtures of the carrier's answers are in `src/nodes/fixtures/`, which the check of the
//! fixtures walks as it walks every folder of that name.
//!
//! No test reaches a real carrier or a real node: the fake carrier stands for the carrier, and runs
//! each command on this computer, in a world under a temporary home of the test.

mod carrier;
mod cells;
mod check;
mod files;
mod landscape;
mod probe;
mod release;
mod remote;
mod safety;
mod shell;

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use super::carrier::fake::{Planned, World};
use super::carrier::roomler::Roomler;
use super::shell::Shell;
use crate::runner::home::Home;

/// The root of the checkout.
pub(super) fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")),
            Path::to_path_buf,
        )
}

/// The folder of the fixtures of the carrier's answers.
pub(super) fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/nodes/fixtures/carrier")
}

/// The shell of the lines of a node of this computer's system.
pub(super) fn shell_here() -> Shell {
    if cfg!(windows) {
        Shell::PowerShell
    } else {
        Shell::Sh
    }
}

/// A device of the carrier's list, in Roomler's form, with an invented name.
pub(super) fn device(name: &str, online: bool) -> Value {
    json!({
        "kind": "agent",
        "id": format!("{:0>24}", name.bytes().map(|byte| format!("{byte:02x}")).collect::<String>()),
        "name": name,
        "os": "linux",
        "presence": if online { "online" } else { "offline" },
        "is_online": online,
        "tags": ["hive-test"],
        "reachable": online,
        "is_self": false,
    })
}

/// The longest limit of one command of the carrier of a test: Roomler's own.
pub(super) const LIMIT: Duration = Duration::from_secs(300);

/// A world of the fake carrier in a home of its own, and the carrier over it.
pub(super) fn world(word: &str, devices: &Value, faults: &[Planned]) -> (Home, World, Roomler) {
    let home = Home::new(word).expect("a home of the test");
    let world = World::make(&home.folder().join("world"), devices, faults).expect("a world");
    let carrier = world.carrier(LIMIT).expect("the fake carrier is built");
    (home, world, carrier)
}
