//! `hive selftest`: a whole Hive set up on this node under a temporary prefix, checked as a person
//! would use it, and removed, with one report.
//!
//! The selftest is a mode of the release binary and nothing else: no script, no second program, no
//! network. It makes a prefix of its own under the root of this system ([`prefix`]), and in it a
//! home, a folder of the binary and a configuration folder of the harness. It runs the checks that
//! are asked ([`check`]) in their one order, each by starting this binary as a child process
//! ([`process`]) with the words that a person types.
//!
//! **No more rights than the user.** It asks for none: no `sudo`, no `runas`, no prompt of
//! elevation. It refuses to run as the superuser of macOS or Linux and as the system account of
//! Windows ([`identity`]), and it says in its report where it runs elevated on Windows.
//!
//! **Nothing outside its prefix.** Every file that it writes lies under its prefix, and every
//! child that it starts gets the home, the configuration folder of the harness and the temporary
//! folder of the prefix in its environment, and no variable of a real account.
//!
//! **It removes itself, also when it fails.** A selftest that was killed leaves its prefix with its
//! marker, and the next selftest under the same root sweeps it first ([`prefix::sweep`]).

pub mod check;
pub mod identity;
pub mod prefix;
pub mod process;

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::time::Duration;

use hive_core::place::System;

use self::identity::Identity;

pub use self::check::{Check, Checks};

/// The least and the most that `--within` takes. The least holds setup, whose bound is the
/// longest of a check but `hooks`, and the reserve: a shorter run could run no check at all.
pub const WITHIN_LEAST: Duration = Duration::from_secs(90);
/// See [`WITHIN_LEAST`].
pub const WITHIN_MOST: Duration = Duration::from_secs(3600);

/// What the selftest takes from the process that runs it, given whole so that a test gives another.
#[derive(Clone, Debug)]
pub struct Env {
    /// This binary, by its full path.
    pub program: PathBuf,
    /// The system it runs on.
    pub system: System,
    /// The variables of its environment.
    pub vars: BTreeMap<String, OsString>,
    /// Whom it runs as, or `None` where that does not read.
    pub identity: Option<Identity>,
}

impl Env {
    /// The environment of this process.
    pub fn of_this_process() -> std::io::Result<Self> {
        let system = System::here();
        Ok(Self {
            program: std::env::current_exe()?,
            system,
            vars: std::env::vars_os()
                .filter_map(|(name, value)| name.into_string().ok().map(|name| (name, value)))
                .collect(),
            identity: identity::of_this_process(system).ok(),
        })
    }

    /// A variable and the name under which it is set: on Windows a name in any case, as the
    /// system finds it.
    pub fn entry(&self, name: &str) -> Option<(&String, &OsString)> {
        self.vars.get_key_value(name).or_else(|| {
            if self.system == System::Windows {
                self.vars
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(name))
            } else {
                None
            }
        })
    }

    /// A variable that is set and not empty.
    pub fn var(&self, name: &str) -> Option<&OsStr> {
        self.entry(name)
            .map(|(_, value)| value.as_os_str())
            .filter(|value| !value.is_empty())
    }
}

/// The arithmetic of the times of the clock and the lengths of the standard library.
pub(crate) mod timing {
    use std::time::Duration;

    use hive_core::time::Timestamp;

    /// The time from `from` to `to`, or zero where `to` is not later: a clock that was set back
    /// gives a length of zero.
    pub fn between(from: Timestamp, to: Timestamp) -> Duration {
        to.since(from).map_or(Duration::ZERO, |length| {
            Duration::from_millis(length.as_millis())
        })
    }
}
