//! The fuzz target `event`: the text of an event, read as the store reads it
//! (`hive_core::event::ReadEvent::from_text`). Any bytes are read without a panic: what is no
//! event is refused, and what is one is read in full or kept whole.

/// Reads `data` as the text of an event, where it is JSON.
pub fn fuzz(data: &[u8]) {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let Ok(raw) = serde_json::value::RawValue::from_string(text.to_owned()) else {
        return;
    };
    let _ = hive_core::event::ReadEvent::from_text(raw);
}

#[cfg(test)]
#[test]
fn the_seeds_are_read_without_a_panic() {
    hive_testkit::nightly::seeds::play(file!(), fuzz);
}
