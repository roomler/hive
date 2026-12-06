//! Generators of accounts and limits.

use proptest::prelude::*;

use crate::account::AccountFields;
use crate::id::{AccountFingerprint, AccountId};

use super::{every, id, name};

/// The fields of an account, which may break its rules: tags out of order, or one tag twice.
pub fn any_account_fields() -> impl Strategy<Value = AccountFields> {
    let print = "[0-9a-f]{8,64}".prop_map(|text| AccountFingerprint::try_from(text).unwrap());
    let tags = proptest::collection::vec(name(), 0..3);
    let who = (id(AccountId::new), name(), name(), every());
    (who, proptest::option::of(print), tags).prop_map(
        |((id, name, provider, kind), fingerprint, tags)| AccountFields {
            id,
            name,
            provider,
            kind,
            fingerprint,
            tags,
        },
    )
}
