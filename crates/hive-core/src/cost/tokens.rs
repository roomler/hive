//! Tokens by class.

use serde::{Deserialize, Serialize};

use super::{CostError, MAX_EXACT};
use crate::check::checked_by;
use crate::time::Duration;

/// How long an entry written to the prompt cache lives after its last use, such as five minutes
/// or an hour. It is a duration and not a name from a closed list, so that a lifetime a provider
/// adds later is one more value. Never zero. Serialised as whole milliseconds, `300000`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(try_from = "Duration", into = "Duration")]
pub struct CacheLifetime(Duration);

impl CacheLifetime {
    /// The lifetime, or [`CostError::NoLifetime`] for no time at all.
    pub fn new(duration: Duration) -> Result<Self, CostError> {
        if duration == Duration::ZERO {
            Err(CostError::NoLifetime)
        } else {
            Ok(Self(duration))
        }
    }

    /// The lifetime as a duration.
    pub const fn duration(self) -> Duration {
        self.0
    }
}

impl TryFrom<Duration> for CacheLifetime {
    type Error = CostError;

    fn try_from(duration: Duration) -> Result<Self, CostError> {
        Self::new(duration)
    }
}

impl From<CacheLifetime> for Duration {
    fn from(lifetime: CacheLifetime) -> Self {
        lifetime.0
    }
}

/// A class of tokens, each with a price of its own: input, output, cache read, and cache write by
/// lifetime (`docs/concepts/model-and-effort.md`). Output includes thinking. A leaf type.
///
/// Serialised with its kind: `{"kind":"input"}`, `{"kind":"output"}`, `{"kind":"cache_read"}` or
/// `{"kind":"cache_write","lifetime":300000}`. A kind without fields is an empty struct variant,
/// so that it refuses an unknown field as the others do.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TokenClass {
    /// Fresh input, read neither from the cache nor written to it.
    Input {},
    /// Output, thinking included.
    Output {},
    /// Input read from the prompt cache.
    CacheRead {},
    /// Input written to the prompt cache, priced by the lifetime it was written with.
    CacheWrite {
        /// The lifetime of the entry.
        lifetime: CacheLifetime,
    },
}

checked_by! {
    /// The tokens of one request, by class. A leaf type.
    ///
    /// A cost is computed for one request, because a price can depend on the length of the prompt
    /// of that request, so a count is priced as one request's. Counts may be summed for display,
    /// and the cost of a run is the sum of the costs of its requests, never the cost of the sum of
    /// their counts.
    ///
    /// Each count is at most [`MAX_EXACT`]. Writes to the cache are listed by lifetime, the
    /// shortest first, one entry per lifetime and none of zero tokens, so that one count has one
    /// spelling. Serialised as
    /// `{"input":12,"output":3400,"cache_read":171000,"cache_write":[{"lifetime":300000,"tokens":2200}]}`.
    TokenCounts(TokenCountFields) = "TokenCountFields", CostError
}

/// The fields of a count of tokens, as they are written. [`TokenCounts::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenCountFields {
    /// Fresh input.
    pub input: u64,
    /// Output, thinking included.
    pub output: u64,
    /// Input read from the cache.
    pub cache_read: u64,
    /// Input written to the cache, by lifetime.
    pub cache_write: Vec<CacheWrite>,
}

/// The tokens written to the cache with one lifetime.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CacheWrite {
    /// The lifetime they were written with.
    pub lifetime: CacheLifetime,
    /// How many.
    pub tokens: u64,
}

impl TokenCountFields {
    /// The rules of a count: every count fits, and the writes have one spelling.
    fn check(&self) -> Result<(), CostError> {
        let counts = [self.input, self.output, self.cache_read];
        let writes = self.cache_write.iter().map(|write| write.tokens);
        if counts.into_iter().chain(writes).any(|n| n > MAX_EXACT) {
            return Err(CostError::TooLarge);
        }
        let ascending = self
            .cache_write
            .windows(2)
            .all(|pair| pair[0].lifetime < pair[1].lifetime);
        if !ascending || self.cache_write.iter().any(|write| write.tokens == 0) {
            return Err(CostError::CacheWrites);
        }
        Ok(())
    }
}

impl TokenCounts {
    /// Every class with its count: input, output and cache read, then the cache writes by lifetime.
    pub fn by_class(&self) -> impl Iterator<Item = (TokenClass, u64)> + '_ {
        let plain = [
            (TokenClass::Input {}, self.input),
            (TokenClass::Output {}, self.output),
            (TokenClass::CacheRead {}, self.cache_read),
        ];
        let writes = self.cache_write.iter().map(|write| {
            let class = TokenClass::CacheWrite {
                lifetime: write.lifetime,
            };
            (class, write.tokens)
        });
        plain.into_iter().chain(writes)
    }

    /// The length of the prompt of the request: its input tokens of every class, the fresh input,
    /// the cache read and every cache write. A price that changes with the length of the prompt
    /// is chosen by it. It is the exact sum, so no count of writes makes it overflow.
    pub fn prompt(&self) -> u128 {
        let writes = self
            .cache_write
            .iter()
            .map(|write| u128::from(write.tokens));
        u128::from(self.input) + u128::from(self.cache_read) + writes.sum::<u128>()
    }

    /// The sum of two counts, class by class, or [`CostError::TooLarge`] past [`MAX_EXACT`]. A sum
    /// is for display: it is not priced, as the type says.
    pub fn checked_add(&self, other: &Self) -> Result<Self, CostError> {
        let add = |a: u64, b: u64| a.checked_add(b).ok_or(CostError::TooLarge);
        let mut writes = self.cache_write.clone();
        for write in &other.cache_write {
            match writes.binary_search_by_key(&write.lifetime, |w| w.lifetime) {
                Ok(at) => writes[at].tokens = add(writes[at].tokens, write.tokens)?,
                Err(at) => writes.insert(at, *write),
            }
        }
        Self::new(TokenCountFields {
            input: add(self.input, other.input)?,
            output: add(self.output, other.output)?,
            cache_read: add(self.cache_read, other.cache_read)?,
            cache_write: writes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{
        any_token_count_fields, assert_covers, config, kinds_without_fields, token_class,
        token_counts,
    };
    use proptest::prelude::*;

    fn read(json: &str) -> Result<TokenCounts, serde_json::Error> {
        serde_json::from_str(json)
    }

    #[test]
    fn a_class_of_tokens_is_written_with_its_kind() {
        let hour = CacheLifetime::new(Duration::from_millis(3_600_000).unwrap()).unwrap();
        let classes = [
            TokenClass::Input {},
            TokenClass::Output {},
            TokenClass::CacheRead {},
            TokenClass::CacheWrite { lifetime: hour },
        ];
        assert_eq!(
            serde_json::to_string(&classes).unwrap(),
            r#"[{"kind":"input"},{"kind":"output"},{"kind":"cache_read"},{"kind":"cache_write","lifetime":3600000}]"#
        );
        for text in [
            r#"{"kind":"cache_write","lifetime":0}"#,
            r#"{"kind":"cache_write"}"#,
            r#"{"kind":"cache_write_1h"}"#,
        ] {
            assert!(serde_json::from_str::<TokenClass>(text).is_err(), "{text}");
        }
        assert_eq!(
            kinds_without_fields::<TokenClass>(),
            ["cache_read", "input", "output"].into()
        );
        assert_covers(token_class());
    }

    #[test]
    fn a_count_of_tokens_has_one_spelling() {
        let json = r#"{"input":12,"output":3400,"cache_read":171000,"cache_write":[{"lifetime":300000,"tokens":2200},{"lifetime":3600000,"tokens":1}]}"#;
        let counts = read(json).unwrap();
        assert_eq!(serde_json::to_string(&counts).unwrap(), json);
        assert_eq!(counts.by_class().count(), 5);
        // The prompt is every input class: 12 fresh, 171,000 read and 2,201 written.
        assert_eq!(counts.prompt(), 173_213);
        let plain = r#"{"input":0,"output":0,"cache_read":0,"cache_write":[]}"#;
        assert_eq!(read(plain).unwrap().by_class().count(), 3);
        let swapped = r#"[{"lifetime":3600000,"tokens":1},{"lifetime":300000,"tokens":1}]"#;
        for broken in [
            json.replace("300000", "3600000"),
            json.replace(r#""tokens":1}"#, r#""tokens":0}"#),
            plain.replace("[]", swapped),
            plain.replace(r#""input":0"#, r#""input":9007199254740992"#),
            plain.replace(r#","cache_write":[]"#, ""),
        ] {
            assert!(read(&broken).is_err(), "{broken}");
        }
    }

    #[test]
    fn counts_add_class_by_class() {
        let a = r#"{"input":1,"output":0,"cache_read":0,"cache_write":[{"lifetime":300000,"tokens":2}]}"#;
        let b = r#"{"input":0,"output":3,"cache_read":4,"cache_write":[{"lifetime":60000,"tokens":9},{"lifetime":300000,"tokens":5}]}"#;
        let sum = r#"{"input":1,"output":3,"cache_read":4,"cache_write":[{"lifetime":60000,"tokens":9},{"lifetime":300000,"tokens":7}]}"#;
        let a = read(a).unwrap();
        assert_eq!(a.checked_add(&read(b).unwrap()), Ok(read(sum).unwrap()));
        let full = r#"{"input":9007199254740991,"output":0,"cache_read":0,"cache_write":[]}"#;
        assert_eq!(
            read(full).unwrap().checked_add(&a),
            Err(CostError::TooLarge)
        );
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn reading_a_count_keeps_its_rules(fields in any_token_count_fields()) {
            let read = read(&serde_json::to_string(&fields).unwrap());
            match TokenCounts::new(fields) {
                Ok(counts) => prop_assert_eq!(read.unwrap(), counts),
                Err(_) => prop_assert!(read.is_err()),
            }
        }

        #[test]
        fn counts_add_in_any_order(a in token_counts(), b in token_counts()) {
            let sum = a.checked_add(&b).unwrap();
            prop_assert_eq!(&sum, &b.checked_add(&a).unwrap());
            let total = |counts: &TokenCounts| counts.by_class().map(|(_, n)| n).sum::<u64>();
            prop_assert_eq!(total(&sum), total(&a) + total(&b));
            prop_assert_eq!(sum.prompt(), a.prompt() + b.prompt());
            prop_assert_eq!(u128::from(total(&a)), a.prompt() + u128::from(a.output));
        }
    }
}
