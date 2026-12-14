//! Generators of accounts and limits.

use proptest::prelude::*;

use crate::account::{AccountFields, Limit, LimitReading, LimitWindow, Share};
use crate::id::{AccountFingerprint, AccountId, ProfileKey};

use super::{account_ref, every, external_id, id, name, timestamp};

/// The fields of an account, which may break its rules: tags out of order, or one tag twice.
pub fn any_account_fields() -> impl Strategy<Value = AccountFields> {
    let print = "[0-9a-f]{16}".prop_map(|text| AccountFingerprint::try_from(text).unwrap());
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

/// Any window of a limit.
pub fn limit_window() -> impl Strategy<Value = LimitWindow> {
    prop_oneof![
        Just(LimitWindow::FiveHour {}),
        Just(LimitWindow::Weekly {}),
        external_id().prop_map(|name| LimitWindow::Reported { name }),
    ]
}

/// Any reading of a limit.
pub fn limit() -> impl Strategy<Value = Limit> {
    let used = (0..=1_000_000_u32).prop_map(|parts| Share::per_million(parts).unwrap());
    (
        account_ref(),
        limit_window(),
        used,
        proptest::option::of(timestamp()),
    )
        .prop_map(|(account, window, used, resets_at)| Limit {
            account,
            window,
            used,
            resets_at,
        })
}

/// Any reading of a limit that names no account, as a status of a session gives one.
pub fn limit_reading() -> impl Strategy<Value = LimitReading> {
    let used = (0..=1_000_000_u32).prop_map(|parts| Share::per_million(parts).unwrap());
    (limit_window(), used, proptest::option::of(timestamp())).prop_map(
        |(window, used, resets_at)| LimitReading {
            window,
            used,
            resets_at,
        },
    )
}

/// Any key of a profile.
pub fn profile_key() -> impl Strategy<Value = ProfileKey> {
    "[0-9a-f]{16}".prop_map(|text| ProfileKey::try_from(text).unwrap())
}
