//! The key of an account that pays by one, on its way to the harness of one session.
//!
//! The control of Claude Code asks how the session signs in first, and for the key last, right before the process
//! starts ([`Logins::key`]). It knows the launch and no more. The vault is asked with the run and the agent of the
//! session as well, which the part holds, and every use of a secret is an event. So the part stands between the two
//! ([`Signs`]): it asks [`Profiles::key`] with the whole tree of the session, and keeps what the use says in the log.
//!
//! - **The record comes first.** [`Profiles::key`] is handed the way to the log and no writer of its own. What it says
//!   there is kept once that call returns, and only then does the key leave the vault. Where the log takes nothing
//!   no key is given, and the session does not begin.
//! - **A start that fails after it** leaves the record as it is, since the key did leave the vault. The end of the
//!   session beside it says that it never began.
//! - **Nothing of a key stands in an error.** What is said of one that was not given goes into the log of the daemon
//!   and names the handle at most.

use std::io;
use std::sync::Arc;

use hive_adapter::Launch;
use hive_claude::launch::control::Logins;
use hive_claude::launch::env::{KeyValue, Login};
use hive_core::event::Event;
use hive_core::id::{AgentId, RunId, SessionId};
use hive_core::placement::AccountRef;
use hive_store::contract::StoreError;

use super::commands::{LaunchSeams, Profiles, written};
use crate::daemon::served::Write;

/// A launch whose account pays by a key, with what names its session in the log.
#[derive(Clone, Copy, Debug)]
pub struct KeyOf<'a> {
    /// The launch, whose placement names the account.
    pub launch: &'a Launch,
    /// The run of the session.
    pub run: RunId,
    /// The agent of the session.
    pub agent: AgentId,
}

/// Keeps events in the log, and returns once they are kept.
pub type Records<'a> = dyn Fn(&[Event]) -> io::Result<()> + 'a;

/// The run and the agent of a session that the part holds.
type Stands = dyn Fn(SessionId) -> Option<(RunId, AgentId)> + Send + Sync;

/// The seam of the logins as the control asks it: that of the daemon, and the keys of its accounts with what the part
/// knows.
pub(super) struct Signs {
    logins: Option<Arc<dyn Logins>>,
    profiles: Option<Arc<dyn Profiles>>,
    stands: Box<Stands>,
    writer: Arc<dyn Write>,
}

impl Signs {
    /// Over the seams of the daemon, with the log of `writer`. `stands` names the run and the agent of a session.
    pub(super) fn over(
        seams: &LaunchSeams,
        writer: Arc<dyn Write>,
        stands: impl Fn(SessionId) -> Option<(RunId, AgentId)> + Send + Sync + 'static,
    ) -> Self {
        Self {
            logins: seams.logins.clone(),
            profiles: seams.profile.clone(),
            stands: Box::new(stands),
            writer,
        }
    }

    fn records(&self, events: &[Event]) -> io::Result<()> {
        let texts = events.iter().map(written);
        let texts = texts.collect::<Result<Vec<_>, StoreError>>();
        let texts = texts.map_err(io::Error::other)?;
        let written = self.writer.write(Box::new(move |writing| {
            writing.writer().append(texts).map(|_| ())
        }));
        written.map_err(|error| {
            io::Error::other(format!(
                "the log did not take the record of its use: {error}"
            ))
        })
    }
}

impl Logins for Signs {
    fn login(&self, account: Option<&AccountRef>) -> io::Result<Login> {
        // A launch never reaches it, since the commands refuse one while a seam is missing ([`super::commands`]).
        let logins = self.logins.as_ref();
        let logins = logins.ok_or_else(|| io::Error::other("the daemon is given no logins"))?;
        logins.login(account)
    }

    fn key(&self, launch: &Launch) -> io::Result<KeyValue> {
        let no = |why: &str| io::Error::other(format!("the session gets no API key: {why}"));
        // As with the logins, a launch never reaches it.
        let Some(profiles) = &self.profiles else {
            return Err(no("the daemon is given no accounts"));
        };
        let Some((run, agent)) = (self.stands)(launch.session) else {
            return Err(no("Hive holds the session no more"));
        };
        let of = KeyOf { launch, run, agent };
        profiles.key(of, &|events| self.records(events))
    }
}
