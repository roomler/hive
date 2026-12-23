//! The matcher for known values: every value that a vault holds, in plain, base64, URL-encoded
//! and hexadecimal form, found in one pass over a text, given back as spans and handle names
//! (`docs/concepts/sanitizer.md`, how a secret is recognised). This is a pure core of the nightly
//! mutation lane (B23).
//!
//! # What it keeps
//!
//! It keeps no value. When a value is stored, or `hive secrets check` reads it again, the vault
//! takes each of the 13 forms of the table ([`Form::ALL`]) and keeps of each a fingerprint
//! ([`Known::prints_of`]): the length of the form, the tag of the whole form at its place in the
//! table, and the anchor of the value. The tag is 128 bits of SHA-256 of a fixed text, the place and the HMAC-SHA-256 of the
//! form under the key of the vault's matcher ([`MatchKey::tag`]), so that two forms of the same
//! bytes, as the two cases of the hexadecimal form are for a value of digits, have two tags. The
//! anchor is [`keyed::ANCHOR_BITS`] bits of a keyed mix of the value's window ([`window`]): 86 bits
//! of its last 12 bytes, which every form holds, so that every form of a value carries the same
//! anchor.
//!
//! # What the prints give
//!
//! - **Without the key, within one value, three counts and none of its bytes.** The tags and the
//!   anchor are all taken under the key, and every value has 13 prints. The length of each print
//!   is that of its form, so the prints show anyone the value's length, how many of its bytes a URL
//!   encoder escapes, by how much longer its URL forms are, and how many spaces it holds, by how
//!   much shorter its URL forms with `+` are than those with `%20`. `ab /efgh ijk` has URL forms of
//!   18 bytes and of 14 with `+`; `UUUUUUUUUUUU` and `abcdefghijkl` have prints of the same forms
//!   and the same lengths. No two tags of one value are equal, also where two of its forms are the
//!   same bytes, so the prints show nothing of which of its forms coincide. Tests hold these, and
//!   that the count and the lengths follow from those three counts alone.
//! - **Without the key, across values, the forms that they share and the bits that their anchor
//!   leaves off.** Two values have equal tags at a place where that form of the two is the same
//!   bytes, and at no other place:
//!   - the same value under two handles, at every place;
//!   - values that differ only in bits that a form of base64 leaves off at its ends, at the place
//!     of that form: `abcdefghijkl` and `1bcdefghijkl` at the two places of base64 at offset 1,
//!     which leaves off the first 4 bits of a value;
//!   - values shifted by 2 or 4 bits against each other, where their bits repeat so that the shift
//!     leaves such a form the same bytes: `UUUUUUUUUUUU` and `UUUUUUUUUUUW` at the four places of
//!     base64 at offsets 1 and 2.
//!
//!   Two values whose last 12 bytes differ only in the bits that the window leaves off, the 6
//!   highest of the first and the 4 lowest of the last, have the same anchor, as `abcdefghijkl` and
//!   `qbcdefghijko` do, and any two values have the same anchor by a chance of 1 in 2^24. Tests
//!   hold each of these, and that two values share a tag only at a place where a form is the same
//!   bytes, as a property.
//! - **With the key, a value only by a search of the whole value.** A reader of the matcher's
//!   memory holds the key. A candidate for a value is known only by the tag of a whole form, and
//!   the anchor does not narrow the search to a part of the value. The prints of a value hold its
//!   one anchor, 24 bits of its window and no more, so at least 2^46 printable windows (2^62 of
//!   any bytes) lie behind it. The anchor is a non-linear mix, so no part of the window can be
//!   solved for alone, as a sum of a part for each byte can be, half against half. A test runs
//!   that search by halves against the prints and finds no candidate. What the anchor spares a
//!   searcher is the tag of each candidate that it rules out.
//! - **The key is kept by the store as a value is**, in an entry of the store of the values that
//!   no handle can name, beside them and never in a plain file, so that whoever reads the key
//!   could read the values as well. The store of the vault (b29-store) builds that entry.
//!
//! In memory, each form is wiped once it is tagged and each HMAC once it is bound, and the key, the
//! anchors, the tags and the bitmap are wiped when the matcher is dropped.
//!
//! # Where it goes
//!
//! A process of Hive that holds no vault, as the keeper of a launched session does, is handed the
//! matcher by the daemon ([`Matcher::handed`]): the bytes of the key, the prints, and an HMAC of
//! the prints under the key, over the channel that the process reads its specification from. They go
//! into no argument, no environment and no file, since whoever reads them can test a guess of a whole
//! value. The bytes are wiped when they are dropped, and [`Matcher::from_handed`] makes a matcher of
//! them that finds what the first one finds, and none of any other bytes, one of them changed or
//! prints taken out among them. A process that is given no matcher so has nothing to search a text
//! with, and holds the text. The copy is one of its moment: a value that is stored or changed later
//! is found once the matcher is handed again.
//!
//! # Without its key
//!
//! Where the key is missing, the prints cannot be read, and no matcher is made: the vault never
//! gives [`Matcher::empty`] in its place. The sanitizer then holds back every text that it would
//! have sent, as it does where the matcher cannot run, until `hive secrets check` has made the
//! prints again under a new key. [`crate::vault::Vault::matcher`] builds that: it makes no matcher
//! either where the prints were taken under another key, or where a guarded value has none.
//!
//! # How it finds
//!
//! One pass reads the text in the four ways of [`window`], each giving at each place the window
//! that a form ending there would hold. The anchor of each window is taken, and a bitmap of 64
//! Kibit, indexed by the low 16 bits of the anchors, is the first filter. An anchor that passes it
//! is looked up in the anchors, sorted, and for each form of that anchor that the way of reading
//! reads, the bytes that end at the place and are as long as the form are tagged at the place of
//! the form: their HMAC is taken once for each length and bound to the place of each form. A tag
//! equal to the form's is a hit. The tag is 128 bits, so a hit is the form itself, as exactly as a
//! comparison of bytes: no hit is read again against the value, and the store of the value is
//! never asked while a text is matched.
//!
//! The filter lets through a window that holds no value at a rate set by the count of values, `n`:
//! the bitmap about `n` windows in 65,536 to the search of the anchors, and the anchors about `n`
//! in 2^24 to a tag, which then costs an HMAC for each length of the value's forms that the way
//! of reading reads, one to three, and one block of SHA-256 for each of those forms. A text gives
//! one window for each byte as it is, three more where it reads as base64, and one more each where
//! it reads as hexadecimal or as URL-encoded. With a hundred values, a megabyte with no value in it
//! costs fewer than a hundred HMACs: a test counts 15 in a text of words, 37 in one of hexadecimal
//! digits and 57 in one of base64.
//!
//! A hit is one form found at one place in the text. Every form is found wherever it is, also
//! where hits overlap, and where forms of a value are the same bytes, each of them is a hit.
//!
//! # What it gives its caller
//!
//! [`Matcher::find`] gives spans and nothing else: for each handle, one span for each run of its
//! hits that overlap, their union, after each hit whose form is base64 is widened by 3 characters
//! on each side, cut at the start and the end of the text. The widening is the same at every
//! offset in a group of three bytes: it takes in the whole groups of four characters that the
//! value would cover at any of the three offsets. The form of a value starts 0, 2 or 3 characters
//! into its first group, by its offset, and its last group ends 0, 2 or 3 characters after its
//! form, by its offset and its length, and each count is reached at one of the offsets, so 3 on
//! each side takes in the groups of every offset for a value of any length. A character beside the
//! form that holds bits of the value is taken in, also where a line break of one or two characters
//! lies between it and the form, or where it is escaped, as `%2F` in a URL, as a test holds; a
//! longer break or escape leaves it beside the span. The cost is up to 3 characters of the text on
//! each side of an occurrence in base64, a quote or a colon among them, hidden with it. The spans
//! of one handle never overlap, and they come ordered by their start, their end and their handle.
//!
//! The matcher judges one text. Where the text ends inside a group of the value, as at the edge of
//! a chunk of a stream, the characters of that group beyond the edge are not in the span, and one
//! of them can hold up to 4 bits of the value: no widening can take them in. A caller that matches
//! a stream carries over from each chunk a tail of at least the longest form of any handle and the
//! widening ([`Matcher::longest`]), and matches the tail and the next chunk as one text, so that a
//! value cut by the edge is found whole and nothing beside its span holds a bit of it. The stream
//! sanitizer of B29 is built that way.
//!
//! It never gives a single hit or the form that hit: the hits of one occurrence can show how a
//! value repeats, which its prints do not. In base64 at the start of a stream, `UUUUUUUUUUUU` gives
//! three hits that overlap where `abcdefghijkl` gives one, and the forms found at one place show
//! which forms of the value are the same bytes. Its caller, the sanitizer, passes on the spans and
//! their handles, which is all that it gets.
//!
//! Nor does the extent of a span tell at which offset a value was found. A value whose bits repeat
//! every 2 or 4 bits, apart from bits that a form leaves off at its ends, as those of
//! `UUUUUUUUUUUU` and of 12 bytes 0xaa do, is found at more than one offset in one occurrence: its
//! forms at two offsets are the same bytes, or its form at one offset lies within its form at
//! another. Each of its hits lies within the characters of its form at the offset where it is, and
//! each is widened alike, so its span is that of a value whose bits do not repeat. In
//! `data:`, the base64 of the value after 0, 1 or 2 zero bytes and before three, and `;`, each of
//! `UUUUUUUUUUUU`, 0xaa repeated 12 times, `abcdefghijkl`, `abababababab` and `qwertyuiopas` gives
//! the span from 2 to 24, from 4 to 25 and from 5 to 26, in both alphabets, as a test holds.
//!
//! One difference remains, where the bytes beside an occurrence continue the repeat of its value.
//! A character beside its form then holds the bits that the value's own characters hold, and the
//! text holds a form of the value a character further on: in the base64 of `UUUUUUUUUUUU` after
//! the byte `A` and before `P`, its form at offset 1 is the characters 2 to 17 of the stream's
//! encoding, and characters 1 and 17 are `V` as its own are, so that its form at offset 0 lies at
//! 1 and at 2. Its span reaches a character further on each side than that of
//! `abcdefghijkl` between the same bytes, 3 to 26 against 4 to 25 within `data:` and `;`, as a
//! test holds. No print can close it: the characters there are the bytes of a form of the value,
//! which a matcher of forms finds wherever they are, and what would tell that they are no
//! occurrence is where the groups of the text begin, which a text does not say.
//!
//! # What it does not find
//!
//! - A value shorter than [`MIN_LEN`] bytes is not guarded: it would match too much that is no
//!   secret. The vault says so when such a value is stored, and delivers it by brokered connection
//!   alone.
//! - A value broken across lines, as base64 in a mail is, or split between the chunks of a stream
//!   that reach the matcher one at a time, and the characters of a group of base64 that lie beyond
//!   the edge of a chunk. A caller that matches a stream carries over a tail of each chunk to the
//!   next, as what it gives its caller says.
//! - A value URL-encoded in another way than the forms: by an encoder that keeps `/` or `*!'()` as
//!   they are, or that encodes `~`.
//! - A value written inside a string of JSON with escapes, such as `\/`, `\"` or `é`.

pub mod forms;
pub mod keyed;
pub mod known;
pub mod window;

#[cfg(test)]
mod tests;

/// What the matcher tells its tests as it runs, on the thread that runs it: what each drop of a key
/// or of a matcher left, and how many HMACs a pass took. It is built for the tests alone.
#[cfg(test)]
mod watch {
    use std::cell::{Cell, RefCell};

    thread_local! {
        static DROPS: RefCell<Vec<(&'static str, bool)>> = const { RefCell::new(Vec::new()) };
        static TAGS: Cell<usize> = const { Cell::new(0) };
    }

    /// A drop of `what` ended, and left it wiped or not.
    pub fn dropped(what: &'static str, wiped: bool) {
        DROPS.with_borrow_mut(|drops| drops.push((what, wiped)));
    }

    /// The drops since the last call, taken out.
    pub fn drops() -> Vec<(&'static str, bool)> {
        DROPS.take()
    }

    /// A pass took an HMAC of the bytes of a text.
    pub fn tagged() {
        TAGS.set(TAGS.get() + 1);
    }

    /// The HMACs taken since the last call.
    pub fn tags() -> usize {
        TAGS.replace(0)
    }
}

use std::collections::BTreeSet;

use hive_core::handle::Handle;
use zeroize::{Zeroize as _, Zeroizing};

pub use forms::Form;
pub use keyed::MatchKey;
pub use known::{Known, Print, TooShort};

use window::{Reader, Reading};

/// The shortest value that the matcher guards, in bytes: the bytes that its window is read from.
pub const MIN_LEN: usize = window::TAIL;

/// The shortest form of a value of [`MIN_LEN`] bytes, in bytes.
pub const ANCHOR: usize = window::TAIL;

/// The words of 64 bits of the bitmap of the anchors: 64 Kibit, one for each value of the low 16
/// bits of an anchor.
const BITMAP_WORDS: usize = 1 << 10;

/// How many characters a span reaches beyond a hit of base64 on each side, whatever its offset: the
/// most that the whole groups of four characters of a value reach beyond its form at any of the
/// three offsets in a group of three bytes. The form starts at the first whole character after the
/// value's first `8 * offset` bits, 0, 2 or 3 characters into the group, and the last group ends
/// 0, 2 or 3 characters after the form, by where the value's last bit falls.
const REACH: usize = 3;

/// Where a text holds a known value, as [`Matcher::find`] gives it: the union of a run of hits of
/// one handle that overlap, each hit of base64 widened by 3 characters on each side, which takes in
/// the whole groups of four characters of the value at any offset. It says nothing of a single hit,
/// of the form that hit or of its offset.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Span {
    /// The first byte of the span.
    pub start: usize,
    /// The byte after its last.
    pub end: usize,
    /// The handle of the value.
    pub handle: Handle,
}

/// One hit: the bytes of one form of a known value, found in a text. It never leaves the matcher,
/// which gives only spans: the form that hit, and the bytes of a single hit, can show how the value
/// repeats.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Hit {
    /// The first byte of the form.
    start: usize,
    /// The byte after its last.
    end: usize,
    /// The handle of the value.
    handle: Handle,
    /// The form.
    form: Form,
}

impl Hit {
    /// The span of the hit alone in a text of `len` bytes. Where its form is base64, it reaches
    /// [`REACH`] characters further on each side, whatever the offset of the form, so that it takes
    /// in the whole groups of four characters that the value would cover at any of the three
    /// offsets and does not tell which of them hit; it is cut at the start and the end of the text.
    /// A form of any other kind is its own span.
    fn widened(&self, len: usize) -> Span {
        let (start, end) = match self.form {
            Form::Base64 { .. } => (
                self.start.saturating_sub(REACH),
                (self.end + REACH).min(len),
            ),
            Form::Plain | Form::Url { .. } | Form::Hex { .. } => (self.start, self.end),
        };
        Span {
            start,
            end,
            handle: self.handle.clone(),
        }
    }
}

/// The matcher of the values that one vault holds on its node.
pub struct Matcher {
    key: MatchKey,
    /// The prints, ordered by anchor, then by length.
    prints: Vec<Print>,
    /// The anchor of each print, in the same order, for the search.
    anchors: Vec<u32>,
    /// One bit for each value of the low 16 bits of an anchor.
    bitmap: Box<[u64; BITMAP_WORDS]>,
    handles: usize,
    longest: usize,
}

/// A matcher as bytes, for the one process of Hive that it is handed to: the key, the HMAC of the
/// prints under it ([`MatchKey`]), and the prints as `known.json` holds them. Its `Debug` shows nothing of it, and a drop wipes it.
pub struct Handed(Zeroizing<Vec<u8>>);

impl Handed {
    /// The bytes, for the channel of that process and for nothing else.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl core::fmt::Debug for Handed {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Handed(..)")
    }
}

impl Matcher {
    /// A matcher that finds nothing: for a vault that holds no guarded value. It is never given in
    /// place of a matcher that could not be loaded.
    pub fn empty() -> Self {
        Self::of(MatchKey::from_bytes([0; 32]), Known::default())
    }

    /// The matcher of the fingerprints `known`, taken under `key`.
    pub fn of(key: MatchKey, known: Known) -> Self {
        let mut prints = known.into_prints();
        prints.sort_by_key(|print| (print.anchor, print.len));
        let anchors: Vec<u32> = prints.iter().map(|print| print.anchor).collect();
        let mut bitmap = Box::new([0u64; BITMAP_WORDS]);
        for &anchor in &anchors {
            let (word, bit) = place(anchor);
            bitmap[word] |= bit;
        }
        let handles = prints
            .iter()
            .map(|print| &print.handle)
            .collect::<BTreeSet<_>>()
            .len();
        let longest = prints.iter().map(reach).max().unwrap_or(0);
        Self {
            key,
            prints,
            anchors,
            bitmap,
            handles,
            longest,
        }
    }

    /// The matcher as bytes that a process of Hive makes it of again, and nothing else is given
    /// ([`crate::matcher`], where it goes).
    pub fn handed(&self) -> Handed {
        let prints = Zeroizing::new(Known::text_of(Some(self.key.id()), &self.prints));
        // Written into bytes that stand already, so that no growth leaves a copy of the key behind.
        let mut bytes = Zeroizing::new(vec![0; 64 + prints.len()]);
        let (key, rest) = bytes.split_at_mut(32);
        key.copy_from_slice(self.key.bytes());
        let (seal, rest) = rest.split_at_mut(32);
        seal.copy_from_slice(&self.key.seal(&prints));
        rest.copy_from_slice(&prints);
        Handed(bytes)
    }

    /// The matcher of the bytes that [`Matcher::handed`] gave, whole and as they were, or `None`
    /// for any others. Whoever is given `None` guards nothing, and has to hold what it would have
    /// searched: an empty matcher in its place would say of every text that it holds no value. The
    /// bytes given are the caller's to wipe.
    pub fn from_handed(bytes: &[u8]) -> Option<Self> {
        let (key, rest) = bytes.split_first_chunk::<32>()?;
        let (seal, prints) = rest.split_first_chunk::<32>()?;
        let key = MatchKey::from_bytes(*key);
        if key.seal(prints) != *seal {
            return None;
        }
        Some(Self::of(key, Known::from_text(prints)?))
    }

    /// The most bytes that a form of a guarded value takes in a text, with the characters that its
    /// span reaches beside it, and 0 for a matcher that guards none.
    ///
    /// It counts the bytes of the form and not those of a text that writes it with escapes, in which
    /// a value takes more, six for each of its own in a string of JSON. Whoever searches such a text,
    /// or keeps a tail of a stream of it, counts these bytes once the escapes are taken out.
    pub fn longest(&self) -> usize {
        self.longest
    }

    /// Where `text` holds a known value in any form: for each handle, one span for each run of its
    /// hits that overlap, each hit of base64 widened first by 3 characters on each side
    /// ([`crate::matcher`], what it gives its caller), ordered by start, end and handle. The spans
    /// of one handle never overlap.
    pub fn find(&self, text: &[u8]) -> Vec<Span> {
        let mut spans: Vec<Span> = self
            .scan(text)
            .iter()
            .map(|hit| hit.widened(text.len()))
            .collect();
        spans
            .sort_unstable_by(|a, b| (&a.handle, a.start, a.end).cmp(&(&b.handle, b.start, b.end)));
        // One pass joins each span to the last of its handle where they overlap.
        let mut joined: Vec<Span> = Vec::with_capacity(spans.len());
        for span in spans {
            match joined.last_mut() {
                Some(last) if last.handle == span.handle && span.start < last.end => {
                    last.end = last.end.max(span.end);
                }
                _ => joined.push(span),
            }
        }
        joined
            .sort_unstable_by(|a, b| (a.start, a.end, &a.handle).cmp(&(b.start, b.end, &b.handle)));
        joined
    }

    /// The hits in `text`, one for each start, end and handle, ordered by them, each naming the
    /// first form in the table of those that are its bytes: for the tests, which hold the forms.
    #[cfg(test)]
    fn hits(&self, text: &[u8]) -> Vec<Hit> {
        let mut hits = self.scan(text);
        hits.sort_by(|a, b| (a.start, a.end, &a.handle).cmp(&(b.start, b.end, &b.handle)));
        // A form is found once for each way of reading that reaches it, and forms of a value that
        // are the same bytes are each found. The sort keeps the order in which they were found, so
        // the first of them in the table comes first at one start, end and handle, and is kept.
        hits.dedup_by(|later, kept| {
            (later.start, later.end, &later.handle) == (kept.start, kept.end, &kept.handle)
        });
        hits
    }

    /// Every hit of every form in `text`, in the order found: a form once for each way of reading
    /// that reaches it, and each of the forms of a value that are the same bytes.
    fn scan(&self, text: &[u8]) -> Vec<Hit> {
        let mut hits = Vec::new();
        if self.prints.is_empty() {
            return hits;
        }
        let mut reader = Reader::default();
        for (at, &byte) in text.iter().enumerate() {
            reader.read(byte);
            let end = at + 1;
            if let Some(window) = reader.plain(&text[..end]) {
                self.look(Reading::Plain, window, text, end, &mut hits);
            }
            if reader.escaped()
                && let Some(window) = window::url(text, end)
            {
                self.look(Reading::Url, window, text, end, &mut hits);
            }
            if let Some(window) = reader.hex(&text[..end]) {
                self.look(Reading::Hex, window, text, end, &mut hits);
            }
            if let Some(windows) = reader.base64(&text[..end]) {
                for window in windows {
                    self.look(Reading::Base64, window, text, end, &mut hits);
                }
            }
        }
        hits
    }

    /// How many handles it guards.
    pub fn handles(&self) -> usize {
        self.handles
    }

    /// Takes the anchor of `window`, read by `reading` at `end`, and where the bitmap passes it,
    /// confirms the forms of that anchor.
    #[inline]
    fn look(&self, reading: Reading, window: u128, text: &[u8], end: usize, hits: &mut Vec<Hit>) {
        let anchor = self.key.anchor_of(window);
        let (word, bit) = place(anchor);
        if self.bitmap[word] & bit != 0 {
            self.confirm(reading, anchor, text, end, hits);
        }
    }

    /// Adds to `hits` every form that `reading` reads whose anchor is `anchor` and whose tag is
    /// that of the bytes as long as the form that end at `end`, at the place of the form: the
    /// rare way, out of the loop. The HMAC of the bytes of one length is taken once, bound to the
    /// place of each form of that length, and wiped. No test can see that wipe: the HMAC lives on
    /// the stack of this call alone, which a test cannot read once the call has returned, so a
    /// change that left it out would pass every test.
    #[inline(never)]
    fn confirm(&self, reading: Reading, anchor: u32, text: &[u8], end: usize, hits: &mut Vec<Hit>) {
        let first = self.anchors.partition_point(|&other| other < anchor);
        let mut mac = [0u8; 32];
        let mut taken = None;
        for print in self.prints[first..]
            .iter()
            .take_while(|print| print.anchor == anchor)
            .filter(|print| reads(reading, print.form))
        {
            let Some(start) = end.checked_sub(print.len) else {
                continue;
            };
            if taken != Some(print.len) {
                mac = self.key.mac(&text[start..end]);
                #[cfg(test)]
                watch::tagged();
                taken = Some(print.len);
            }
            let mut tag = keyed::bind(print.form.place(), &mac);
            let hit = tag == print.tag;
            tag.zeroize();
            if hit {
                hits.push(Hit {
                    start,
                    end,
                    handle: print.handle.clone(),
                    form: print.form,
                });
            }
        }
        mac.zeroize();
    }

    /// Wipes the key, the anchors, the tags and the bitmap. A matcher wiped finds nothing.
    fn wipe(&mut self) {
        self.key.wipe();
        self.anchors.as_mut_slice().zeroize();
        for print in &mut self.prints {
            print.anchor.zeroize();
            print.tag.zeroize();
        }
        self.bitmap.as_mut_slice().zeroize();
    }

    /// Whether the matcher is wiped: its key, its anchors, its tags and its bitmap.
    #[cfg(test)]
    fn is_wiped(&self) -> bool {
        self.key.is_wiped()
            && self.anchors.iter().all(|&anchor| anchor == 0)
            && self
                .prints
                .iter()
                .all(|print| print.anchor == 0 && print.tag == [0; 16])
            && self.bitmap.iter().all(|&word| word == 0)
    }
}

impl Drop for Matcher {
    fn drop(&mut self) {
        self.wipe();
        #[cfg(test)]
        watch::dropped("matcher", self.is_wiped());
    }
}

impl core::fmt::Debug for Matcher {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Matcher")
            .field("handles", &self.handles)
            .field("prints", &self.prints.len())
            .finish_non_exhaustive()
    }
}

/// The bytes of a text that the span of one hit of `print` takes where nothing cuts it.
fn reach(print: &Print) -> usize {
    match print.form {
        // The length is what a file said.
        Form::Base64 { .. } => print.len.saturating_add(2 * REACH),
        Form::Plain | Form::Url { .. } | Form::Hex { .. } => print.len,
    }
}

/// Whether `reading` reads `form`.
fn reads(reading: Reading, form: Form) -> bool {
    matches!(
        (reading, form),
        (Reading::Plain, Form::Plain | Form::Url { .. })
            | (Reading::Url, Form::Url { .. })
            | (Reading::Hex, Form::Hex { .. })
            | (Reading::Base64, Form::Base64 { .. })
    )
}

/// The word of the bitmap and the bit within it of `anchor`: its low 16 bits.
fn place(anchor: u32) -> (usize, u64) {
    let low = (anchor & 0xffff) as usize;
    (low >> 6, 1 << (low & 63))
}
