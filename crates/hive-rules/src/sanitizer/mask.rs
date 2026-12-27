//! Masks a text: each value of a secret in it gives way to its handle, and each text that a pattern
//! found to the name of the pattern. This is a pure core of the nightly mutation lane (B23).
//!
//! # How it finds
//!
//! A value inside a string of JSON, of a program or of a shell stands there with escapes, and its
//! bytes are not the bytes of the value. So the text is read in layers: the text as it is, then the
//! text with its escapes taken out, and again while a layer still holds one. There are three kinds of
//! escape: those of a backslash, those of a percent sign, as an address or an id of a harness
//! writes them, and the two ways in which a shell writes a quotation mark between two of its kind.
//! Of each layer one kind is taken out at a time, in every order. So a value is found in JSON
//! inside a string of JSON, in an address inside an address, and in either inside the other, however
//! deep, by one rule.
//!
//! The text as it is is searched whole. Of a later layer only the bytes around the escapes that it
//! was made by are read, as far as the longest hit reaches ([`Finder::longest`]): a hit that
//! touches none of them stands in the layer before as the same bytes. The layers are made of the
//! parts of the text around its escapes alone ([`super::views`]), and each different one is read
//! once, however many orders give it. A clean text is taken apart in no other way, and is answered
//! with [`Masked::Clean`], so that whoever keeps it keeps the bytes that came.
//!
//! The work is bounded: a text whose layers are more than [`LAYERS`], one on the other, or hold
//! more than [`WORK`] times its bytes together, was not read to its end, and is held.
//!
//! # How it writes
//!
//! A hit of any layer is given back as the bytes of the text itself that it is made of, each escape
//! among them whole. What takes their place holds no character that JSON or a shell escapes, so it
//! stands in a string at any depth, and every byte beside it stays as it came. A handle with a sign
//! right beside it that could belong to one stands in brackets, so that it never reads as the handle
//! of another secret ([`handle_between()`]).
//!
//! In a JSON text ([`super::places`]) a hit is written inside the strings that it touches, the name
//! of a member among them, and never over what stands between them, and an escape of the text that
//! it cuts goes whole. A number that holds a value becomes a string. So a JSON text stays one. Of
//! JSON inside a string only the outer text is held to this.
//!
//! Every hit of the text that came is covered to its last byte, whatever else is found in it. A
//! known value gives way to its handle, and what a pattern found beside it, as the rest of a
//! connection string whose user has a handle, to the name of the pattern. So no handle takes the
//! cover from a pattern.
//!
//! What was written is then searched as the text was, since a handle and the text beside it can
//! make a value anew. A hit there widens what is covered, or where it stands in the words of a
//! handle alone, takes these away as well ([`BARE`]). So [`Masked::Rewritten`] is given only for a
//! text in which nothing is found, and masking it again changes nothing. Where that is not reached,
//! the text is held ([`Held`]).
//!
//! # What it does not find
//!
//! What its finder does not find in any layer: a value cut in two, one in another encoding, or one
//! that a program wrote with escapes of its own beside bare backslashes. And what a pattern finds in
//! the data of an image or a document ([`super::images`]), where a value is masked all the same. The
//! page of the sanitizer names these.

use std::collections::{BTreeMap, HashSet};
use std::hash::{BuildHasher, RandomState};
use std::ops::Range;

use hive_core::handle::SecretRef;

use super::ends::handle_between;
use super::images::data_in;
use super::margin::tightened;
use super::places::{Token, tokens};
use super::views::{Escapes, LONGEST, View, around};

/// What finds the values of secrets in bytes: the matcher of the vault, and the patterns.
///
/// It stands for a matcher that is open. Whoever has none, since the vault cannot be read now, makes
/// no finder in its place that finds nothing: a text would then be said to be clean that nobody
/// searched. It says itself that its text is unchecked.
pub trait Finder: Send + Sync {
    /// Where `text` holds a value. A hit is never empty and never reaches past the text, and
    /// whether bytes are found does not depend on what stands further from them than
    /// [`Finder::longest`].
    fn find(&self, text: &[u8]) -> Vec<Hit>;

    /// The most bytes that a form of a value takes as it is found, or 0 where nothing is found in any
    /// text, as where a vault guards no value. It counts the bytes of the form itself, and not those of
    /// a text that writes it with escapes, which are more: [`mask()`] takes those out first. Hits that
    /// overlap can be given as one, which is longer.
    fn longest(&self) -> usize;

    /// The one that finds the values with a handle alone, where this one finds others as well, such as
    /// what the patterns find ([`super::patterns::Together`]). What stands beside a value in base64 is
    /// told by asking for that value again, and only it is asked then: a pattern can reach a hundred
    /// times as far.
    fn known(&self) -> Option<&dyn Finder> {
        None
    }
}

/// Where a text holds a value, and of which secret.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Hit {
    /// The first byte.
    pub start: usize,
    /// The byte after the last.
    pub end: usize,
    /// The secret: its handle, or the pattern that found it.
    pub secret: SecretRef,
}

/// What [`mask()`] made of a text.
#[must_use]
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Masked {
    /// Nothing was found, and the text stands as it came.
    Clean,
    /// Something was found, and this takes the place of the text.
    Rewritten(Rewritten),
    /// The text was not read to its end or cannot be written over, and may hold a value. It is not to
    /// be stored or sent. Whoever asked says so to the person, with what it did instead and what is to
    /// be rotated: it never takes the text for a clean one, and never drops it without a word. A few
    /// signs, as a chain of escapes, can have the whole of a harmless text held.
    Held(Held),
}

/// A text with its values masked. The function that masks alone makes one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Rewritten {
    pub(super) text: Vec<u8>,
    pub(super) places: Vec<Place>,
}

impl Rewritten {
    /// The text.
    pub fn text(&self) -> &[u8] {
        &self.text
    }

    /// The text, for whoever keeps it.
    pub fn into_text(self) -> Vec<u8> {
        self.text
    }

    /// What was masked, in the order of the text. There is at least one.
    pub fn places(&self) -> &[Place] {
        &self.places
    }
}

/// One place that was masked. It holds no value.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Place {
    /// The bytes that it took in the text that came.
    pub was: Range<usize>,
    /// The bytes that stand there now.
    pub at: Range<usize>,
    /// The secrets whose values stood there. There is at least one.
    pub secrets: Vec<SecretRef>,
}

/// A text that is held: why, and what was found in it. It holds no value, and no place of one, whose
/// length would show.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Held {
    why: Why,
    found: Vec<SecretRef>,
}

impl Held {
    /// That of a text which nobody read, since it is longer than its door reads.
    pub(super) fn unread() -> Self {
        Self {
            why: Why::Size,
            found: Vec::new(),
        }
    }

    /// Why the text is held.
    pub fn why(&self) -> Why {
        self.why
    }

    /// The secrets whose values were found until then, each once, for whoever says what is to be
    /// rotated. There can be others in what was not read, and where there are none here, nothing says
    /// that the text holds a value.
    pub fn found(&self) -> &[SecretRef] {
        &self.found
    }
}

/// Why a text is held.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// It was not read to its end, for the bound of work: its escapes stand in more layers than
    /// [`LAYERS`], or the layers hold more than [`WORK`].
    Layers,
    /// It was not read, since it is larger than the 4 GiB whose places are counted, or than its door reads.
    Size,
    /// A value that was found stays in it: after [`ROUNDS`] rounds, or in the marks of JSON alone.
    Stays,
}

/// The most layers of escapes that are taken out of a text.
pub const LAYERS: usize = 16;

/// The most bytes that the different layers of a text hold together, as a multiple of its own, which
/// counts as [`WORK_LEAST`] bytes where it is shorter. What is searched again beside the values that
/// were found in them counts as well. A body with escapes of two kinds that stands six strings of JSON
/// deep holds 16 times its bytes at the most.
pub const WORK: usize = 32;

/// The bytes that a shorter text counts as, for its [`WORK`].
pub const WORK_LEAST: usize = 64 * 1024;

/// The most times that a text is written.
pub const ROUNDS: usize = 8;

/// What stands for a value where the words that name its secret would themselves hold a value.
pub const BARE: &str = "[masked]";

/// Masks each value that `finder` finds in `text`.
pub fn mask(text: &[u8], finder: &dyn Finder) -> Masked {
    mask_in(text, finder, usize::MAX)
}

/// The same for whoever has to answer soon: the layers of the text, and what is searched again in it, hold no
/// more than `most` bytes together, whatever its length allows.
pub(super) fn mask_in(text: &[u8], finder: &dyn Finder, mut most: usize) -> Masked {
    let share = Share {
        least: WORK_LEAST,
        layers: usize::MAX,
        left: &mut most,
    };
    mask_within(text, finder, share)
}

/// What the reading of one text may take, where it shares its work with others.
pub(super) struct Share<'a> {
    /// The bytes that a shorter text counts as, for its [`WORK`].
    pub(super) least: usize,
    /// The most layers that are read of a part of the text.
    pub(super) layers: usize,
    /// The bytes that the layers of all the texts may hold together.
    pub(super) left: &'a mut usize,
}

/// Masks as [`mask()`] does a text that shares its work with others. Where what they may take is used
/// up, a text that has an escape is held, and one without is read all the same, so that many short
/// strings take no more together than one text of their length.
pub(super) fn mask_within(text: &[u8], finder: &dyn Finder, mut share: Share<'_>) -> Masked {
    let mut found = Vec::new();
    match rewritten(text, finder, &mut found, &mut share) {
        Ok(None) => Masked::Clean,
        Ok(Some(rewritten)) => Masked::Rewritten(rewritten),
        Err(why) => Masked::Held(Held { why, found }),
    }
}

/// The text with its values masked, or `None` where it holds none, or why it is held. Each secret of
/// which a value is found goes into `found` once.
fn rewritten(
    text: &[u8],
    finder: &dyn Finder,
    found: &mut Vec<SecretRef>,
    share: &mut Share<'_>,
) -> Result<Option<Rewritten>, Why> {
    if u32::try_from(text.len()).is_err() {
        return Err(Why::Size);
    }
    let mut look = |text: &[u8]| {
        let mut hits = Vec::new();
        let read = search(text, finder, &mut hits, share);
        for hit in &hits {
            if !found.contains(&hit.secret) {
                found.push(hit.secret.clone());
            }
        }
        read.map(|()| hits)
    };
    let mut hits = look(text)?;
    if hits.is_empty() {
        return Ok(None);
    }
    let mut covers = Covers::over(text);
    let mut places = Vec::new();
    for _ in 0..ROUNDS {
        if !covers.take(hits, &places) {
            break;
        }
        let written = covers.write();
        hits = look(&written.text)?;
        if hits.is_empty() {
            return Ok(Some(written));
        }
        places = written.places;
    }
    Err(Why::Stays)
}

/// Adds to `hits` what `finder` finds in any layer of `text`, each hit as the bytes of the text
/// itself that it takes, also where the text cannot be read to its end. What its layers hold is
/// taken off what is left of `share`.
pub(super) fn search(
    text: &[u8],
    finder: &dyn Finder,
    hits: &mut Vec<Hit>,
    share: &mut Share<'_>,
) -> Result<(), Why> {
    let longest = finder.longest();
    if longest == 0 {
        return Ok(());
    }
    let bound = WORK.saturating_mul(text.len().max(share.least));
    let most = bound.min(share.left.saturating_add(text.len()));
    let mut layers = Layers {
        finder,
        longest,
        left: most,
        most: share.layers,
        key: RandomState::new(),
    };
    let read = layers.read(text, hits);
    without_those_of_data(text, hits);
    let took = (most - layers.left).saturating_sub(text.len());
    *share.left = share.left.saturating_sub(took);
    read?;
    for hit in hits {
        (hit.start, hit.end) = whole_characters(text, hit.start, hit.end);
    }
    Ok(())
}

/// Takes out of `hits` what a pattern found within the data of an image or a document in `text`, which is no writing of
/// a secret ([`super::images`]). What has a handle stays, and so does what reaches out of the data. The data is looked for
/// only where a pattern found something.
fn without_those_of_data(text: &[u8], hits: &mut Vec<Hit>) {
    if hits.iter().all(|hit| known(&hit.secret)) {
        return;
    }
    let data = data_in(text);
    hits.retain(|hit| {
        let after = data.partition_point(|data| data.start <= hit.start);
        let within = after.checked_sub(1).map(|last| &data[last]);
        known(&hit.secret) || within.is_none_or(|data| hit.end > data.end)
    });
}

/// Whether `finder` finds something in `text` as it is written, without its layers.
pub(super) fn finds(text: &[u8], finder: &dyn Finder) -> bool {
    let mut hits = finder.find(text);
    without_those_of_data(text, &mut hits);
    !hits.is_empty()
}

/// What another finder finds that has a handle, for a text that is the data of an image or a document.
pub(super) struct KnownAlone<'a>(pub(super) &'a dyn Finder);

impl Finder for KnownAlone<'_> {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        let mut hits = self.0.find(text);
        hits.retain(|hit| known(&hit.secret));
        hits
    }

    fn longest(&self) -> usize {
        self.0.longest()
    }

    fn known(&self) -> Option<&dyn Finder> {
        self.0.known()
    }
}

/// The reading of a text in layers.
struct Layers<'a> {
    finder: &'a dyn Finder,
    longest: usize,
    /// The bytes that further layers may hold, and that may be searched again beside a hit.
    left: usize,
    /// The most layers under one part.
    most: usize,
    /// What the layers are known again by: nobody can write two that it takes for the same.
    key: RandomState,
}

/// A layer of a part of a text: the view of the layer `of`, or of the part itself.
struct Layer {
    of: Option<usize>,
    view: View,
}

impl Layers<'_> {
    /// Adds to `hits` what is found in `text` and in every layer under it, each hit as the bytes of
    /// `text`.
    fn read(&mut self, text: &[u8], hits: &mut Vec<Hit>) -> Result<(), Why> {
        self.count(text)?;
        self.found(text, 0..text.len(), |hit| hits.push(hit))?;
        for (start, end) in around(text, self.reach().saturating_add(LONGEST * (LAYERS + 1))) {
            self.under(&text[start..end], start, hits)?;
        }
        Ok(())
    }

    /// Adds to `hits` what is found in the layers under `part`, which begins at the byte `from` of
    /// the text. The layers are made in steps, each of which takes the escapes of one kind out of a
    /// layer of the step before. What two orders give is one layer: whatever is found in it by the
    /// one is found by the other.
    fn under(&mut self, part: &[u8], from: usize, hits: &mut Vec<Hit>) -> Result<(), Why> {
        let mut layers: Vec<Layer> = Vec::new();
        let mut read = HashSet::new();
        let mut step = vec![None];
        for depth in 0.. {
            let made = layers.len();
            for &of in &step {
                for escapes in [Escapes::Backslash, Escapes::Percent, Escapes::Quotes] {
                    let text = of.map_or(part, |of: usize| &layers[of].view.text);
                    let Some(view) = View::of(text, escapes) else {
                        continue;
                    };
                    if depth == LAYERS {
                        return Err(Why::Layers);
                    }
                    if !read.insert(self.key.hash_one(&view.text)) {
                        continue;
                    }
                    if layers.len() == self.most {
                        return Err(Why::Layers);
                    }
                    self.count(&view.text)?;
                    for (start, end) in view.beside(self.reach()) {
                        self.found(&view.text, start..end, |mut hit| {
                            (hit.start, hit.end) = view.back(hit.start, hit.end);
                            let mut under = of;
                            while let Some(of) = under {
                                (hit.start, hit.end) = layers[of].view.back(hit.start, hit.end);
                                under = layers[of].of;
                            }
                            hit.start += from;
                            hit.end += from;
                            hits.push(hit);
                        })?;
                    }
                    layers.push(Layer { of, view });
                }
            }
            // No later step reads the layers of the step before: their escapes alone are asked for.
            for of in step.into_iter().flatten() {
                layers[of].view.text = Vec::new();
            }
            if layers.len() == made {
                break;
            }
            step = (made..layers.len()).map(Some).collect();
        }
        Ok(())
    }

    /// Gives `take` what is found in `part` of the layer `text`, whose bytes were counted. What is
    /// searched again beside a hit counts as well, and a hit for which nothing is left is given as it
    /// was found, so that its secret is named.
    fn found(
        &mut self,
        text: &[u8],
        part: Range<usize>,
        mut take: impl FnMut(Hit),
    ) -> Result<(), Why> {
        for mut hit in self.finder.find(&text[part.clone()]) {
            hit.start += part.start;
            hit.end += part.start;
            let Some(tight) = tightened(text, hit.clone(), self.finder, &mut self.left) else {
                take(hit);
                return Err(Why::Layers);
            };
            take(tight);
        }
        Ok(())
    }

    /// How far from an escape a hit that touches it is told by the bytes: its own, and as many
    /// beside them ([`Finder::find`]).
    fn reach(&self) -> usize {
        self.longest.saturating_mul(2)
    }

    /// Counts the bytes of a layer. One that is more than what is left uses it up.
    fn count(&mut self, layer: &[u8]) -> Result<(), Why> {
        let left = self.left.checked_sub(layer.len());
        self.left = left.unwrap_or_default();
        left.map(|_| ()).ok_or(Why::Layers)
    }
}

/// Whether the secret has a handle.
pub(super) fn known(secret: &SecretRef) -> bool {
    matches!(secret, SecretRef::Handle { .. })
}

/// The bytes `start..end` with each character of UTF-8 that they cut whole.
fn whole_characters(text: &[u8], mut start: usize, mut end: usize) -> (usize, usize) {
    let inside = |at: usize| text.get(at).is_some_and(|&byte| byte & 0xc0 == 0x80);
    while start > 0 && inside(start) {
        start -= 1;
    }
    while inside(end) {
        end += 1;
    }
    (start, end)
}

/// What is masked of a text, over the bytes of the text as it came. It only grows.
struct Covers<'a> {
    text: &'a [u8],
    /// The strings and the scalars of a JSON text, or `None` for any other text.
    tokens: Option<Vec<Token>>,
    /// The escapes of a JSON text, where it holds any.
    escapes: Option<View>,
    /// The covers by their first byte. No two overlap.
    covers: BTreeMap<usize, Cover>,
}

/// One run of bytes that is masked.
struct Cover {
    end: usize,
    secrets: Vec<SecretRef>,
    /// Whether it takes the place of a scalar of JSON, and so stands in quotation marks.
    scalar: bool,
    /// Whether the words of its secret hold a value themselves ([`BARE`]). A wider cover may have
    /// others, which are then tried first.
    bare: bool,
}

impl<'a> Covers<'a> {
    fn over(text: &'a [u8]) -> Self {
        let tokens = tokens(text);
        let escapes = tokens
            .as_ref()
            .and_then(|_| View::of(text, Escapes::Backslash));
        Self {
            text,
            tokens,
            escapes,
            covers: BTreeMap::new(),
        }
    }

    /// Takes in `hits` of the text that was written last, whose masked places are `places`, and
    /// says whether that covers more than before. The longest comes first, so that of two values
    /// that overlap the longer one names the place. Of the text that came, which has no places yet,
    /// the known values come before the patterns, and a pattern covers what they leave of its hit.
    fn take(&mut self, mut hits: Vec<Hit>, places: &[Place]) -> bool {
        let came = places.is_empty();
        hits.sort_by_key(|hit| {
            let first = came && known(&hit.secret);
            (first, hit.start.abs_diff(hit.end), hit.end)
        });
        let mut more = false;
        for hit in hits.into_iter().rev() {
            // The last place that begins at or before a byte, where the byte stands in it.
            let place_of = |at: usize| {
                let after = places.partition_point(|place| place.at.start <= at);
                after.checked_sub(1).map(|before| &places[before])
            };
            let first = place_of(hit.start);
            let last = place_of(hit.end - 1);
            if let Some(place) = first
                && hit.end <= place.at.end
            {
                if let Some(cover) = self.covers.get_mut(&place.was.start) {
                    more |= !cover.bare;
                    cover.bare = true;
                }
                continue;
            }
            let start = match first {
                Some(place) if hit.start < place.at.end => place.was.start,
                Some(place) => place.was.end + (hit.start - place.at.end),
                None => hit.start,
            };
            let end = match last {
                Some(place) if hit.end <= place.at.end => place.was.end,
                Some(place) => place.was.end + (hit.end - place.at.end),
                None => hit.end,
            };
            for (part, scalar) in self.parts(start, end) {
                let parts = if came && !known(&hit.secret) {
                    self.beside_known(part)
                } else {
                    vec![part]
                };
                for part in parts {
                    more |= self.cover(part, scalar, &hit.secret);
                }
            }
        }
        more
    }

    /// The parts of the bytes `start..end` that can be written over, each with whether it is a
    /// scalar of JSON: all of them in a text that is no JSON.
    fn parts(&self, start: usize, end: usize) -> Vec<(Range<usize>, bool)> {
        let Some(tokens) = &self.tokens else {
            return vec![(start..end, false)];
        };
        let (start, end) = self.escapes.as_ref().map_or((start, end), |view| {
            let over = view.over(start, end);
            view.back(over.0, over.1)
        });
        let from = tokens.partition_point(|token| token.at.end <= start);
        tokens[from..]
            .iter()
            .take_while(|token| token.at.start < end)
            .map(|token| {
                if token.scalar {
                    (token.at.clone(), true)
                } else {
                    (token.at.start.max(start)..token.at.end.min(end), false)
                }
            })
            .filter(|(part, _)| !part.is_empty())
            .collect()
    }

    /// What the covers of known values leave of `part`.
    fn beside_known(&self, part: Range<usize>) -> Vec<Range<usize>> {
        let before = self.covers.range(..=part.start).next_back();
        let within = self.covers.range(part.start + 1..part.end);
        let mut left = Vec::new();
        let mut from = part.start;
        for (&at, cover) in before.into_iter().chain(within) {
            if cover.end > from && cover.secrets.iter().any(known) {
                if from < at {
                    left.push(from..at);
                }
                from = cover.end;
            }
        }
        if from < part.end {
            left.push(from..part.end);
        }
        left
    }

    /// Covers `part`, joined to each cover that it overlaps, and says whether bytes are covered
    /// that were not.
    fn cover(&mut self, part: Range<usize>, scalar: bool, secret: &SecretRef) -> bool {
        let (mut start, mut end) = (part.start, part.end);
        let mut secrets = Vec::new();
        while let Some((&at, cover)) = self.covers.range(..end).next_back()
            && cover.end > start
        {
            if at <= part.start && part.end <= cover.end {
                if let Some(cover) = self.covers.get_mut(&at)
                    && !cover.secrets.contains(secret)
                {
                    cover.secrets.push(secret.clone());
                }
                return false;
            }
            start = start.min(at);
            end = end.max(cover.end);
            if let Some(cover) = self.covers.remove(&at) {
                secrets.retain(|secret| !cover.secrets.contains(secret));
                secrets.splice(0..0, cover.secrets);
            }
        }
        if !secrets.contains(secret) {
            secrets.push(secret.clone());
        }
        let cover = Cover {
            end,
            secrets,
            scalar,
            bare: false,
        };
        self.covers.insert(start, cover);
        true
    }

    /// The text with each cover written over.
    fn write(&self) -> Rewritten {
        let mut text = Vec::with_capacity(self.text.len());
        let mut places = Vec::with_capacity(self.covers.len());
        let mut copied = 0;
        for (&start, cover) in &self.covers {
            text.extend_from_slice(&self.text[copied..start]);
            let at = text.len();
            let words = cover.words();
            let words = if cover.scalar {
                format!("\"{words}\"")
            } else if words.starts_with('[') {
                words
            } else {
                let next = self.covers.get(&cover.end).map(Cover::words);
                let behind = next.as_deref().map(str::as_bytes);
                let behind = behind.unwrap_or(&self.text[cover.end..]);
                handle_between(&text, &words, behind).into_owned()
            };
            text.extend_from_slice(words.as_bytes());
            places.push(Place {
                was: start..cover.end,
                at: at..text.len(),
                secrets: cover.secrets.clone(),
            });
            copied = cover.end;
        }
        text.extend_from_slice(&self.text[copied..]);
        Rewritten { text, places }
    }
}

impl Cover {
    /// What stands in its place: the handle of its value, or the pattern that found it. A pattern
    /// goes before a handle, since what it found holds more than the value of the handle.
    fn words(&self) -> String {
        if self.bare {
            return BARE.to_owned();
        }
        let pattern = self.secrets.iter().find(|secret| !known(secret));
        match pattern.or(self.secrets.first()) {
            Some(secret) => words_of(secret),
            None => BARE.to_owned(),
        }
    }
}

/// What a text says in the place of a value of `secret`.
pub(super) fn words_of(secret: &SecretRef) -> String {
    match secret {
        SecretRef::Handle { handle } => handle.as_str().to_owned(),
        SecretRef::Pattern { pattern, .. } => {
            format!("[masked: looks like {}]", pattern.as_str())
        }
    }
}
