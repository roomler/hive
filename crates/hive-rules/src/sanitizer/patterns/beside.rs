//! What stands beside a find of a form that ships with Hive and says that it is none: the rest of a row of base64,
//! which holds the short beginning of a form by chance, and the rest of a signed link, in which the id of a key says who
//! signed it.
//!
//! The form of a person is asked nothing of this: it is found as it is written.

use std::ops::Range;

#[cfg(test)]
use super::super::steps;
use super::form::BEGINS;
use super::shipped::{BY_CHANCE, ENDS, IDS};

/// The signs beside a find from which on the row around it is a long one. Three keys side by side with a sign between
/// them make a shorter one.
const ROW: usize = 128;

/// The same for a find behind which a letter or a digit goes on: fewer than a line of 64 signs has beside a token of
/// Cargo, and more than a word that a command prints right behind one.
const PART: usize = 24;

/// How far from the id of a key the signature of its link is looked for, on each side.
const LINK: usize = 512;

/// The most bytes beside a find that are read, on each side.
pub(super) const REACH: usize = LINK;

/// What is asked of the text beside the finds of one form.
#[derive(Clone, Copy, Debug)]
pub(super) struct Beside {
    /// Whether the form is one of [`BY_CHANCE`].
    by_chance: bool,
    /// Whether it is one of [`ENDS`].
    ends: bool,
    /// Whether it finds the ids of keys ([`IDS`]).
    id: bool,
}

impl Beside {
    /// What is asked for the `form` of the pattern `name`.
    pub(super) fn of(name: &str, form: &str) -> Self {
        Self {
            by_chance: BY_CHANCE.contains(&form),
            ends: ENDS.contains(&form),
            id: name == IDS,
        }
    }

    /// Whether what stands beside `found` in `text` says that it is no secret.
    pub(super) fn says_it_is_none(self, text: &[u8], found: &Range<usize>) -> bool {
        self.ends && goes_on(text, found) && in_a_row(text, found, PART)
            || self.by_chance && in_a_row(text, found, ROW)
            || self.id && in_a_link(text, found)
    }
}

/// Whether a letter or a digit goes on right behind `found`, but where another one of the same form begins there, as
/// where two files are printed one behind the other.
fn goes_on(text: &[u8], found: &Range<usize>) -> bool {
    let begins = &text[found.start..found.start + BEGINS];
    let behind = &text[found.end..];
    behind.first().is_some_and(u8::is_ascii_alphanumeric) && !behind.starts_with(begins)
}

/// Whether `found` stands in the midst of a row of base64, in the usual alphabet or in that of addresses: `least` signs
/// of it or more stand right before it and right behind it, both together, with capitals, small letters and
/// digits among them. So a line of dashes is none, nor is a path or a name in words that lacks one of the three. One that
/// has them all, and no point or other sign for as long, is told from base64 by nothing.
pub(super) fn in_a_row(text: &[u8], found: &Range<usize>, least: usize) -> bool {
    [b"+/", b"-_"].into_iter().any(|two| {
        let is_sign = |sign: &&u8| sign.is_ascii_alphanumeric() || two.contains(sign);
        if !text[found.clone()].iter().all(|sign| is_sign(&sign)) {
            return false;
        }
        let before = text[..found.start].iter().rev().take(least);
        let behind = text[found.end..].iter().take(least);
        let beside = before.take_while(is_sign);
        let beside = beside.chain(behind.take_while(is_sign));
        let (mut signs, mut big, mut small, mut digit) = (0, false, false, false);
        for sign in beside {
            signs += 1;
            big |= sign.is_ascii_uppercase();
            small |= sign.is_ascii_lowercase();
            digit |= sign.is_ascii_digit();
        }
        #[cfg(test)]
        steps::count(signs);
        signs >= least && big && small && digit
    })
}

/// Whether `found`, the id of a key of AWS, stands in a link that it signed: behind the name of the setting with the
/// day for which it did behind it, as `X-Amz-Credential=<id>/20260102/`, or, as links were signed before, behind
/// `AWSAccessKeyId=` with the signature in the same link. The id says who signed and opens nothing without the secret
/// key, which stands in no link.
pub(super) fn in_a_link(text: &[u8], found: &Range<usize>) -> bool {
    let (before, behind) = (&text[..found.start], &text[found.end..]);
    // The form of an upload names it in small letters.
    let name = before.last_chunk::<17>();
    if name.is_some_and(|name| name.eq_ignore_ascii_case(b"X-Amz-Credential=")) {
        return is_a_day(behind);
    }
    let Some(before) = before.strip_suffix(b"AWSAccessKeyId=") else {
        return false;
    };
    parts_settings(before) && {
        let of_a_link = |sign: &&u8| sign.is_ascii_graphic() && !b"\"'`<>".contains(sign);
        let first = before.iter().rev().take(LINK).take_while(of_a_link).count();
        let last = behind.iter().take(LINK).take_while(of_a_link).count();
        #[cfg(test)]
        steps::count(first + last);
        is_signed(&before[before.len() - first..]) || is_signed(&behind[..last])
    }
}

/// Whether `behind` begins with a slash, as it is or as an address and JSON at any depth write one, and with the eight
/// digits of a day.
fn is_a_day(behind: &[u8]) -> bool {
    const SLASHES: [&[u8]; 5] = [b"/", b"%2F", b"%2f", b"u002F", b"u002f"];
    let escapes = behind.iter().take(LINK);
    let escapes = escapes.take_while(|&&sign| sign == b'\\').count();
    let written = &behind[escapes..];
    let slash = SLASHES.iter().find(|slash| written.starts_with(slash));
    let Some(day) = slash
        .filter(|slash| escapes > 0 || !slash.starts_with(b"u"))
        .and_then(|slash| written.get(slash.len()..slash.len() + 8))
    else {
        return false;
    };
    day.iter().all(u8::is_ascii_digit)
}

/// Whether `before` ends with a sign that parts the settings of a link, as it is or as JSON and HTML write it.
fn parts_settings(before: &[u8]) -> bool {
    const SIGNS: [&[u8]; 4] = [b"?", b"&", b"\\u0026", b"&amp;"];
    SIGNS.iter().any(|sign| before.ends_with(sign))
}

/// Whether `part` of a link holds its signature.
fn is_signed(part: &[u8]) -> bool {
    const NAME: &[u8] = b"Signature=";
    let mut names = part.windows(NAME.len()).enumerate();
    names.any(|(at, name)| name == NAME && parts_settings(&part[..at]))
}
