//! The forms of a value: the bytes in which it appears in a text.
//!
//! | Form | Bytes |
//! |---|---|
//! | plain | the value |
//! | base64 | for each alphabet, standard (`+/`) and for URLs (`-_`), and for each of the three places the value may start at within a group of three bytes of a longer stream, the characters that the value's bytes alone decide: the characters that a byte before or after the value shares are left off, and so is padding |
//! | URL-encoded | every byte outside `A-Z a-z 0-9 - . _ ~` as `%XX`, with upper-case and with lower-case digits, and the same with a space as `+` |
//! | hexadecimal | two digits for each byte, lower-case and upper-case |
//!
//! Each form has its place in this order, from 0 ([`Form::place`]), and the tag of a form is bound
//! to its place ([`super::keyed`]). Two forms of the same bytes are given once by [`of`], the
//! first in this order. The bytes of a form are wiped from memory when they are dropped, and an
//! encoder never grows its bytes, which would leave a copy behind. The encoders are this module's
//! own, a few lines each. The tests of the matcher encode whole streams with encoders of their own,
//! and find the forms in them, so each checks the other.

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

/// The alphabet of a base64 form.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Alphabet {
    /// `A-Z a-z 0-9 + /`.
    Standard,
    /// `A-Z a-z 0-9 - _`.
    Url,
}

/// The case of the digits of a hexadecimal form or of a `%XX`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Case {
    /// `0-9 a-f`.
    Lower,
    /// `0-9 A-F`.
    Upper,
}

/// A form of a value.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Form {
    /// The value as it is.
    Plain,
    /// Base64, in an alphabet, with the value starting at `offset` (0, 1 or 2) within a group of
    /// three bytes.
    Base64 {
        /// The alphabet.
        alphabet: Alphabet,
        /// Where the value starts within a group of three bytes.
        offset: u8,
    },
    /// URL-encoded.
    Url {
        /// The case of the digits after `%`.
        case: Case,
        /// Whether a space is `+`.
        plus: bool,
    },
    /// Hexadecimal.
    Hex {
        /// The case of the digits.
        case: Case,
    },
}

impl Form {
    /// Every form, in the order of the table.
    pub const ALL: [Form; 13] = [
        Form::Plain,
        Form::Base64 {
            alphabet: Alphabet::Standard,
            offset: 0,
        },
        Form::Base64 {
            alphabet: Alphabet::Standard,
            offset: 1,
        },
        Form::Base64 {
            alphabet: Alphabet::Standard,
            offset: 2,
        },
        Form::Base64 {
            alphabet: Alphabet::Url,
            offset: 0,
        },
        Form::Base64 {
            alphabet: Alphabet::Url,
            offset: 1,
        },
        Form::Base64 {
            alphabet: Alphabet::Url,
            offset: 2,
        },
        Form::Url {
            case: Case::Upper,
            plus: false,
        },
        Form::Url {
            case: Case::Lower,
            plus: false,
        },
        Form::Url {
            case: Case::Upper,
            plus: true,
        },
        Form::Url {
            case: Case::Lower,
            plus: true,
        },
        Form::Hex { case: Case::Lower },
        Form::Hex { case: Case::Upper },
    ];

    /// The place of the form in the table, [`Form::ALL`], from 0, to which its tag is bound. A form
    /// of base64 whose offset is not 0, 1 or 2 has the place of the offset modulo 3, as it encodes.
    pub const fn place(self) -> u8 {
        match self {
            Form::Plain => 0,
            Form::Base64 {
                alphabet: Alphabet::Standard,
                offset,
            } => 1 + offset % 3,
            Form::Base64 {
                alphabet: Alphabet::Url,
                offset,
            } => 4 + offset % 3,
            Form::Url {
                case: Case::Upper,
                plus: false,
            } => 7,
            Form::Url {
                case: Case::Lower,
                plus: false,
            } => 8,
            Form::Url {
                case: Case::Upper,
                plus: true,
            } => 9,
            Form::Url {
                case: Case::Lower,
                plus: true,
            } => 10,
            Form::Hex { case: Case::Lower } => 11,
            Form::Hex { case: Case::Upper } => 12,
        }
    }

    /// The bytes of `value` in this form, wiped when they are dropped. A form of base64 whose
    /// offset is not 0, 1 or 2 is that of the offset modulo 3.
    pub fn encode(self, value: &[u8]) -> Zeroizing<Vec<u8>> {
        Zeroizing::new(match self {
            Form::Plain => value.to_vec(),
            Form::Base64 { alphabet, offset } => base64(value, alphabet, usize::from(offset % 3)),
            Form::Url { case, plus } => url(value, case, plus),
            Form::Hex { case } => hex(value, case),
        })
    }
}

/// Every form of `value` with its bytes, in the order of the table, two forms of the same bytes
/// given once. The bytes are wiped when they are dropped, and so are those of a form given once
/// already.
pub fn of(value: &[u8]) -> Vec<(Form, Zeroizing<Vec<u8>>)> {
    let mut forms: Vec<(Form, Zeroizing<Vec<u8>>)> = Vec::with_capacity(Form::ALL.len());
    for form in Form::ALL {
        let bytes = form.encode(value);
        if !forms.iter().any(|(_, kept)| *kept == bytes) {
            forms.push((form, bytes));
        }
    }
    forms
}

/// The digits of base64 in the standard alphabet; the alphabet for URLs differs in its last two.
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The characters of base64 that the bytes of `value` alone decide, where `value` starts `offset`
/// bytes into a group of three: each character stands for six bits of the stream, and one whose
/// bits all lie within the value is kept. A character that shares bits with a byte before or after
/// the value is left off, and so is padding.
fn base64(value: &[u8], alphabet: Alphabet, offset: usize) -> Vec<u8> {
    let (start, end) = (offset * 8, (offset + value.len()) * 8);
    // A bit of the stream, of which the value's bits are the only ones read.
    let bit = |at: usize| {
        let byte = value[at / 8 - offset];
        (byte >> (7 - at % 8)) & 1
    };
    // The first whole character starts at the first multiple of six at or after the start.
    let first = start.div_ceil(6);
    let last = end / 6;
    (first..last)
        .map(|character| {
            let digit = (0..6).fold(0u8, |digit, n| (digit << 1) | bit(character * 6 + n));
            let byte = BASE64[usize::from(digit)];
            match (alphabet, byte) {
                (Alphabet::Url, b'+') => b'-',
                (Alphabet::Url, b'/') => b'_',
                (_, byte) => byte,
            }
        })
        .collect()
}

/// `value` URL-encoded: the bytes `A-Z a-z 0-9 - . _ ~` as they are, a space as `+` where `plus`
/// is set, and every other byte as `%XX` in the case `case`.
fn url(value: &[u8], case: Case, plus: bool) -> Vec<u8> {
    let mut encoded = Vec::with_capacity(value.len() * 3);
    for &byte in value {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(byte);
            }
            b' ' if plus => encoded.push(b'+'),
            _ => {
                encoded.push(b'%');
                encoded.extend_from_slice(&digits(byte, case));
            }
        }
    }
    encoded
}

/// `value` as two hexadecimal digits for each byte, in the case `case`.
fn hex(value: &[u8], case: Case) -> Vec<u8> {
    let mut encoded = Vec::with_capacity(value.len() * 2);
    for &byte in value {
        encoded.extend_from_slice(&digits(byte, case));
    }
    encoded
}

/// The two hexadecimal digits of `byte`, in the case `case`.
fn digits(byte: u8, case: Case) -> [u8; 2] {
    let set: &[u8; 16] = match case {
        Case::Lower => b"0123456789abcdef",
        Case::Upper => b"0123456789ABCDEF",
    };
    [set[usize::from(byte >> 4)], set[usize::from(byte & 0x0f)]]
}
