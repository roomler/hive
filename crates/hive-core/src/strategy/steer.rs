//! Generators of the steer family: the mark of a home and the turn of the setting.

use proptest::option::of;
use proptest::prelude::*;

use super::event::{Generator, kind};
use super::id;
use crate::event::EventId;
use crate::event::steer::{HomeMark, Switched};

/// Any mark of a home: that of some place on some machine in some event.
pub fn home_mark() -> impl Strategy<Value = HomeMark> {
    let bytes = || proptest::collection::vec(any::<u8>(), 0..32);
    (id(EventId::new), bytes(), bytes())
        .prop_map(|(event, machine, home)| HomeMark::of(event, &machine, &home))
}

/// The generator of the data of the steer family: on with its place, and off with one or none.
pub(super) fn steer_kinds() -> Vec<Generator> {
    let on = home_mark().prop_map(|place| (true, Some(place)));
    let off = of(home_mark()).prop_map(|place| (false, place));
    let switched = prop_oneof![on, off].prop_map(|(on, place)| Switched { on, place });
    vec![kind(switched)]
}
