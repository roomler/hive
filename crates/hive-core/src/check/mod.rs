//! Values that keep the rules of their fields, for the modules outside the spine.
//!
//! The spine has `checked!` with its own error. Each module that came after it has an error of its
//! own, and uses [`checked_by!`] to name it. The rule is the same: a value is made from its fields by `new`,
//! which refuses fields that break a rule, and it is read through the same check, so that no value
//! can be built or read around its rules.

/// Defines a value that keeps the rules of its fields: a newtype over them, made by `new` and read
/// through the same check. The fields type has `fn check(&self) -> Result<(), $error>`.
macro_rules! checked_by {
    ($(#[$doc:meta])* $name:ident($fields:ident) = $text:tt, $error:ty) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
        #[serde(try_from = $text, into = $text)]
        pub struct $name($fields);

        impl $name {
            /// Makes the value from its fields, or says which rule they break.
            pub fn new(fields: $fields) -> Result<Self, $error> {
                fields.check()?;
                Ok(Self(fields))
            }

            /// The fields, to change them and make the value again.
            pub fn into_fields(self) -> $fields {
                self.0
            }
        }

        impl core::ops::Deref for $name {
            type Target = $fields;

            fn deref(&self) -> &$fields {
                &self.0
            }
        }

        impl TryFrom<$fields> for $name {
            type Error = $error;

            fn try_from(fields: $fields) -> Result<Self, $error> {
                Self::new(fields)
            }
        }

        impl From<$name> for $fields {
            fn from(value: $name) -> Self {
                value.0
            }
        }
    };
}
pub(crate) use checked_by;
