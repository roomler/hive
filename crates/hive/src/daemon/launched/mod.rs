//! The part of the daemon that holds the sessions Hive launched (block B32, step 6).
//!
//! Each launched session runs under a keeper of its own: a process that the daemon starts
//! detached, which holds the harness and every process that the harness starts, so that a restart
//! of the daemon never ends a session and a stop leaves no process of it behind.
//!
//! - [`tree`]: the tree of a session's processes, and its end on the three systems.
//! - [`start`]: the start of the harness, with an environment that is built in one piece and
//!   overwritten after it, since it may hold a value of the vault.
//! - [`keeper`]: the keeper of one session, which the program runs in its mode `keep`: it holds
//!   the harness in its tree, keeps the stream, and answers the daemon on the loopback address.
//! - [`spawn`]: the daemon's spawn of the processes of launched sessions, each in a keeper of its
//!   own, which the control of Claude Code starts, steers, ends and takes up again.
//! - [`claim`]: who begins a start, its keeper or the next start of the daemon.
//! - [`part`]: the part `launched`, which holds the sessions that the daemon launched across its
//!   restarts, takes each up again at its start, and does what their commands ask.
//! - [`said`]: the launches that the person said yes to, with the print of what their folder and their profile
//!   bring.
//! - [`keys`]: the key of an account that pays by one, which a launch asks for last, with the record of its use.
//! - [`seeking`]: hands what the vault guards to the keepers of the sessions that run, as it changes.
//! - [`unstarted`]: settles the end of a session that never started, and of the run that its launch opened.
//! - [`ending`]: when an end stands that Hive writes for a process of its own.
//! - [`conversation`]: where the harness keeps the conversation of each session, so that the daemon follows it.
//! - [`acts`]: the acts of the part toward a session that hang on the setting steer, each under what the daemon gives
//!   for it.
//! - [`commands`]: the commands of the sessions, launch, prompt, interrupt and stop, answered over
//!   what the part holds, and the seams through which a launch goes.

pub mod acts;
mod claim;
#[cfg(test)]
pub(crate) mod closed;
pub mod commands;
pub mod conversation;
mod ending;
pub mod keeper;
pub mod keys;
pub mod part;
pub mod said;
pub mod seeking;
pub mod spawn;
pub mod start;
pub mod tree;
pub(crate) mod unstarted;

/// Where a text in JSON does not read, as words: its line and its column. The error's own words can
/// quote a value of the text, as a prompt, a token or a variable, and what is said of it stands in
/// the daemon's log.
fn unread(error: &serde_json::Error) -> String {
    format!("line {}, column {}", error.line(), error.column())
}

/// The error of a text in JSON that does not read, in the words of [`unread`].
fn unread_error(error: &serde_json::Error) -> std::io::Error {
    std::io::Error::other(format!("a text in JSON does not read at {}", unread(error)))
}

#[cfg(test)]
mod tests {
    use hive_testkit::runner::home::Home;

    use hive_claude::launch::brings::brings;
    use hive_claude::launch::profile::Settings;

    use super::closed;

    /// What the folders of a test bring ends at its own: the agent above them is not found, and is found once
    /// they are no checkout of their own any more.
    #[test]
    fn a_test_looks_for_nothing_above_its_own_folders() {
        let home = Home::new("closed").expect("a home of the test");
        let [profile, work] = ["profile", "work"].map(|name| home.folder().join(name));
        let shop = work.join("shop");
        for made in [&profile, &shop] {
            std::fs::create_dir_all(made).expect("a folder of the test");
        }
        closed::above(&work);
        let found = || {
            let brings = brings(&profile, &shop, &Settings::default(), None);
            assert_eq!(brings.unread().count(), 0);
            Vec::from_iter(brings.found().iter().map(|one| one.place.clone()))
        };
        assert_eq!(found(), Vec::<String>::new());
        std::fs::remove_dir(work.join(".git")).expect("it is a checkout no more");
        let found = found();
        assert!(
            found.iter().any(|place| place.contains("above.md")),
            "{found:?}"
        );
    }

    #[test]
    fn an_error_of_a_text_quotes_no_value_of_it() {
        let error = serde_json::from_str::<Vec<u8>>("[1,\n \"damson\"]").expect_err("no bytes");
        assert!(error.to_string().contains("damson"), "{error}");
        assert_eq!(super::unread(&error), "line 2, column 9");
        assert!(!super::unread_error(&error).to_string().contains("damson"));
    }
}
