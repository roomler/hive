//! The codes that a command of `hive` ends with, one table for every command, those of other blocks
//! included, so that a script branches on one meaning.
//!
//! | Code | Name | A command ends with it where |
//! |---|---|---|
//! | 0 | done | it did what it was asked, and a check that it runs holds |
//! | 1 | failed | it could not, for a reason that no other code names: the daemon refused, the daemon took the request and did not answer within its wait, an answer did not read, a file did not write, the `api.json` of the home is not the user's own, or a check that it runs does not hold |
//! | 2 | words | its words are wrong: no command, an unknown command or word, a value that does not read, two words that clash, or a word that names nothing on this machine, as a folder or a project |
//! | 3 | no daemon | no daemon of the home answers: no `api.json`, nothing at its port, a server there that is not the daemon of the home, or a daemon that the lock of the home says runs and that opened no port within the wait |
//! | 4 | not there | the daemon does not have what an id names: a run, a session, an event, a cursor of another store |
//! | 5 | version | the daemon speaks another major version of the API, does not serve the resource yet, or gave an answer of a later revision that this build does not read |
//!
//! The shims that a harness runs, `hive hook` and `hive statusline`, are the one exception: they
//! end with 0 whatever happens, since a harness reads their code as an answer about its own work.
//!
//! The same table stands in `docs/architecture.md`, section 7, and a test holds the two equal.

use std::process::ExitCode;

use hive_api::contract::error::ErrorCode;

/// The code that a command ends with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Code {
    /// It did what it was asked, and a check that it runs holds.
    Done = 0,
    /// It could not, for a reason that no other code names.
    Failed = 1,
    /// Its words are wrong.
    Words = 2,
    /// No daemon of the home answers.
    NoDaemon = 3,
    /// The daemon does not have what an id names.
    NotThere = 4,
    /// The daemon and this build do not speak one revision of the API.
    Version = 5,
}

impl Code {
    /// Every code, in the order of their numbers.
    pub const ALL: [Self; 6] = [
        Self::Done,
        Self::Failed,
        Self::Words,
        Self::NoDaemon,
        Self::NotThere,
        Self::Version,
    ];

    /// Its number.
    pub fn number(self) -> u8 {
        self as u8
    }

    /// Its name in the table of the docs.
    pub fn name(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Words => "words",
            Self::NoDaemon => "no daemon",
            Self::NotThere => "not there",
            Self::Version => "version",
        }
    }

    /// The code of a refusal of the API, by its error code: a parameter that does not read is the
    /// words, a thing that is not found or a cursor of another store is not there, a resource that
    /// the daemon does not serve is a version, and everything else failed.
    pub fn of(error: ErrorCode) -> Self {
        match error {
            ErrorCode::BadParameter | ErrorCode::CursorMalformed => Self::Words,
            ErrorCode::NotFound | ErrorCode::CursorUnknown => Self::NotThere,
            ErrorCode::NotBuilt => Self::Version,
            _ => Self::Failed,
        }
    }
}

impl From<Code> for ExitCode {
    fn from(code: Code) -> Self {
        Self::from(code.number())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_codes_are_numbered_from_zero_in_their_order() {
        for (number, code) in Code::ALL.iter().enumerate() {
            assert_eq!(usize::from(code.number()), number, "{code:?}");
        }
    }

    #[test]
    fn every_refusal_of_the_api_has_one_code() {
        for error in ErrorCode::ALL {
            let code = Code::of(error);
            assert_ne!(code, Code::Done, "{error:?} is a refusal");
            assert_ne!(code, Code::NoDaemon, "{error:?} came from a daemon");
        }
    }
}
