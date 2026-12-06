//! Generators of references to bodies.

use proptest::prelude::*;

use crate::body::BodyRef;

/// Any reference to a body, by the scheme of today most of the time and now and then by another.
pub fn body_ref() -> impl Strategy<Value = BodyRef> {
    let today = "[0-9a-f]{64}".prop_map(|hex| format!("sha256:{hex}"));
    let other = ("[a-z][a-z0-9-]{0,15}", 16..=64_usize, "[0-9a-f]{128}")
        .prop_map(|(scheme, pairs, hex)| format!("{scheme}:{}", &hex[..2 * pairs]))
        .prop_filter("sha256 holds 64 digits", |text| {
            !text.starts_with("sha256:")
        });
    prop_oneof![4 => today, 1 => other].prop_map(|text| BodyRef::try_from(text).unwrap())
}
