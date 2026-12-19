//! The window of a value, which its anchor reads, and how a text is read for it through each form.
//!
//! The window is 86 bits of the last [`TAIL`] bytes of a value: those bytes read as one number of
//! 96 bits, without its 4 lowest bits and its 6 highest. Every form of a value of
//! [`super::MIN_LEN`] bytes or more holds those bits. So every form of a value carries the one
//! anchor of its window, and the matcher reads a text in four ways at each place, each giving the
//! window that a form ending there would hold:
//!
//! - as it is, for the plain form: the last 12 bytes;
//! - decoded from hexadecimal, in either case, where the last 24 bytes are its digits;
//! - decoded from base64, in either alphabet, where the last 15 bytes are its characters: 90 bits,
//!   of which a window is the first 86, the middle 86 or the last 86, by where the value ends
//!   within a character, so three windows;
//! - URL-decoded, where a `%` or a `+` lies in the last 14 bytes: the 12 bytes to which the last
//!   encoded bytes decode, `%XX` in either case as the byte, `+` as a space. Where the last `%`
//!   or `+` lies further back, the 12 bytes after it are not encoded, and the URL reading is the
//!   plain one.
//!
//! A form of base64 leaves off the bits of the last byte of its value that its last character
//! would share with what follows, up to 4 of them, and the bits of the first byte that its first
//! character would share with what comes before, up to 6. The window leaves off as many, and is
//! what is left of the last 12 bytes in every case.

use zeroize::Zeroize as _;

/// The bytes at the end of a value from which its window is read.
pub const TAIL: usize = 12;

/// The bits of a window.
pub const BITS: u32 = 86;

/// The lowest bits of the last 12 bytes that a window leaves off.
const LOW: u32 = 4;

/// The bits of a window, of the number that it is read from.
const WINDOW: u128 = (1 << BITS) - 1;

/// The hexadecimal digits that a window is read from.
pub const HEX_DIGITS: usize = 24;

/// The characters of base64 that a window is read from.
pub const BASE64_CHARACTERS: usize = 15;

/// How far back the last `%` or `+` may lie for the last 12 bytes to decode to other bytes than
/// they are: the 3 bytes of a `%XX` and the 11 bytes after it, which are not encoded.
pub const URL_REACH: usize = 14;

/// Not a digit, in the tables of the digits.
const NONE: u8 = 0xff;

/// The value of each hexadecimal digit, in either case.
static HEX: [u8; 256] = {
    let mut table = [NONE; 256];
    let mut byte = 0;
    while byte < 256 {
        table[byte] = match byte as u8 {
            digit @ b'0'..=b'9' => digit - b'0',
            letter @ b'a'..=b'f' => letter - b'a' + 10,
            letter @ b'A'..=b'F' => letter - b'A' + 10,
            _ => NONE,
        };
        byte += 1;
    }
    table
};

/// The value of each character of base64, in either alphabet.
static BASE64: [u8; 256] = {
    let mut table = [NONE; 256];
    let mut byte = 0;
    while byte < 256 {
        table[byte] = match byte as u8 {
            letter @ b'A'..=b'Z' => letter - b'A',
            letter @ b'a'..=b'z' => letter - b'a' + 26,
            digit @ b'0'..=b'9' => digit - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => NONE,
        };
        byte += 1;
    }
    table
};

/// The window of a value whose last 12 bytes are `tail`.
pub fn of_tail(tail: &[u8; TAIL]) -> u128 {
    let mut number = [0u8; 16];
    number[16 - TAIL..].copy_from_slice(tail);
    let window = of_twelve(u128::from_be_bytes(number));
    number.zeroize();
    window
}

/// The window of the number of 96 bits that 12 bytes are.
fn of_twelve(twelve: u128) -> u128 {
    (twelve >> LOW) & WINDOW
}

/// The ways in which a text is read for a window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reading {
    /// As it is: the plain form, and a URL-encoded form that ends in no encoded byte.
    Plain,
    /// URL-decoded.
    Url,
    /// Decoded from hexadecimal.
    Hex,
    /// Decoded from base64.
    Base64,
}

/// The windows that the text read so far gives at its end, in each of the ways.
#[derive(Clone, Copy, Default)]
pub struct Reader {
    /// The bytes read.
    read: usize,
    /// How many hexadecimal digits end the text.
    hex_run: usize,
    /// How many characters of base64 end the text.
    base64_run: usize,
    /// One past the place of the last `%` or `+`.
    escape: Option<usize>,
}

impl Reader {
    /// Reads one more byte. It counts the digits and the characters that end the text without a
    /// branch, so that no byte of text takes one of its own.
    #[inline]
    pub fn read(&mut self, byte: u8) {
        self.read += 1;
        self.hex_run = if HEX[usize::from(byte)] == NONE {
            0
        } else {
            self.hex_run + 1
        };
        self.base64_run = if BASE64[usize::from(byte)] == NONE {
            0
        } else {
            self.base64_run + 1
        };
        if byte == b'%' || byte == b'+' {
            self.escape = Some(self.read);
        }
    }

    /// The window of the plain reading of `text`, the text read so far, where it is 12 bytes
    /// long or longer.
    #[inline]
    pub fn plain(&self, text: &[u8]) -> Option<u128> {
        let tail = text.last_chunk::<TAIL>()?;
        let (high, low) = tail.split_at(8);
        let high = u64::from_be_bytes(high.try_into().ok()?);
        let low = u32::from_be_bytes(low.try_into().ok()?);
        Some(of_twelve((u128::from(high) << 32) | u128::from(low)))
    }

    /// The window of the hexadecimal reading of `text`, the text read so far, where it ends in 24
    /// digits.
    #[inline]
    pub fn hex(&self, text: &[u8]) -> Option<u128> {
        if self.hex_run < HEX_DIGITS {
            return None;
        }
        let digits = text.last_chunk::<HEX_DIGITS>()?;
        let twelve = digits.iter().fold(0u128, |number, &digit| {
            (number << 4) | u128::from(HEX[usize::from(digit)] & 0x0f)
        });
        Some(of_twelve(twelve))
    }

    /// The three windows of the base64 reading of `text`, the text read so far, where it ends in 15
    /// characters: of a value that ends 0, 2 or 4 bits after the last character.
    #[inline]
    pub fn base64(&self, text: &[u8]) -> Option<[u128; 3]> {
        if self.base64_run < BASE64_CHARACTERS {
            return None;
        }
        let characters = text.last_chunk::<BASE64_CHARACTERS>()?;
        let fifteen = characters.iter().fold(0u128, |number, &character| {
            (number << 6) | u128::from(BASE64[usize::from(character)] & 0x3f)
        });
        Some([LOW, LOW - 2, LOW - 4].map(|shift| (fifteen >> shift) & WINDOW))
    }

    /// Whether a `%` or a `+` lies in the last 14 bytes read, so that the URL reading may differ
    /// from the plain one.
    #[inline]
    pub fn escaped(&self) -> bool {
        self.escape
            .is_some_and(|after| after + URL_REACH > self.read)
    }
}

/// The window of the URL reading of `text` up to `end`: the 12 bytes to which its last bytes
/// decode, or `None` where the text is too short or where no byte of them was encoded, so that the
/// plain reading gives the same.
pub fn url(text: &[u8], end: usize) -> Option<u128> {
    let mut tail = [0u8; TAIL];
    let mut at = end;
    let mut encoded = false;
    for slot in tail.iter_mut().rev() {
        let escape = at >= 3 && text[at - 3] == b'%';
        let (high, low) = if escape {
            (
                HEX[usize::from(text[at - 2])],
                HEX[usize::from(text[at - 1])],
            )
        } else {
            (NONE, NONE)
        };
        if high != NONE && low != NONE {
            *slot = (high << 4) | low;
            at -= 3;
            encoded = true;
        } else if at >= 1 {
            *slot = match text[at - 1] {
                b'+' => {
                    encoded = true;
                    b' '
                }
                byte => byte,
            };
            at -= 1;
        } else {
            tail.zeroize();
            return None;
        }
    }
    let window = encoded.then(|| of_tail(&tail));
    tail.zeroize();
    window
}
