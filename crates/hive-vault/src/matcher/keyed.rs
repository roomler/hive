//! The keyed fingerprints of the matcher: the key, the tag of a form at its place and the anchor of
//! a value.
//!
//! - **The key** is 32 random bytes, made with the first value that the vault fingerprints. It is
//!   kept by the store as a value is, in an entry of the store of the values on the node that no
//!   handle can name, beside them and never in a plain file: the store of the vault (b29-store)
//!   builds that entry. Where the key is missing, the matcher fails closed: the sanitizer holds
//!   texts back until `hive secrets check` has made every fingerprint again under a new key
//!   ([`super`], without its key).
//! - **The tag** of a form at its place in the table ([`Form::place`]) is the first 16 bytes of
//!   SHA-256 of the text `hive-vault place tag`, the place as one byte and the 32 bytes of
//!   HMAC-SHA-256 of the form's bytes under the key: one block of SHA-256, of a length that never
//!   changes. HMAC is written here on `sha2` as RFC 2104 gives it and held by the test vectors of
//!   RFC 4231. A tag is bound to its place, so two forms of the same bytes at two places have two
//!   tags, and two tags are equal only at one place and for the same bytes, but by a chance of one
//!   in 2^128. The matcher takes the HMAC of the bytes of one length once, and binds it to each
//!   place that it confirms.
//! - **The anchor** of a value is [`ANCHOR_BITS`] bits of a keyed mix of its window
//!   ([`super::window`]): two multiplications of 64 bits, each of two words that the window
//!   decides, under four words drawn from the key with SHA-256. It is no sum of a part for each
//!   byte, as a rolling hash is, so no part of a window can be solved for alone. It is no
//!   cryptographic function either, and needs to be none: the 24 bits that it keeps of a window of
//!   86 are too few to name one ([`super`], what the prints give).
//!
//! The key, its pads, every digest taken of it and every HMAC of a form are wiped from memory when
//! they are dropped, and the states of SHA-256 wipe themselves (the feature `zeroize` of `sha2`).

use sha2::{Digest as _, Sha256};
use zeroize::Zeroize as _;

use super::forms::Form;
use super::window;

/// The bits of the mix of a window that an anchor keeps.
pub const ANCHOR_BITS: u32 = 24;

/// The length of a block of SHA-256, in bytes, to which HMAC pads its key.
const BLOCK: usize = 64;

/// The words of the key that the mix of a window takes.
const MIX: usize = 4;

/// The text that the words of the mix are drawn under, beside the key, so that no digest of them is
/// a digest that the tag also takes.
const MIXING: &[u8] = b"hive-vault anchor mix";

/// The text that the tag of a form at its place is taken under, before the place and the HMAC of
/// its bytes, so that no digest of them is a digest that the words of the mix or HMAC also take.
const BINDING: &[u8] = b"hive-vault place tag";

/// The text that the id of a key is taken under, before the HMAC of the same text, so that no
/// digest of them is a tag, whose text and place come first.
const NAMING: &[u8] = b"hive-vault key id";

/// The text that stands before the prints of a matcher handed over in the HMAC that goes with them,
/// so that it is the HMAC of no form of a value.
const HANDING: &[u8] = b"hive-vault handed matcher";

// The text, the place and the HMAC fit one block of SHA-256, which holds 55 bytes of a message
// beside its padding and its length.
const _: () = assert!(BINDING.len() + 1 + 32 <= BLOCK - 9, "a tag takes one block");

/// The key of the matcher of a vault.
///
/// It holds the two states of HMAC-SHA-256 that the key begins, the inner and the outer, so that an
/// HMAC hashes its bytes and one block more, the words of the mix of the anchor drawn from it, and
/// its bytes, which a matcher that is handed to a process of Hive is made of again
/// ([`super::Matcher::handed`]), all in one allocation that a move of the key does not copy. Its
/// `Debug` shows nothing of it, and a drop wipes it.
pub struct MatchKey {
    held: Box<Held>,
}

/// What a key holds.
struct Held {
    bytes: [u8; 32],
    inner: Sha256,
    outer: Sha256,
    mix: [u64; MIX],
}

impl MatchKey {
    /// The key of these bytes. The bytes given are wiped; a copy that the caller keeps is the
    /// caller's to wipe.
    pub fn from_bytes(mut bytes: [u8; 32]) -> Self {
        // Filled where it stands, so that no move leaves a copy of the bytes behind.
        let mut held = Box::new(Held {
            bytes: [0; 32],
            inner: Sha256::new(),
            outer: Sha256::new(),
            mix: [0; MIX],
        });
        held.bytes.copy_from_slice(&bytes);
        let Held {
            inner, outer, mix, ..
        } = &mut *held;
        pads(&bytes, inner, outer);
        draw(&bytes, mix);
        bytes.zeroize();
        Self { held }
    }

    /// The tag of the form `form` whose bytes are `bytes`: the HMAC of the bytes bound to the
    /// place of the form. The HMAC is wiped.
    pub fn tag(&self, form: Form, bytes: &[u8]) -> [u8; 16] {
        let mut mac = self.mac(bytes);
        let tag = bind(form.place(), &mac);
        mac.zeroize();
        tag
    }

    /// The id of the key, which `known.json` keeps beside the prints taken under it, so that prints
    /// taken under another key are told and never matched: the first 16 bytes of SHA-256 of
    /// [`NAMING`] and the HMAC of [`NAMING`] under the key. It gives nothing of the key. The HMAC
    /// and the digest are wiped.
    pub fn id(&self) -> [u8; 16] {
        let mut mac = self.mac(NAMING);
        let mut digest: [u8; 32] = Sha256::new()
            .chain_update(NAMING)
            .chain_update(mac)
            .finalize()
            .into();
        mac.zeroize();
        let mut id = [0; 16];
        id.copy_from_slice(&digest[..16]);
        digest.zeroize();
        id
    }

    /// The bytes that the key was made of.
    pub(super) fn bytes(&self) -> &[u8; 32] {
        &self.held.bytes
    }

    /// What goes with the text of the prints of a matcher that is handed over, and holds that it came
    /// whole: HMAC-SHA-256 of [`HANDING`] and the text under the key.
    pub(super) fn seal(&self, prints: &[u8]) -> [u8; 32] {
        let inner = self.held.inner.clone().chain_update(HANDING);
        finish(inner, self.held.outer.clone(), prints)
    }

    /// HMAC-SHA-256 of `bytes` under the key, all 32 bytes: the caller's to wipe.
    pub(super) fn mac(&self, bytes: &[u8]) -> [u8; 32] {
        finish(self.held.inner.clone(), self.held.outer.clone(), bytes)
    }

    /// The anchor of a value whose last 12 bytes are `tail`.
    pub fn anchor(&self, tail: &[u8; window::TAIL]) -> u32 {
        let mut window = window::of_tail(tail);
        let anchor = self.anchor_of(window);
        window.zeroize();
        anchor
    }

    /// The anchor of `window`, the bits that [`window`] reads.
    #[inline]
    pub(super) fn anchor_of(&self, window: u128) -> u32 {
        mix(&self.held.mix, window)
    }

    /// Wipes the key: its bytes, the words of the mix, and the states of HMAC, which wipe
    /// themselves as they are dropped. A key wiped is a key of nothing.
    pub(super) fn wipe(&mut self) {
        self.held.bytes.zeroize();
        self.held.mix.zeroize();
        self.held.inner = Sha256::new();
        self.held.outer = Sha256::new();
    }

    /// Whether the key is wiped: its bytes and its words are zero, and its states are those of no
    /// key.
    #[cfg(test)]
    pub(super) fn is_wiped(&self) -> bool {
        let empty: [u8; 32] = Sha256::new().finalize().into();
        let state = |state: &Sha256| -> [u8; 32] { state.clone().finalize().into() };
        self.held.bytes == [0; 32]
            && self.held.mix == [0; MIX]
            && state(&self.held.inner) == empty
            && state(&self.held.outer) == empty
    }
}

impl Drop for MatchKey {
    fn drop(&mut self) {
        self.wipe();
        #[cfg(test)]
        super::watch::dropped("key", self.is_wiped());
    }
}

impl core::fmt::Debug for MatchKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("MatchKey(..)")
    }
}

/// The high and the low half of the product of `a` and `b`, joined by exclusive or.
#[inline]
fn fold(a: u64, b: u64) -> u64 {
    let product = u128::from(a) * u128::from(b);
    (product as u64) ^ ((product >> 64) as u64)
}

/// The anchor of `window` under the words `words`: two multiplications, each of two words that
/// the window decides, and the highest [`ANCHOR_BITS`] bits of the second.
#[inline]
fn mix(words: &[u64; MIX], window: u128) -> u32 {
    let (low, high) = (window as u64, (window >> 64) as u64);
    let first = fold(low ^ words[0], high ^ words[1]);
    let second = fold(first ^ words[2], low.rotate_left(32) ^ words[3]);
    (second >> (64 - ANCHOR_BITS)) as u32
}

/// Begins the two states of HMAC-SHA-256 under `key`: `inner` after the key padded with `0x36`,
/// `outer` after the key padded with `0x5c`. A key longer than a block is its digest first (RFC
/// 2104). The block and the pads are wiped.
fn pads(key: &[u8], inner: &mut Sha256, outer: &mut Sha256) {
    let mut block = [0u8; BLOCK];
    if key.len() > BLOCK {
        let mut digest: [u8; 32] = Sha256::digest(key).into();
        block[..32].copy_from_slice(&digest);
        digest.zeroize();
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut pad = [0u8; BLOCK];
    for (pad, byte) in pad.iter_mut().zip(&block) {
        *pad = byte ^ 0x36;
    }
    inner.update(pad.as_slice());
    for (pad, byte) in pad.iter_mut().zip(&block) {
        *pad = byte ^ 0x5c;
    }
    outer.update(pad.as_slice());
    pad.zeroize();
    block.zeroize();
}

/// HMAC-SHA-256 of `message`, from the two states that its key began. The inner digest is wiped.
fn finish(mut inner: Sha256, mut outer: Sha256, message: &[u8]) -> [u8; 32] {
    inner.update(message);
    let mut digest: [u8; 32] = inner.finalize().into();
    outer.update(digest.as_slice());
    digest.zeroize();
    outer.finalize().into()
}

/// The tag at `place` of a form whose HMAC is `mac`: the first 16 bytes of SHA-256 of
/// [`BINDING`], the place and the HMAC. The state that holds the HMAC wipes itself, and the
/// digest is wiped.
#[inline]
pub(super) fn bind(place: u8, mac: &[u8; 32]) -> [u8; 16] {
    let mut digest: [u8; 32] = Sha256::new()
        .chain_update(BINDING)
        .chain_update([place])
        .chain_update(mac)
        .finalize()
        .into();
    let mut tag = [0; 16];
    tag.copy_from_slice(&digest[..16]);
    digest.zeroize();
    tag
}

/// HMAC-SHA-256 of `message` under `key`, of any length: the function that the test vectors of
/// RFC 4231 hold.
#[cfg(test)]
pub(super) fn hmac(key: &[u8], message: &[u8]) -> [u8; 32] {
    let (mut inner, mut outer) = (Sha256::new(), Sha256::new());
    pads(key, &mut inner, &mut outer);
    finish(inner, outer, message)
}

/// Draws the words of the mix under `key`: the words of SHA-256 of the text [`MIXING`], the key and
/// a count, eight bytes each, read little-endian. Each digest is wiped.
fn draw(key: &[u8; 32], mix: &mut [u64; MIX]) {
    for (count, words) in (0u8..).zip(mix.chunks_mut(4)) {
        let mut hash = Sha256::new();
        hash.update(MIXING);
        hash.update(key);
        hash.update([count]);
        let mut digest: [u8; 32] = hash.finalize().into();
        let (eights, _) = digest.as_chunks::<8>();
        for (word, eight) in words.iter_mut().zip(eights) {
            *word = u64::from_le_bytes(*eight);
        }
        digest.zeroize();
    }
}
