//! The fingerprints of the known values of a vault, the file `known.json` of its folder.
//!
//! For each form of each value it holds the handle, the form, the length of the form, the anchor
//! of the value, which is the same for all its forms, and the tag of the form bound to its place in
//! the table ([`MatchKey::tag`]), both under the key of the matcher, which the file does not hold.
//! Every value has a print for each of the 13 forms of the table ([`Form::ALL`]), and no two of
//! them have the same tag, also where two forms are the same bytes. So the count of a value's
//! prints and their lengths say no more than its length, how many of its bytes a URL encoder
//! escapes and how many of them are spaces, and its tags say nothing of which of its forms are the
//! same bytes. Two values have the same tag only at one place, where that form of the two is the
//! same bytes. The file holds no value and no byte of one: a test serialises the fingerprints of
//! planted values and finds none of their forms in the text. What the prints give, within a value
//! and across values, without the key and with it, is in [`super`].
//!
//! It names the key that its prints were taken under by the key's id ([`MatchKey::id`]), so that
//! the vault tells prints taken under another key, and makes no matcher of them.

use hive_core::handle::Handle;
use serde::{Deserialize, Serialize};
use zeroize::Zeroize as _;

use super::forms::Form;
use super::keyed::MatchKey;
use super::{ANCHOR, MIN_LEN, window};

/// The fingerprint of one form of one value.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Print {
    /// The handle of the value.
    pub handle: Handle,
    /// The form.
    pub form: Form,
    /// The length of the form, in bytes.
    pub len: usize,
    /// The anchor of the value: [`super::keyed::ANCHOR_BITS`] bits of the keyed mix of its
    /// window.
    pub anchor: u32,
    /// The tag of the whole form at its place in the table.
    pub tag: [u8; 16],
}

/// The fingerprints of the values of a vault, and the id of the key they were taken under.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Known {
    prints: Vec<Print>,
    key: Option<[u8; 16]>,
}

impl Known {
    /// The version of the file that this build writes, and the newest that it reads.
    pub const VERSION: u32 = 1;

    /// The fingerprints of every form of `value` under `key`, in the order of the table, each
    /// with the tag of the form at its place, or [`TooShort`] for a value shorter than
    /// [`super::MIN_LEN`] bytes, which is not guarded.
    pub fn prints_of(
        key: &MatchKey,
        handle: &Handle,
        value: &[u8],
    ) -> Result<Vec<Print>, TooShort> {
        if value.len() < MIN_LEN {
            return Err(TooShort);
        }
        let Some(tail) = value.last_chunk::<{ window::TAIL }>() else {
            return Err(TooShort);
        };
        let anchor = key.anchor(tail);
        Ok(Form::ALL
            .into_iter()
            .map(|form| {
                // The bytes of the form, wiped as they are dropped, once they are tagged.
                let bytes = form.encode(value);
                Print {
                    handle: handle.clone(),
                    form,
                    len: bytes.len(),
                    anchor,
                    tag: key.tag(form, &bytes),
                }
            })
            .collect())
    }

    /// Fingerprints that hold no print, taken under the key whose id is `key` ([`MatchKey::id`]).
    pub fn under(key: [u8; 16]) -> Self {
        Self {
            key: Some(key),
            prints: Vec::new(),
        }
    }

    /// The id of the key that the prints were taken under, or `None` where the text names none:
    /// such prints match under no key.
    pub fn key(&self) -> Option<[u8; 16]> {
        self.key
    }

    /// Puts the prints of one handle in, in place of those it had.
    pub fn put(&mut self, handle: &Handle, prints: Vec<Print>) {
        self.prints.retain(|print| &print.handle != handle);
        self.prints.extend(prints);
    }

    /// Takes the prints of one handle out.
    pub fn take(&mut self, handle: &Handle) {
        self.prints.retain(|print| &print.handle != handle);
    }

    /// The prints.
    pub fn prints(&self) -> &[Print] {
        &self.prints
    }

    /// The prints, taken out.
    pub(super) fn into_prints(self) -> Vec<Print> {
        self.prints
    }

    /// Whether it holds a print of `handle`.
    pub fn sees(&self, handle: &Handle) -> bool {
        self.prints.iter().any(|print| &print.handle == handle)
    }

    /// The text of the file.
    pub fn to_text(&self) -> Vec<u8> {
        Self::text_of(self.key, &self.prints)
    }

    /// The text of the file with `prints`, taken under the key whose id is `key`. What it is made
    /// of on the way is wiped.
    pub(super) fn text_of(key: Option<[u8; 16]>, prints: &[Print]) -> Vec<u8> {
        let mut file = File {
            version: Self::VERSION,
            key: key.map(|key| hex(&key)),
            prints: prints.iter().map(Line::of).collect(),
        };
        // Room for all of it, so that no growth leaves a copy behind.
        let room = prints
            .iter()
            .map(|print| print.handle.as_str().len() + LINE);
        let mut text = Vec::with_capacity(LINE + room.sum::<usize>());
        serde_json::to_writer_pretty(&mut text, &file).expect("fingerprints are always JSON");
        text.push(b'\n');
        file.prints.iter_mut().for_each(Line::wipe);
        text
    }

    /// The fingerprints of a text, or `None` for a text that is none or of a newer version: the
    /// caller then has no matcher, and holds what it would have sent.
    pub fn from_text(bytes: &[u8]) -> Option<Self> {
        let file: File = serde_json::from_slice(bytes).ok()?;
        if !(1..=Self::VERSION).contains(&file.version) {
            return None;
        }
        let prints = file
            .prints
            .into_iter()
            .map(Line::print)
            .collect::<Option<Vec<_>>>()?;
        let key = match file.key {
            Some(key) => Some(read_hex(&key)?),
            None => None,
        };
        Some(Self { key, prints })
    }
}

/// A value shorter than [`super::MIN_LEN`] bytes, which the matcher does not guard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TooShort;

/// The text of `known.json`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    prints: Vec<Line>,
}

/// More bytes than a line of the text takes beside its handle, and than what stands around the lines.
const LINE: usize = 512;

/// One print in the text: the anchor and the tag in lower-case hexadecimal.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    handle: Handle,
    form: Form,
    len: usize,
    anchor: String,
    tag: String,
}

impl Line {
    /// The line of `print`.
    fn of(print: &Print) -> Self {
        Self {
            handle: print.handle.clone(),
            form: print.form,
            len: print.len,
            anchor: format!("{:06x}", print.anchor),
            tag: hex(&print.tag),
        }
    }

    /// The print of the line, or `None` where it cannot be one: a form shorter than the anchor, an
    /// offset of base64 past 2, or an anchor or a tag that is not as long as it is written.
    fn print(mut self) -> Option<Print> {
        let read = self.read();
        self.wipe();
        let (anchor, tag) = read?;
        Some(Print {
            handle: self.handle,
            form: self.form,
            len: self.len,
            anchor,
            tag,
        })
    }

    /// The anchor and the tag of [`Line::print`].
    fn read(&self) -> Option<(u32, [u8; 16])> {
        if self.len < ANCHOR {
            return None;
        }
        if let Form::Base64 { offset, .. } = self.form
            && offset > 2
        {
            return None;
        }
        let [high, middle, low] = read_hex(&self.anchor)?;
        Some((
            u32::from_be_bytes([0, high, middle, low]),
            read_hex(&self.tag)?,
        ))
    }

    /// Wipes the anchor and the tag.
    fn wipe(&mut self) {
        self.anchor.zeroize();
        self.tag.zeroize();
    }
}

/// The bytes of `text`, which is exactly two lower-case hexadecimal digits for each of them.
fn read_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let digits = text.as_bytes();
    if digits.len() != N * 2 {
        return None;
    }
    let digit = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    };
    let mut bytes = [0u8; N];
    let (pairs, _) = digits.as_chunks::<2>();
    for (byte, [high, low]) in bytes.iter_mut().zip(pairs) {
        *byte = (digit(*high)? << 4) | digit(*low)?;
    }
    Some(bytes)
}

/// `bytes` in lower-case hexadecimal, two digits for each.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
