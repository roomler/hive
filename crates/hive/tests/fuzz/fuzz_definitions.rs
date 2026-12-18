//! The fuzz target `definitions`: a definition file, read in each of its formats
//! (`hive_registry::format::syntax`) and as each kind of file that the registry reads
//! (`hive_registry::format::read`). The first byte chooses the format and the kind, and the rest
//! is the text. Any text is read without a panic: what does not read is refused with its place.

use hive_registry::format::{self, Format};
use hive_registry::kinds::{
    prices::PricesFile, project::ProjectFile, role::RoleFile, router::RouterFile,
};

/// Reads the rest of `data` in the format and as the kind that its first byte chooses.
pub fn fuzz(data: &[u8]) {
    let Some((&choice, rest)) = data.split_first() else {
        return;
    };
    let Ok(text) = std::str::from_utf8(rest) else {
        return;
    };
    let form = match choice % 3 {
        0 => Format::Toml,
        1 => Format::Yaml,
        _ => Format::Markdown,
    };
    let _ = format::syntax(form, text);
    match (choice / 3) % 4 {
        0 => drop(format::read::<RoleFile>(form, text)),
        1 => drop(format::read::<ProjectFile>(form, text)),
        2 => drop(format::read::<RouterFile>(form, text)),
        _ => drop(format::read::<PricesFile>(form, text)),
    }
}

#[cfg(test)]
#[test]
fn the_seeds_are_read_without_a_panic() {
    hive_testkit::nightly::seeds::play(file!(), fuzz);
}
