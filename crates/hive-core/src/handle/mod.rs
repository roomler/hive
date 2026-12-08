//! References to secrets: a handle, and the name of a pattern of the sanitizer.
//!
//! A text that Hive stores or sends carries a handle in place of a secret's value
//! (`docs/concepts/vault.md`). Where no handle covers a value that the sanitizer found, the name of
//! the pattern that found it is the only fact there is. Neither of them can hold the value. A
//! needs-you item of the kind secret, a need of a plan and, later, an API account name a secret
//! this way.

use core::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::id::ProjectId;
use crate::name::define_name;

/// A reference to a secret that a text carries in place of the value, such as
/// `vault:client/reports-db`. It names the secret and never holds it. A leaf type.
///
/// `vault:` and one or more names joined by `/`, each name as the name types spell them, 256
/// characters at most in all. Serialised as the text.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "handle_schema")]
pub struct Handle(String);

impl Handle {
    /// The longest handle, in characters.
    pub const MAX_LEN: usize = 256;

    /// The handle as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Handle {
    type Error = HandleError;

    fn try_from(text: String) -> Result<Self, HandleError> {
        let path = text.strip_prefix("vault:").ok_or(HandleError)?;
        let names = path.split('/').all(|name| crate::name::check(name).is_ok());
        if names && text.len() <= Self::MAX_LEN {
            Ok(Self(text))
        } else {
            Err(HandleError)
        }
    }
}

impl From<Handle> for String {
    fn from(handle: Handle) -> Self {
        handle.0
    }
}

/// The schema of a handle: `vault:` and names joined by `/`, 256 characters at most in all.
fn handle_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    use crate::name::{NAME_PATTERN, RESERVED_PATTERN};
    crate::schema::text_except(
        &format!("^vault:{NAME_PATTERN}(?:/{NAME_PATTERN})*$"),
        &format!("(?:^vault:|/){RESERVED_PATTERN}(?:/|$)"),
        7,
        Handle::MAX_LEN,
    )
}

define_name! {
    /// The name of a pattern of the sanitizer, such as `aws-access-key`, by which it found a
    /// secret's value. It is unique within the project whose files add the pattern, and among the
    /// installation's own patterns, the ones that ship with Hive among them, so a reference by a
    /// pattern names that project beside it, or none for one of the installation's own
    /// ([`SecretRef`]).
    PatternName
}

/// How a secret is named where its value must never be: by its handle, or by the pattern that
/// found the value where no handle covers it. A leaf type.
///
/// A pattern is named with the project whose files add it, or none for one of the installation's
/// own, the ones that ship with Hive among them, as an actor that is a rule is
/// ([`Actor`](crate::actor::Actor)): a project adds patterns to those of its ancestors, so the
/// patterns of several projects of one line of the tree are in force together
/// (`docs/concepts/sanitizer.md`).
///
/// Serialised with its kind: `{"kind":"handle","handle":"vault:client/reports-db"}` or
/// `{"kind":"pattern","pattern":"aws-access-key","project":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SecretRef {
    /// The handle of the secret.
    Handle {
        /// The handle.
        handle: Handle,
    },
    /// The pattern that found a value no handle covers.
    Pattern {
        /// The pattern.
        pattern: PatternName,
        /// The project whose files add the pattern, or `None` for a pattern of the installation's
        /// own, such as one that ships with Hive. It scopes the pattern's name.
        project: Option<ProjectId>,
    },
}

/// Why a text is not a handle.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HandleError;

impl fmt::Display for HandleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a handle is vault: and names joined by /, 256 characters at most")
    }
}

impl std::error::Error for HandleError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{assert_covers, config, handle, kinds_without_fields, secret_ref};
    use proptest::prelude::*;

    #[test]
    fn a_handle_names_a_secret_and_never_holds_it() {
        let read = |text: &str| Handle::try_from(text.to_owned());
        let handle = read("vault:client/reports-db").unwrap();
        assert_eq!(
            serde_json::to_string(&handle).unwrap(),
            r#""vault:client/reports-db""#
        );
        let longest = format!(
            "vault:{}/{}",
            vec!["a".repeat(62); 3].join("/"),
            "b".repeat(61)
        );
        assert_eq!(longest.len(), 256);
        assert!(read(&longest).is_ok());
        for text in [
            "vault:",
            "vault:client//db",
            "vault:Client",
            "vault:client/",
            "client/db",
            "sk-ant-api03-x",
            &format!("{longest}a"),
            &format!("vault:{}", vec!["a".repeat(60); 70].join("/")),
        ] {
            assert_eq!(read(text), Err(HandleError), "{text}");
        }
    }

    #[test]
    fn a_secret_is_named_by_its_handle_or_by_the_pattern_that_found_it() {
        for json in [
            r#"{"kind":"handle","handle":"vault:client/reports-db"}"#,
            r#"{"kind":"pattern","pattern":"aws-access-key","project":null}"#,
            r#"{"kind":"pattern","pattern":"aws-access-key","project":"019af463-8f9b-7004-8203-040506070809"}"#,
        ] {
            let secret: SecretRef = serde_json::from_str(json).unwrap();
            assert_eq!(serde_json::to_string(&secret).unwrap(), json);
        }
        for json in [
            r#"{"kind":"pattern","pattern":"AWS access key","project":null}"#,
            r#"{"kind":"pattern","pattern":"aws-access-key","project":"shop"}"#,
            r#"{"kind":"handle","handle":"reports-db"}"#,
            r#"{"kind":"handle"}"#,
            r#"{"kind":"value","value":"x"}"#,
            r#"{"kind":"handle","handle":"vault:a","pattern":"b"}"#,
        ] {
            assert!(serde_json::from_str::<SecretRef>(json).is_err(), "{json}");
        }
        assert!(kinds_without_fields::<SecretRef>().is_empty());
        assert_covers(secret_ref());
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn a_handle_survives_its_text(handle in handle()) {
            let json = serde_json::to_string(&handle).unwrap();
            prop_assert_eq!(serde_json::from_str::<Handle>(&json).unwrap(), handle);
        }
    }
}
