//! What names a kind of event: its stored name and its version.

use core::fmt;
use core::num::NonZeroU32;

use serde::{Deserialize, Serialize};

use super::EventError;

/// The stored name of a kind of event: its family and its kind, as the docs name them, joined by a
/// dot, such as `run.started` or `model_request.fell_back`.
///
/// Each part is 1 or more of `a` to `z`, `0` to `9` and `_`, with a letter first, and the whole is
/// at most 64 characters. A name that this build does not know is kept as it came, so the rule is
/// the rule of every name a later build may write. Serialised as the text.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct KindName(String);

impl KindName {
    /// The longest name, in characters.
    pub const MAX_LEN: usize = 64;

    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for KindName {
    type Error = EventError;

    fn try_from(text: String) -> Result<Self, EventError> {
        let part = |part: &str| {
            part.starts_with(|c: char| c.is_ascii_lowercase())
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        };
        let fits = text.len() <= Self::MAX_LEN
            && text
                .split_once('.')
                .is_some_and(|(family, kind)| part(family) && part(kind));
        if fits {
            Ok(Self(text))
        } else {
            Err(EventError::KindName)
        }
    }
}

impl From<KindName> for String {
    fn from(name: KindName) -> Self {
        name.0
    }
}

impl fmt::Display for KindName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The version of a kind: a whole number from 1. A kind's data never changes in place. A change
/// is a new version, read beside the old ones, and the old versions are brought up to the new one
/// when they are read (an upcast).
///
/// Serialised as the number.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct Version(NonZeroU32);

impl Version {
    /// The first version of every kind.
    pub const FIRST: Self = Self(NonZeroU32::MIN);

    /// The version with this number, or `None` for zero.
    pub const fn new(number: u32) -> Option<Self> {
        match NonZeroU32::new(number) {
            Some(number) => Some(Self(number)),
            None => None,
        }
    }

    /// The number: 1 for the first version.
    pub const fn get(self) -> u32 {
        self.0.get()
    }
}

impl TryFrom<u32> for Version {
    type Error = EventError;

    fn try_from(number: u32) -> Result<Self, EventError> {
        Self::new(number).ok_or(EventError::VersionZero)
    }
}

impl From<Version> for u32 {
    fn from(version: Version) -> Self {
        version.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_named_family_dot_kind() {
        for name in ["run.started", "model_request.fell_back", "a.b", "x9.y_2"] {
            let read: KindName = serde_json::from_str(&format!(r#""{name}""#)).unwrap();
            assert_eq!(read.as_str(), name);
            assert_eq!(
                serde_json::to_string(&read).unwrap(),
                format!(r#""{name}""#)
            );
        }
        let long = format!("{}.{}", "a".repeat(32), "b".repeat(31));
        assert!(KindName::try_from(long.clone()).is_ok());
        for name in [
            "",
            "run",
            "run.",
            ".started",
            "Run.started",
            "run.started.x",
            "1run.x",
            "run._x",
            "run.st-arted",
            "run started",
            &format!("{long}b"),
        ] {
            assert_eq!(
                KindName::try_from(name.to_owned()),
                Err(EventError::KindName),
                "{name}"
            );
        }
    }

    #[test]
    fn a_version_is_a_whole_number_from_one() {
        assert_eq!(serde_json::to_string(&Version::FIRST).unwrap(), "1");
        assert_eq!(serde_json::from_str::<Version>("3").unwrap().get(), 3);
        assert_eq!(Version::new(0), None);
        for text in ["0", "-1", "1.0", "\"1\""] {
            assert!(serde_json::from_str::<Version>(text).is_err(), "{text}");
        }
    }
}
