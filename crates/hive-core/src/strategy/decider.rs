//! Generators of handles, references to secrets and deciders.

use proptest::prelude::*;

use crate::decider::Decider;
use crate::handle::{Handle, SecretRef};
use crate::id::{PersonId, ProjectId};

use super::{declared_by, id, name, name_text};

/// Any handle of a secret.
pub fn handle() -> impl Strategy<Value = Handle> {
    proptest::collection::vec(name_text(), 1..4)
        .prop_map(|names| Handle::try_from(format!("vault:{}", names.join("/"))).unwrap())
}

/// Any reference to a secret: its handle, or the pattern that found it.
pub fn secret_ref() -> impl Strategy<Value = SecretRef> {
    prop_oneof![
        handle().prop_map(|handle| SecretRef::Handle { handle }),
        (name(), declared_by())
            .prop_map(|(pattern, project)| SecretRef::Pattern { pattern, project }),
    ]
}

/// Anyone who may consent.
pub fn decider() -> impl Strategy<Value = Decider> {
    prop_oneof![
        id(PersonId::new).prop_map(|person| Decider::Person { person }),
        (name(), proptest::option::of(id(ProjectId::new)))
            .prop_map(|(rule, project)| Decider::Rule { rule, project }),
    ]
}
