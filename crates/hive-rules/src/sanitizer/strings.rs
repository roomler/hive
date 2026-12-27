//! The strings of a JSON text, each masked by itself, for a text that cannot be masked as a whole.

use std::ops::Range;

use super::images::data_in;
use super::mask::{Finder, Held, KnownAlone, Masked, Share, WORK, WORK_LEAST, mask_within};
use super::places::{Token, tokens};

/// The bytes that a string counts as at the least. To read a short one takes longer than its bytes say.
const STRING_LEAST: usize = 32;

/// The bytes of a token, those of a string with its quotation marks, so that it is read as the
/// string that it is.
pub(super) fn whole(text: &[u8], token: &Token) -> Range<usize> {
    let marks = usize::from(!token.scalar);
    token.at.start - marks..text.len().min(token.at.end + marks)
}

/// Each string and each scalar of `text` that is not clean, in the order of the text, or `None` where
/// it is no JSON. All of them together share the bytes `left` for their layers, and one is held unread where
/// it and the shorter ones hold more than `most` bytes, each at least [`STRING_LEAST`]. An empty one is clean.
///
/// The shortest are read first, so that an id, a folder or a name is read however much work a long
/// text beside it takes. One whose escapes stand in more than [`WORK`] layers is held, also where it
/// could be read to its end alone: beside others it would cost as many times the bytes of all.
///
/// A string that is the data of an image or a document says so nowhere itself, so it is told by the text around it that
/// no pattern is looked for in it.
pub(super) fn by_strings(
    text: &[u8],
    finder: &dyn Finder,
    mut most: usize,
    mut left: usize,
) -> Option<Vec<(Token, Masked)>> {
    let mut strings = tokens(text)?;
    strings.sort_by_key(|token| token.at.len());
    let data = data_in(text);
    let mut found: Vec<(Token, Masked)> = Vec::new();
    for token in strings {
        if token.at.is_empty() {
            continue;
        }
        let Some(rest) = most.checked_sub(token.at.len().max(STRING_LEAST)) else {
            found.push((token, Masked::Held(Held::unread())));
            continue;
        };
        most = rest;
        let share = Share {
            least: WORK_LEAST,
            layers: WORK,
            left: &mut left,
        };
        let is_data = data.binary_search_by_key(&token.at.start, |data| data.start);
        let known = KnownAlone(finder);
        let finder = if is_data.is_ok() { &known } else { finder };
        let masked = mask_within(&text[whole(text, &token)], finder, share);
        if masked != Masked::Clean {
            found.push((token, masked));
        }
    }
    found.sort_by_key(|(token, _)| token.at.start);
    Some(found)
}
