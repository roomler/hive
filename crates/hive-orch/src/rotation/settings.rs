//! The settings of rotation: the file `rotation.toml` in the home of the installation, which the
//! person writes. Policy rotates nothing until the file switches it on. What a person asks for by
//! hand and a return to a session that ended need no switch, and read the bound of a large context
//! from the same file.
//!
//! A file that does not read says why and leaves policy off; it never stops the daemon.
//!
//! ```toml
//! large = 100000        # the tokens from which a context is large, 50000 or more while policy is on
//!
//! [policy]
//! on = true
//! context = "60%"       # of the window of the model
//! ```
//!
//! When an account is close to its limit stands with the accounts (`rotate_at` in the accounts
//! file), and how long a session stands idle before its handoff with the jobs (`jobs.toml`).

use core::fmt;

use hive_core::account::Share;
use serde::Deserialize;

use super::decide::LARGE;

/// The name of the file in the home.
pub const FILE: &str = "rotation.toml";

/// The least tokens of a large context while policy is on. A session starts with some tens of thousands of
/// tokens and its handoff, so with a lower bound the next one would be due as soon as it rests.
pub const LEAST: u64 = 50_000;

/// The share of the window from which a session rotates, in percent, where the file names none.
pub const CONTEXT: u32 = 60;

/// The settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// The tokens from which a context is large.
    pub large: u64,
    /// Whether policy rotates sessions by itself.
    pub on: bool,
    /// The share of the window of the model from which a session rotates.
    pub context: Share,
}

impl Default for Settings {
    /// Those of a home without the file.
    fn default() -> Self {
        Self {
            large: LARGE,
            on: false,
            context: percent(CONTEXT),
        }
    }
}

/// The file as it is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    large: Option<u64>,
    #[serde(default)]
    policy: Policy,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    #[serde(default)]
    on: bool,
    context: Option<String>,
}

/// Why the file does not read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Unread {
    /// It is no TOML of these settings.
    Text(String),
    /// A share that is no whole percent from 1 to 100.
    Share(String),
    /// A bound of no tokens, which would make each context a large one.
    NoTokens,
    /// A bound below [`LEAST`] while policy is on.
    Few(u64),
}

impl fmt::Display for Unread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(error) => write!(f, "{FILE} does not read: {error}")?,
            Self::Share(text) => write!(
                f,
                "{FILE} gives the share {text:?}, which is no whole percent from \"1%\" to \"100%\""
            )?,
            Self::NoTokens => write!(
                f,
                "{FILE} gives 0 tokens for a large context, where 1 is the least"
            )?,
            Self::Few(large) => write!(
                f,
                "{FILE} gives {large} tokens for a large context while policy is on, where {LEAST} is the least: a session starts with some tens of thousands, so the next one would rotate again at once"
            )?,
        }
        f.write_str(". No session rotates by policy until it reads")
    }
}

impl std::error::Error for Unread {}

impl Settings {
    /// The settings of a text of the file.
    pub fn read(text: &str) -> Result<Self, Unread> {
        let written: Written =
            toml::from_str(text).map_err(|error| Unread::Text(error.message().to_owned()))?;
        if written.large == Some(0) {
            return Err(Unread::NoTokens);
        }
        if let Some(large) = written
            .large
            .filter(|large| written.policy.on && *large < LEAST)
        {
            return Err(Unread::Few(large));
        }
        let otherwise = Self::default();
        Ok(Self {
            large: written.large.unwrap_or(otherwise.large),
            on: written.policy.on,
            context: match written.policy.context {
                Some(text) => share(&text).ok_or(Unread::Share(text))?,
                None => otherwise.context,
            },
        })
    }

    /// The settings of a home: those of a home without the file where it has none, and the same
    /// with why where its file does not read.
    pub fn of_home(text: Option<&str>) -> (Self, Option<Unread>) {
        match text.map(Self::read) {
            None => (Self::default(), None),
            Some(Ok(settings)) => (settings, None),
            Some(Err(unread)) => (Self::default(), Some(unread)),
        }
    }
}

/// A whole percent from 1 to 100, written as `60%`.
fn share(text: &str) -> Option<Share> {
    let number = text.strip_suffix('%')?;
    let digits = !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit());
    let number: u32 = digits.then(|| number.parse().ok())??;
    (1..=100).contains(&number).then(|| percent(number))
}

/// The share of a number of percent.
fn percent(number: u32) -> Share {
    Share::at_most_whole(u64::from(number) * 10_000)
}

#[cfg(test)]
mod tests;
