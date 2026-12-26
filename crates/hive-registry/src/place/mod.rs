//! Where a value stands in a definition file, so that a problem names its line.
//!
//! The reader of each format gives the places of a file as a map from a path to a place
//! ([`Places`]). A path names a value in the words of the file: keys joined by `.`, the items of a
//! list by their index from 0 in brackets, and a key that is no bare word in double quotes, as
//! `rule[2].match.paths[0]` and `model[0].price[1].cache_write."5m"`. A bare word is one or more
//! of `A` to `Z`, `a` to `z`, `0` to `9`, `-` and `_` that does not start with a digit, and a
//! quoted key writes `"` and `\` with a `\` before each. The place of a key is where the key
//! stands, and the place of an item where the item starts. A kind's checks name the path of the
//! value they find wrong, and [`Places::at`] gives its place.
//!
//! # What a file may hold
//!
//! A definition holds at most [`MOST_ENTRIES`] entries, its keys and the items of its lists together,
//! and the paths of them take at most [`MOST_PATHS`] bytes, since each path repeats the keys above it.
//! A file that holds more is `too_large` and does not load, with how many it holds. It is never read in
//! part: a file without its last entries may lack the limit or the rule that the person wrote there.
//! The files of a checkout are read while a hook waits, and whoever wrote the repository wrote them, so
//! what a kind does with the entries of one file has this bound as well.
//!
//! The places of a text take work that grows with its length and with its entries, and not with the
//! one times the other: [`Lines`] finds each place with the same few steps wherever it lies.

use std::collections::BTreeMap;

/// The most entries that a definition holds: its keys and the items of its lists together.
pub const MOST_ENTRIES: usize = 8_192;

/// The most bytes that the paths of a definition take together.
pub const MOST_PATHS: usize = 1_048_576;

/// A place in a file: its line and its column, each from 1. The column counts characters.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Place {
    /// The line, from 1.
    pub line: u32,
    /// The column, from 1.
    pub column: u32,
}

impl Place {
    /// The start of a file, which is also the place of a problem about the file as a whole.
    pub const START: Self = Self { line: 1, column: 1 };

    /// The place of a byte offset of a text: its line and its column in characters, each from 1.
    /// An offset past the end is the place after the last character, and an offset inside a
    /// character is the place of that character.
    pub fn of_offset(text: &str, offset: usize) -> Self {
        let before = &text[..text.floor_char_boundary(offset)];
        steps::took(before.len());
        let (line_start, lines) = match before.rfind('\n') {
            Some(at) => (at + 1, before.matches('\n').count()),
            None => (0, 0),
        };
        let column = before[line_start..].chars().count();
        Self {
            line: count(lines),
            column: count(column),
        }
    }
}

/// The places of the byte offsets of one text, as [`Place::of_offset`] gives each, for a reader that asks for
/// many: the text is read once, and each place then takes the same few steps, however long the text or its
/// line is.
#[derive(Debug)]
pub(crate) struct Lines<'a> {
    text: &'a str,
    /// The byte offset at which each line starts.
    starts: Vec<usize>,
    /// How many characters start before each [`STRIDE`]th byte.
    characters: Vec<usize>,
}

/// How many bytes lie between two counts of the characters of a text.
const STRIDE: usize = 64;

impl<'a> Lines<'a> {
    /// The lines of a text.
    pub(crate) fn of(text: &'a str) -> Self {
        steps::took(text.len());
        let breaks = text.bytes().enumerate().filter(|(_, byte)| *byte == b'\n');
        let starts = core::iter::once(0).chain(breaks.map(|(at, _)| at + 1));
        let mut characters = vec![0];
        let mut before = 0;
        for stride in text.as_bytes().chunks(STRIDE) {
            before += starting(stride);
            characters.push(before);
        }
        Self {
            text,
            starts: starts.collect(),
            characters,
        }
    }

    /// The place of a byte offset of the text.
    pub(crate) fn place(&self, offset: usize) -> Place {
        let offset = self.text.floor_char_boundary(offset);
        let line = self.starts.partition_point(|start| *start <= offset) - 1;
        Place {
            line: count(line),
            column: count(self.before(offset) - self.before(self.starts[line])),
        }
    }

    /// How many characters start before a byte offset, which is no more than the length of the text.
    fn before(&self, offset: usize) -> usize {
        let stride = offset / STRIDE;
        let rest = &self.text.as_bytes()[stride * STRIDE..offset];
        steps::took(rest.len() + 1);
        self.characters[stride] + starting(rest)
    }
}

/// How many characters start in these bytes of a text: every byte but those that go on with one.
fn starting(bytes: &[u8]) -> usize {
    let starts = |byte: &&u8| **byte & 0b1100_0000 != 0b1000_0000;
    bytes.iter().filter(starts).count()
}

/// The steps that a test counts, in place of the time that they take. Outside a test nothing is counted.
pub(crate) mod steps {
    #[cfg(test)]
    thread_local! {
        static TAKEN: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
    }

    /// Counts steps of the work of this thread.
    #[cfg_attr(
        not(test),
        expect(clippy::missing_const_for_fn, reason = "a test counts")
    )]
    pub(crate) fn took(steps: usize) {
        #[cfg(test)]
        TAKEN.with(|taken| taken.set(taken.get() + steps));
        #[cfg(not(test))]
        let _ = steps;
    }

    /// The steps that `work` takes on this thread, with what it gives.
    #[cfg(test)]
    pub(crate) fn of<T>(work: impl FnOnce() -> T) -> (usize, T) {
        let before = TAKEN.with(core::cell::Cell::get);
        let given = work();
        (TAKEN.with(core::cell::Cell::get) - before, given)
    }
}

/// A count from 0 as a number from 1, held at the largest `u32`.
fn count(from_zero: usize) -> u32 {
    u32::try_from(from_zero.saturating_add(1)).unwrap_or(u32::MAX)
}

/// The places of a file, by path.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Places(BTreeMap<String, Place>);

impl Places {
    /// No places.
    pub fn new() -> Self {
        Self::default()
    }

    /// How many entries have a place.
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    /// Records the place of a path. The first place of a path stays.
    pub fn insert(&mut self, path: String, at: Place) {
        self.0.entry(path).or_insert(at);
    }

    /// The place of a path, or of the nearest path above it that the file has, or the start of the
    /// file.
    pub fn at(&self, path: &str) -> Place {
        let mut ends = ends_of_names(path);
        ends.push(path.len());
        ends.iter()
            .rev()
            .find_map(|end| self.0.get(&path[..*end]).copied())
            .unwrap_or(Place::START)
    }

    /// Every path that has a place, with its place, in the order of the paths.
    pub fn iter(&self) -> impl Iterator<Item = (&str, Place)> {
        self.0.iter().map(|(path, at)| (path.as_str(), *at))
    }

    /// The path of a key below a path: `rule[2]` and `name` give `rule[2].name`, and a key that is
    /// no bare word is quoted.
    pub fn key(above: &str, key: &str) -> String {
        let mut path = String::with_capacity(above.len() + key.len() + 3);
        path.push_str(above);
        if !above.is_empty() {
            path.push('.');
        }
        if is_bare(key) {
            path.push_str(key);
        } else {
            path.push('"');
            for character in key.chars() {
                if matches!(character, '"' | '\\') {
                    path.push('\\');
                }
                path.push(character);
            }
            path.push('"');
        }
        path
    }

    /// The path of an item of a list below a path: `rule` and 2 give `rule[2]`.
    pub fn item(above: &str, index: usize) -> String {
        format!("{above}[{index}]")
    }
}

/// The places that a reader records on its way through a text, up to the bounds of a definition (the module
/// doc). Past a bound it only counts.
#[derive(Debug, Default)]
pub(crate) struct Entries {
    places: Places,
    /// How many entries the reader met.
    met: usize,
    /// The bytes of the paths that were made.
    paths: usize,
}

impl Entries {
    /// Meets an entry, and gives its path. `entry` gives the path and the place, and is asked for them within
    /// the bounds alone: past them the path is empty, and nothing is recorded.
    pub(crate) fn meet(&mut self, entry: impl FnOnce() -> (String, Place)) -> String {
        self.name(|| {
            let (path, at) = entry();
            (path, Some(at))
        })
    }

    /// Meets an entry whose place no path names, as a key that is a list, and gives its path as
    /// [`Entries::meet`] does.
    pub(crate) fn meet_unplaced(&mut self, path: impl FnOnce() -> String) -> String {
        self.name(|| (path(), None))
    }

    fn name(&mut self, entry: impl FnOnce() -> (String, Option<Place>)) -> String {
        self.met += 1;
        if self.are_too_many() || self.paths > MOST_PATHS {
            return String::new();
        }
        let (path, at) = entry();
        self.paths += path.len();
        steps::took(path.len());
        if let Some(at) = at {
            self.places.insert(path.clone(), at);
        }
        path
    }

    fn are_too_many(&self) -> bool {
        self.met > MOST_ENTRIES
    }

    /// How many entries the reader met.
    pub(crate) fn met(&self) -> usize {
        self.met
    }

    /// The places, or how many entries the text holds and what it holds too much of, in the words of a
    /// problem.
    pub(crate) fn done(self) -> Result<Places, (usize, String)> {
        let met = self.met;
        let too_much = if self.are_too_many() {
            format!(
                "the file holds {met} keys and items of lists, more than the {MOST_ENTRIES} that a definition may hold, so nothing of it is read"
            )
        } else if self.paths > MOST_PATHS {
            format!(
                "the file holds {met} keys and items of lists below names that are too long: with the names above each they take more than the {MOST_PATHS} bytes that they may, so nothing of it is read"
            )
        } else {
            return Ok(self.places);
        };
        Err((met, too_much))
    }
}

/// One name of a path: a key, or an item of a list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Name {
    /// A key, without its quotes.
    Key(String),
    /// An item of a list, by its index.
    Item(usize),
}

impl Places {
    /// The names of a path, from the top: `rule[2]."x.y"` gives `rule`, the item 2 and `x.y`.
    /// A part that is none, as an index that is no number, is left out.
    pub fn names(path: &str) -> Vec<Name> {
        let mut names = Vec::new();
        let mut rest = path;
        while let Some(first) = rest.chars().next() {
            match first {
                '.' => rest = &rest[1..],
                '[' => {
                    let end = rest.find(']').unwrap_or(rest.len());
                    if let Ok(index) = rest[1..end].parse() {
                        names.push(Name::Item(index));
                    }
                    rest = rest.get(end + 1..).unwrap_or_default();
                }
                '"' => {
                    let mut key = String::new();
                    let mut characters = rest[1..].char_indices();
                    let mut end = rest.len();
                    while let Some((at, character)) = characters.next() {
                        match character {
                            '\\' => {
                                if let Some((_, escaped)) = characters.next() {
                                    key.push(escaped);
                                }
                            }
                            '"' => {
                                end = at + 2;
                                break;
                            }
                            other => key.push(other),
                        }
                    }
                    names.push(Name::Key(key));
                    rest = rest.get(end..).unwrap_or_default();
                }
                _ => {
                    let end = rest.find(['.', '[']).unwrap_or(rest.len());
                    names.push(Name::Key(rest[..end].to_owned()));
                    rest = &rest[end..];
                }
            }
        }
        names
    }

    /// The path of what holds a path: `rule[2]` of `rule[2].name`, and the top, `""`, of `name`.
    pub fn above(path: &str) -> &str {
        ends_of_names(path).last().map_or("", |end| &path[..*end])
    }

    /// The deepest path whose place is this one, as the key that a reader stopped at, or `None`.
    pub fn path_at(&self, at: Place) -> Option<&str> {
        self.0
            .iter()
            .filter(|(_, place)| **place == at)
            .map(|(path, _)| path.as_str())
            .max_by_key(|path| (Self::names(path).len(), path.len()))
    }
}

/// Whether a key is written bare in a path.
fn is_bare(key: &str) -> bool {
    key.chars()
        .next()
        .is_some_and(|first| !first.is_ascii_digit())
        && key
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
}

/// The byte offsets at which each name of a path above the last one ends: of `a.b[2]."c.d"`,
/// the ends of `a`, `a.b` and `a.b[2]`.
fn ends_of_names(path: &str) -> Vec<usize> {
    let bytes = path.as_bytes();
    let mut ends = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'"' => {
                at += 1;
                while at < bytes.len() && bytes[at] != b'"' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at += 1;
            }
            b'[' => {
                if at > 0 {
                    ends.push(at);
                }
                while at < bytes.len() && bytes[at] != b']' {
                    at += 1;
                }
                at += 1;
            }
            b'.' => {
                ends.push(at);
                at += 1;
            }
            _ => at += 1,
        }
    }
    ends.retain(|end| *end < path.len());
    ends.dedup();
    ends
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_offset_gives_its_line_and_column_in_characters() {
        let text = "a = 1\nnäme = \"x\"\n";
        assert_eq!(Place::of_offset(text, 0), Place::START);
        assert_eq!(Place::of_offset(text, 4), Place { line: 1, column: 5 });
        assert_eq!(Place::of_offset(text, 6), Place { line: 2, column: 1 });
        // "näme" is five bytes and four characters, so the `=` after it is in column 6.
        let equals = text.find('=').map(|first| first + 1).unwrap_or_default();
        let second = text[equals..].find('=').map(|at| at + equals);
        assert_eq!(
            second.map(|at| Place::of_offset(text, at)),
            Some(Place { line: 2, column: 6 })
        );
        // An offset inside the two bytes of `ä` is the place of `ä`.
        assert_eq!(Place::of_offset(text, 8), Place { line: 2, column: 2 });
        // An offset past the end is the place after the last character.
        assert_eq!(Place::of_offset(text, 1_000), Place { line: 3, column: 1 });
        assert_eq!(Place::of_offset("", 3), Place::START);
    }

    /// The lines of a text give the place that the text alone gives, at each offset, inside a character
    /// and past the end too.
    #[test]
    fn the_lines_of_a_text_give_the_place_of_each_offset() {
        let long = "näme = \"名前\", ".repeat(40);
        let texts = [
            String::new(),
            "\n".to_owned(),
            "a = 1\r\nb = 2".to_owned(),
            long.clone(),
            format!("{long}\n\n{long}\n"),
            "\u{1f41d}".repeat(33),
            "x".repeat(STRIDE * 2),
            format!("{}\n{}", "x".repeat(STRIDE - 1), "y".repeat(STRIDE)),
        ];
        for text in &texts {
            let lines = Lines::of(text);
            for offset in 0..text.len() + 3 {
                let expected = Place::of_offset(text, offset);
                assert_eq!(lines.place(offset), expected, "{offset} of {text:?}");
            }
        }
    }

    #[test]
    fn a_path_falls_back_to_the_nearest_above() {
        let mut places = Places::new();
        let rule = Place { line: 4, column: 1 };
        let paths = Place { line: 6, column: 3 };
        let quoted = Place { line: 9, column: 5 };
        places.insert("rule[2]".to_owned(), rule);
        places.insert("rule[2].match.paths".to_owned(), paths);
        places.insert(Places::key("model[0]", "5m"), quoted);
        // The first place of a path stays.
        places.insert(
            "rule[2]".to_owned(),
            Place {
                line: 99,
                column: 1,
            },
        );

        assert_eq!(places.at("rule[2]"), rule);
        assert_eq!(places.at("rule[2].match.paths[0]"), paths);
        assert_eq!(places.at("rule[2].match.role"), rule);
        assert_eq!(places.at("rule[2].tier"), rule);
        assert_eq!(places.at("rule[3].tier"), Place::START);
        assert_eq!(places.at("model[0].\"5m\""), quoted);
        assert_eq!(places.at("model[0].\"5m\".cache_write"), quoted);
        // A dot inside a quoted key divides no names.
        assert_eq!(places.at("model[0].\"5m.x\""), Place::START);
        assert_eq!(places.at(""), Place::START);

        assert_eq!(Places::key("", "rule"), "rule");
        assert_eq!(Places::key("rule[2]", "name"), "rule[2].name");
        assert_eq!(
            Places::key("model[0].price[1]", "5m"),
            "model[0].price[1].\"5m\""
        );
        assert_eq!(Places::key("a", "x.y"), "a.\"x.y\"");
        assert_eq!(Places::key("a", "say \"hi\"\\"), "a.\"say \\\"hi\\\"\\\\\"");
        assert_eq!(Places::key("a", ""), "a.\"\"");
        assert_eq!(Places::item("rule", 2), "rule[2]");
    }

    #[test]
    fn a_path_gives_its_names_and_what_holds_it() {
        let path = format!(
            "{}.tiers[1]",
            Places::key(&Places::key("rule[2]", "x.y"), "say \"hi\"")
        );
        assert_eq!(
            Places::names(&path),
            [
                Name::Key("rule".to_owned()),
                Name::Item(2),
                Name::Key("x.y".to_owned()),
                Name::Key("say \"hi\"".to_owned()),
                Name::Key("tiers".to_owned()),
                Name::Item(1),
            ]
        );
        assert_eq!(Places::names(""), []);
        assert_eq!(Places::above("rule[2].name"), "rule[2]");
        assert_eq!(Places::above("rule[2]"), "rule");
        assert_eq!(Places::above("name"), "");
        assert_eq!(Places::above("a.\"x.y\""), "a");

        let mut places = Places::new();
        let at = Place { line: 4, column: 5 };
        places.insert("rule[0]".to_owned(), at);
        places.insert("rule[0].name".to_owned(), at);
        places.insert("rule".to_owned(), Place::START);
        assert_eq!(places.path_at(at), Some("rule[0].name"));
        assert_eq!(places.path_at(Place { line: 9, column: 1 }), None);
    }
}
