//! The file of the commands that act (`hive::daemon::once`), as the check of the daemon says it.

use std::fs::File;

use hive::daemon::once::{FILE, HALF};
use hive::doctor::report::{Id, State};

use super::seeded::{Clean, Put};

/// The check warns from half of the length on, and says nothing of a shorter file.
#[test]
fn a_record_of_commands_that_is_half_full_warns() {
    let clean = Clean::new(true, Put::Linked);
    let file = File::create(clean.home().join(FILE)).expect("the file");
    for (length, state) in [(HALF - 1, State::Pass), (HALF, State::Warn)] {
        file.set_len(length).expect("the length of the file");
        let checks = clean.report().checks;
        let daemon = checks.into_iter().find(|check| check.id == Id::Daemon);
        let daemon = daemon.expect("each check runs");
        assert_eq!(daemon.state, state, "{daemon:?}");
        assert_eq!(
            daemon.says.contains(FILE),
            state == State::Warn,
            "{daemon:?}"
        );
    }
}
