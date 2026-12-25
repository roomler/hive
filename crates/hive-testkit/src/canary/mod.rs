//! Canary values: known values that a test plants, and the search that proves that none of them
//! appears where it must not (`docs/testing.md`, planted values).
//!
//! A canary value is invented and never occurs by chance: the marker [`MARKER`], then 24 letters
//! and digits drawn from the seed of the test. The search finds each value in each of its forms,
//! plain, base64 in both alphabets at each of the three places within a group of three bytes,
//! URL-encoded in both cases, with a space as `+` and with every byte escaped, and hexadecimal in
//! both cases, with encoders of this module's own, so that it checks the matcher of the vault and
//! is not checked by it. A value that JSON writes with an escape ([`Canary::escaped`]) is found as a
//! string of JSON holds it as well, and as one inside another string does.
//!
//! A value that was cut is found as well, as by a line of a log or a name that holds so many
//! characters and no more: the first [`CUT`] bytes of a value are enough, in each of its forms, and
//! [`Found::long`] says how much stands there. A piece that lost its beginning, or that holds less
//! than that, is not found.
//!
//! The search reads a stream of bytes ([`Canary::search`]) and every file under a folder
//! ([`Canary::search_tree`]): the home of a daemon with its log, its store, its spool and its logs,
//! the standard output and error of every command, and every answer of the API. A test fails on
//! the first [`Found`] and names the value by its number, the form and the place, never the value.
//!
//! The one place a value may appear is the place it was delivered to: the environment of the
//! process of a session, and the pipe of the helper. A test names those places, and the search of
//! everything else finds nothing.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

/// The start of every canary value.
pub const MARKER: &str = "hivecanary";

/// The letters and digits drawn after the marker.
const DRAWN: usize = 24;

/// The first bytes of a value that tell it from every other: the marker and 8 of the letters and
/// digits drawn after it. A search finds a value that was cut after them.
pub const CUT: usize = MARKER.len() + 8;

/// What stands behind the marker in the values of [`Canary::escaped`], which JSON writes with an
/// escape: the first two always, and the third where the text has to be ASCII.
const ESCAPED: [char; 3] = ['"', '\\', '\u{e9}'];

/// What a value is drawn from after the marker.
const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";

/// The values of one test.
pub struct Canary {
    values: Vec<Vec<u8>>,
    short: Vec<u8>,
    /// Every form of every value.
    forms: Vec<Form>,
    /// The first [`KEY`] bytes that forms begin with, each with the forms that begin with them.
    /// The values share their marker, so a form of each kind begins alike in every value, and a
    /// search looks for a dozen beginnings and not for every form of every value.
    keys: Vec<(Vec<u8>, Vec<usize>)>,
}

/// One form of one value.
struct Form {
    /// The number of the value.
    value: usize,
    name: &'static str,
    bytes: Vec<u8>,
    /// How many of the bytes the first [`CUT`] bytes of the value take in this form.
    cut: usize,
}

impl Form {
    /// How many bytes of the form `bytes` begins with, where they are enough to know the value.
    fn begins(&self, bytes: &[u8]) -> Option<usize> {
        let same = self.bytes.iter().zip(bytes);
        let long = same.take_while(|(one, other)| one == other).count();
        (long >= self.cut).then_some(long)
    }
}

/// The bytes of the beginning of a form that a search looks for first. Every form of a value of
/// [`MARKER`] and 24 more bytes is longer.
const KEY: usize = 8;

impl core::fmt::Debug for Canary {
    /// The number of values, and none of them: a value in the output of a failed test would be
    /// found by the next search of that output.
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Canary")
            .field("values", &self.values.len())
            .finish_non_exhaustive()
    }
}

/// Where a value was found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Found {
    /// The number of the value, from 0.
    pub value: usize,
    /// The form it was found in, by its name: `plain`, `base64`, `base64-url`, `url`, `json`,
    /// `json in json`, `hex`.
    pub form: &'static str,
    /// The place: a file by its path, or a name the test gave a stream.
    pub place: String,
    /// The byte where it starts.
    pub at: usize,
    /// How many bytes of the form stand there: all of them, or fewer where the value was cut.
    pub long: usize,
}

impl Canary {
    /// `count` values drawn from `seed`, no two alike.
    pub fn new(seed: u64, count: usize) -> Self {
        let mut draw = Draw::new(seed);
        let mut values: Vec<Vec<u8>> = Vec::with_capacity(count);
        while values.len() < count {
            let mut value = MARKER.as_bytes().to_vec();
            value.extend((0..DRAWN).map(|_| draw.of(ALPHABET)));
            if !values.contains(&value) {
                values.push(value);
            }
        }
        Self::of(values, &mut draw)
    }

    /// Values drawn from `seed` that JSON writes with an escape: one with a quotation mark, one with a
    /// backslash and one with a letter past ASCII.
    pub fn escaped(seed: u64) -> Self {
        let mut draw = Draw::new(seed);
        let values = ESCAPED
            .iter()
            .map(|&escaped| {
                let mut value = format!("{MARKER}{escaped}").into_bytes();
                value.extend((0..DRAWN).map(|_| draw.of(ALPHABET)));
                value
            })
            .collect();
        Self::of(values, &mut draw)
    }

    /// The canary of `values`, its short value drawn from `draw`.
    fn of(values: Vec<Vec<u8>>, draw: &mut Draw) -> Self {
        let mut short = b"hc".to_vec();
        short.extend((0..5).map(|_| draw.of(ALPHABET)));
        let forms: Vec<Form> = values
            .iter()
            .enumerate()
            .flat_map(|(value, planted)| {
                let beginnings = forms(&planted[..CUT]);
                forms(planted).into_iter().map(move |(name, bytes)| {
                    let cut = beginnings
                        .iter()
                        .find(|(_, beginning)| bytes.starts_with(beginning))
                        .map_or(bytes.len(), |(_, beginning)| beginning.len());
                    Form {
                        value,
                        name,
                        bytes,
                        cut,
                    }
                })
            })
            .collect();
        let mut keys: Vec<(Vec<u8>, Vec<usize>)> = Vec::new();
        for (index, form) in forms.iter().enumerate() {
            let key = &form.bytes[..KEY];
            match keys.iter_mut().find(|(held, _)| held == key) {
                Some((_, members)) => members.push(index),
                None => keys.push((key.to_vec(), vec![index])),
            }
        }
        Self {
            values,
            short,
            forms,
            keys,
        }
    }

    /// A value that is shorter than the matcher guards, seven bytes, for the test of the refusal.
    pub fn short(&self) -> Vec<u8> {
        self.short.clone()
    }

    /// The values, in their order.
    pub fn values(&self) -> &[Vec<u8>] {
        &self.values
    }

    /// `bytes` as text with every value in every form, whole or cut, put out of sight as
    /// `<value n, form>`, for the words of an assertion that fails: they show what a place held and
    /// never a value.
    pub fn redacted(&self, bytes: &[u8]) -> String {
        let mut kept = Vec::with_capacity(bytes.len());
        let mut from = 0;
        for found in self.search("", bytes) {
            if found.at < from {
                continue;
            }
            kept.extend_from_slice(&bytes[from..found.at]);
            kept.extend_from_slice(format!("<value {}, {}>", found.value, found.form).as_bytes());
            from = found.at + found.long;
        }
        kept.extend_from_slice(&bytes[from..]);
        String::from_utf8_lossy(&kept).into_owned()
    }

    /// Every value in every form in `bytes`, whole or cut after its first [`CUT`] bytes, named
    /// `place`, ordered by where it starts and then by the number of the value.
    pub fn search(&self, place: &str, bytes: &[u8]) -> Vec<Found> {
        let mut found = Vec::new();
        for (key, members) in &self.keys {
            for at in places(bytes, key) {
                for &member in members {
                    let form = &self.forms[member];
                    if let Some(long) = form.begins(&bytes[at..]) {
                        found.push(Found {
                            value: form.value,
                            form: form.name,
                            place: place.to_owned(),
                            at,
                            long,
                        });
                    }
                }
            }
        }
        found.sort_by_key(|found| (found.at, found.value));
        found
    }

    /// Every value in every form in every file under `root`, but those of `allowed`: a file named
    /// there, or any file under a folder named there. Nothing goes unread: a file or a folder that
    /// cannot be read is an error, and so is an entry that is neither, as a link, which is not
    /// followed, and an allowed path at or above the root, the empty path included, which would
    /// allow every file.
    pub fn search_tree(&self, root: &Path, allowed: &[PathBuf]) -> io::Result<Vec<Found>> {
        if allowed.iter().any(|allowed| root.starts_with(allowed)) {
            return Err(io::Error::other(
                "an allowed path at or above the root allows every file",
            ));
        }
        let mut found = Vec::new();
        let mut folders = vec![root.to_path_buf()];
        while let Some(folder) = folders.pop() {
            let mut entries = fs::read_dir(&folder)?.collect::<io::Result<Vec<_>>>()?;
            entries.sort_by_key(fs::DirEntry::path);
            for entry in entries {
                let path = entry.path();
                if allowed.iter().any(|allowed| path.starts_with(allowed)) {
                    continue;
                }
                let kind = entry.file_type()?;
                if kind.is_dir() {
                    folders.push(path);
                } else if kind.is_file() {
                    let bytes = fs::read(&path)?;
                    found.extend(self.search(&path.display().to_string(), &bytes));
                } else {
                    return Err(io::Error::other(format!(
                        "{} is neither a file nor a folder, and is not read",
                        path.display()
                    )));
                }
            }
        }
        Ok(found)
    }
}

/// Every place at which `needle` starts in `haystack`.
fn places<'a>(haystack: &'a [u8], needle: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    haystack
        .windows(needle.len().max(1))
        .enumerate()
        .filter(move |(_, window)| !needle.is_empty() && *window == needle)
        .map(|(at, _)| at)
}

/// Every form of `value` that a search of the kit looks for, by its name, for a secret that a test
/// holds beside the values, as the token of a grant.
pub fn forms_of(value: &[u8]) -> Vec<(&'static str, Vec<u8>)> {
    forms(value)
}

/// Every form of `value` by its name, two of the same bytes given once, the first kept.
fn forms(value: &[u8]) -> Vec<(&'static str, Vec<u8>)> {
    let mut forms: Vec<(&'static str, Vec<u8>)> = vec![("plain", value.to_vec())];
    for (name, digits) in [("base64", STANDARD), ("base64-url", FOR_URLS)] {
        for offset in 0..3 {
            forms.push((name, base64_inside(value, offset, digits)));
        }
    }
    for upper in [true, false] {
        for plus in [false, true] {
            forms.push(("url", url(value, upper, plus)));
        }
    }
    // Some encoders escape every byte. A value of letters and digits is its own URL-encoded form
    // otherwise, so this is the form of URL-encoding that tells it apart.
    for upper in [true, false] {
        forms.push((
            "url",
            value
                .iter()
                .flat_map(|byte| b"%".iter().copied().chain(hex(&[*byte], upper)))
                .collect(),
        ));
    }
    // A string of JSON, and a string of JSON inside another, each with the letter as it is and in
    // ASCII. What JSON writes with no escape is the plain form.
    for escape in [json_least, json_ascii] {
        let once = escape(value);
        forms.push(("json in json", json_least(&once)));
        forms.push(("json", once));
    }
    forms.push(("hex", hex(value, false)));
    forms.push(("hex", hex(value, true)));
    let mut kept: Vec<(&'static str, Vec<u8>)> = Vec::new();
    for (name, bytes) in forms {
        if !kept.iter().any(|(_, held)| *held == bytes) {
            kept.push((name, bytes));
        }
    }
    kept
}

/// `value` as a string of JSON holds it, with an escape only where JSON asks for one.
fn json_least(value: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(value.len());
    for &byte in value {
        if matches!(byte, b'"' | b'\\') {
            out.push(b'\\');
        }
        out.push(byte);
    }
    out
}

/// `value` as a string of JSON in ASCII holds it: `\u` and four digits for each character that JSON
/// can or must write with an escape.
fn json_ascii(value: &[u8]) -> Vec<u8> {
    let mut out = String::new();
    for character in String::from_utf8_lossy(value).chars() {
        if character.is_ascii() && !matches!(character, '"' | '\\') {
            out.push(character);
        } else {
            for unit in character.encode_utf16(&mut [0; 2]) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out.into_bytes()
}

/// The digits of base64 in the standard alphabet.
const STANDARD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The digits of base64 in the alphabet for URLs.
const FOR_URLS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// `bytes` in base64 with `digits`, a group of three bytes at a time, without padding: the last
/// character of a group that is not whole stands for the bits of its bytes and zero bits after.
fn base64(bytes: &[u8], digits: &[u8; 64]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let mut three = [0u8; 3];
        three[..group.len()].copy_from_slice(group);
        let word = u32::from_be_bytes([0, three[0], three[1], three[2]]);
        for n in 0..=group.len() {
            out.push(digits[((word >> (18 - 6 * n)) & 0x3f) as usize]);
        }
    }
    out
}

/// The characters of base64 that `value` decides where it starts `offset` bytes into a group of
/// three: the value is encoded after `offset` bytes, and the characters that hold a bit of those
/// bytes, or of a byte after the value, are left off. The first character of the value then is
/// the first whose six bits start at or after its first bit, and the last is the last whose six
/// bits end at or before its last.
fn base64_inside(value: &[u8], offset: usize, digits: &[u8; 64]) -> Vec<u8> {
    let mut stream = vec![0u8; offset];
    stream.extend_from_slice(value);
    let encoded = base64(&stream, digits);
    let first = (offset * 8).div_ceil(6);
    let last = stream.len() * 8 / 6;
    encoded[first..last].to_vec()
}

/// `value` URL-encoded: every byte but `A-Z a-z 0-9 - . _ ~` as `%XX`, and a space as `+` where
/// `plus`.
fn url(value: &[u8], upper: bool, plus: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(value.len() * 3);
    for &byte in value {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte);
        } else if plus && byte == b' ' {
            out.push(b'+');
        } else {
            out.push(b'%');
            out.extend(hex(&[byte], upper));
        }
    }
    out
}

/// `value` in hexadecimal.
fn hex(value: &[u8], upper: bool) -> Vec<u8> {
    let digits: &[u8; 16] = if upper {
        b"0123456789ABCDEF"
    } else {
        b"0123456789abcdef"
    };
    value
        .iter()
        .flat_map(|byte| {
            [
                digits[usize::from(byte >> 4)],
                digits[usize::from(byte & 0xf)],
            ]
        })
        .collect()
}

/// A draw of letters and digits from a seed, the same on every machine: xorshift of 64 bits.
struct Draw(u64);

impl Draw {
    /// The draw of `seed`. A seed of zero, which xorshift never leaves, is moved off it.
    fn new(seed: u64) -> Self {
        Self(seed ^ 0x9e37_79b9_7f4a_7c15)
    }

    /// One of `bytes`.
    fn of(&mut self, bytes: &[u8]) -> u8 {
        if self.0 == 0 {
            self.0 = 1;
        }
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        bytes[(self.0 % bytes.len() as u64) as usize]
    }
}
