//! The output of a session that Hive launched, masked before the keeper of the session stores it
//! (`docs/concepts/sanitizer.md`, the doors).
//!
//! The keeper is a process of its own that holds no vault and outlives the daemon that started it. So it
//! is handed what it searches by ([`Sought`]): the fingerprints of the vault with their key, and what the file
//! `sanitizer.toml` of the home adds. That goes over the keeper's own channel and nowhere else. It is written
//! into no file, no argument and no log, its `Debug` shows nothing of it, and it is wiped as it is let go.
//!
//! - **The standard output** is lines of JSON. Each is masked by what its strings mean
//!   ([`hive_rules::sanitizer::input()`]), so that what stands in the file still reads as a line of the
//!   harness ([`Keeping::line`]). A line that is no JSON is not stored, but its length is: it may be a part
//!   of a longer one, or of a value that stands over several, and nobody reads it.
//! - **A line that was changed says so**, by the member [`MASKED`] at its end. A request of a permission
//!   carries the input of its call, and a yes sends that input back to the harness: with a handle in the
//!   place of a value it would let another call run than the one that asked.
//! - **The standard error** is a text without an end. A value can stand across two reads of it, so as much
//!   as the longest value takes is held back until more comes or the text ends. Some secrets are known by the
//!   word before them, as a token by `Bearer`, and that word stays in the text. So as much of what was
//!   given on is searched together with what comes behind it ([`Flow`]).
//! - **What cannot be searched is not stored**, and neither is what stands so near behind it that a value
//!   could reach into it. Its length stands in its place.
//! - **A keeper goes on by all that it was ever given** ([`Keeping::and`]). A value that leaves the vault can
//!   still stand in what the session writes.

use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;

use hive_core::handle::PatternName;
use hive_rules::sanitizer::patterns::{self, Allows, Form, TextPrint};
use hive_rules::sanitizer::{
    Finder, Hit, Masked, Patterns, Place, Rewritten, Together, input, mask,
};
use hive_vault::matcher::{Handed, Known as Prints, MatchKey, Matcher};
use serde::de::{self, Deserializer, IgnoredAny, Visitor};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::allowed::{AllowKey, Allowed};
use super::{Closed, HomeSanitizer, Known, Mark, OfVault, lock};

#[cfg(test)]
mod tests;

/// The member at the end of a line of JSON in which something was masked. It is `true`, or [`UNSEARCHED`]
/// where no secret was found and a part of the line could not be searched.
pub const MASKED: &str = "hive_masked";

/// What [`MASKED`] says of a line that holds no secret that was found, and a part that nobody could search.
pub const UNSEARCHED: &str = "unsearched";

/// The type of the line that stands in the place of one that could not be searched.
pub const WITHHELD: &str = "hive_withheld";

/// How many bytes one byte of a value takes at the most where a text writes it as an escape.
const ESCAPED: usize = 6;

/// What stands in the place of a line where the masking of it stopped.
const FAULT: &str = "the masking stopped on a fault of this build";

/// What stands in the place of a line of the standard output that is no JSON.
const NO_JSON: &str = "the line is no JSON";

/// How many vaults a keeper searches by at the most, each told by the key of its fingerprints. A vault takes
/// another key where it is checked anew, and one that is made again has another as well.
const VAULTS: usize = 8;

/// How many patterns that a file adds a keeper searches by at the most, where its last file has no more.
const ADDED: usize = 256;

/// How many bytes stand before the fingerprints in a matcher that is handed over: its key and the seal
/// ([`Matcher::handed`]).
const SEALED: usize = 64;

/// What a keeper searches by, on its way to it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sought {
    /// The fingerprints of the vault with their key ([`Matcher::handed`]).
    known: Key,
    /// What the file `sanitizer.toml` adds, or `None` where whoever made this was not given it
    /// ([`HomeSanitizer::adds`]), as a command that reads no files of the home.
    added: Option<OfFile>,
}

/// What the file `sanitizer.toml` adds.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OfFile {
    patterns: Vec<OfPattern>,
    /// The texts that are no secret, or `None` where none passes: where the file allows none, where the person said yes to
    /// none of them ([`HomeSanitizer::adds`]), and where the key of the home does not read.
    allowed: Option<OfAllowed>,
}

/// A pattern that is added, as its file writes it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OfPattern {
    name: PatternName,
    form: String,
}

/// The texts that are allowed, as their file writes them, with the key of the home by which they are known.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OfAllowed {
    key: Key,
    texts: Vec<(PatternName, String)>,
}

impl OfAllowed {
    fn read(&self) -> Result<Allowed, NotWhole> {
        let key = AllowKey::new(self.key.0.as_slice().try_into().map_err(|_| NotWhole)?);
        let texts = self.texts.iter().map(|(name, print)| {
            let print = print.parse::<TextPrint>().map_err(|_| NotWhole);
            print.map(|print| (name.clone(), print))
        });
        Ok(Allowed::new(key, texts.collect::<Result<Vec<_>, _>>()?))
    }
}

/// Bytes that a secret can be known by, as pairs of digits on their way.
#[derive(Clone, PartialEq, Eq)]
struct Key(Zeroizing<Vec<u8>>);

impl fmt::Display for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .iter()
            .try_for_each(|byte| write!(formatter, "{byte:02x}"))
    }
}

impl Serialize for Key {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        // Each digit goes to the writer as it is made, and no text of them stands in between.
        to.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct Read;

        impl Visitor<'_> for Read {
            type Value = Key;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("the digits of a matcher")
            }

            fn visit_str<E: de::Error>(self, digits: &str) -> Result<Key, E> {
                let digit = |byte: u8| char::from(byte).to_digit(16);
                let mut bytes = Zeroizing::new(Vec::with_capacity(digits.len() / 2));
                for pair in digits.as_bytes().chunks(2) {
                    let read = match pair {
                        [high, low] => digit(*high).zip(digit(*low)),
                        _ => None,
                    };
                    // The words name no part of what came.
                    let read = read.and_then(|(high, low)| u8::try_from(high * 16 + low).ok());
                    bytes.push(
                        read.ok_or_else(|| E::custom("these are not the digits of a matcher"))?,
                    );
                }
                Ok(Key(bytes))
            }
        }

        from.deserialize_str(Read)
    }
}

impl fmt::Debug for Sought {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Sought(..)")
    }
}

impl Sought {
    /// Wipes the fingerprints and the keys now, and not only as the whole is let go. What is left searches
    /// nothing ([`Keeping::of`]).
    pub fn wipe(&mut self) {
        self.known = Key(Zeroizing::default());
        let allowed = self.added.as_mut().and_then(|file| file.allowed.as_mut());
        if let Some(allowed) = allowed {
            allowed.key = Key(Zeroizing::default());
        }
    }
}

/// How the vault and the file `sanitizer.toml` stood at one moment ([`HomeSanitizer::stands`]). Where two are
/// the same, a keeper that was handed what held at the first has what holds at the second.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stands {
    vault: Mark,
    changes: u64,
}

impl HomeSanitizer {
    /// How the vault and the file stand now. It reads neither, and costs a look at a few files, so whoever has
    /// to know whether something changed can ask every second.
    pub fn stands(&self) -> Stands {
        Stands {
            vault: self.0.guarded.mark(),
            changes: lock(&self.0.added).changes,
        }
    }

    /// What each keeper searches by, as the vault stands now. It waits for the vault as whoever takes a
    /// text in does ([`HomeSanitizer::ready`]). Where the vault cannot be read there is none: a keeper that
    /// searched by the values of before would store a newer one. Nor is there one while the file `sanitizer.toml`
    /// does not read, since nobody knows what it was meant to add.
    pub fn sought(&self) -> Result<Sought, Closed> {
        let (sought, lacks) = self.sought_in_part()?;
        lacks.map_or(Ok(sought), Err)
    }

    /// What the keeper of a session that runs is given now, and why it lacks a part of what holds. It lacks
    /// what the file `sanitizer.toml` adds while that file does not read. The values of the vault are given
    /// then all the same, and the keeper goes on by what the file added before ([`Keeping::and`]).
    pub fn sought_in_part(&self) -> Result<(Sought, Option<Closed>), Closed> {
        self.ready();
        let (known, lacks) = match self.known() {
            Known::Now(values) => (values.known.vault.clone(), None),
            Known::Before { why, .. } => {
                (self.vault_alone().ok_or_else(|| why.clone())?, Some(why))
            }
        };
        let added = lock(&self.0.added);
        let of_file = OfFile {
            patterns: (added.of.adds.patterns.iter())
                .map(|(name, form)| OfPattern {
                    name: name.clone(),
                    form: form.as_str().to_owned(),
                })
                .collect(),
            allowed: added.lifts.of(&added.of).map(|allowed| {
                let (key, texts) = allowed.parts();
                OfAllowed {
                    key: Key(Zeroizing::new(key.bytes().to_vec())),
                    texts: texts
                        .map(|(name, print)| (name.clone(), print.to_string()))
                        .collect(),
                }
            }),
        };
        let sought = Sought {
            known: Key(Zeroizing::new(known.0.handed().as_bytes().to_vec())),
            added: (lacks.is_none() && added.changes > 0).then_some(of_file),
        };
        Ok((sought, lacks))
    }

    /// The values that the vault guards now, whether the file `sanitizer.toml` reads or not, or `None` where the
    /// vault itself cannot be asked.
    fn vault_alone(&self) -> Option<OfVault> {
        if self.behind().is_some() {
            return None;
        }
        let held = lock(&self.0.held);
        held.as_ref()?.values.as_ref()?.as_ref().ok().cloned()
    }
}

/// What a keeper searches the output of its session by.
#[derive(Clone, Debug)]
pub struct Keeping(Arc<Searched>);

/// All that a keeper was given.
#[derive(Debug)]
struct Searched {
    vaults: Vaults,
    /// What ships with Hive, and [`Searched::added`].
    patterns: Patterns,
    /// The patterns that each file `sanitizer.toml` added, those of the last file at the end.
    added: Vec<patterns::Added>,
    /// What the last file allows.
    allowed: Option<Allowed>,
    /// Whether a file was given at all.
    of_file: bool,
}

impl Searched {
    fn of(
        vaults: Vaults,
        added: Vec<patterns::Added>,
        allowed: Option<Allowed>,
        of_file: bool,
    ) -> Self {
        Self {
            vaults,
            patterns: Patterns::new(added.iter().cloned())
                .allowing(allowed.clone().map(|one| Arc::new(one) as Arc<dyn Allows>)),
            added,
            allowed,
            of_file,
        }
    }

    fn both(&self) -> Together<'_> {
        Together {
            known: &self.vaults,
            patterns: &self.patterns,
        }
    }
}

impl Finder for Searched {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        self.both().find(text)
    }

    fn longest(&self) -> usize {
        self.both().longest()
    }

    fn known(&self) -> Option<&dyn Finder> {
        Some(&self.vaults)
    }
}

/// The values of each vault that a keeper was given, one for each key, in the order in which they came.
#[derive(Clone, Default, Debug)]
pub(super) struct Vaults(pub(super) Vec<OfVault>);

impl Finder for Vaults {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        self.0.iter().flat_map(|vault| vault.find(text)).collect()
    }

    fn longest(&self) -> usize {
        self.0.iter().map(OfVault::longest).max().unwrap_or(0)
    }
}

impl Vaults {
    /// The values of `vault`, and none where it guards none.
    pub(super) fn of(vault: OfVault) -> Self {
        let guards = vault.longest() > 0;
        Self(guards.then_some(vault).into_iter().collect())
    }

    /// Whether these are the very matchers of `others`.
    pub(super) fn are(&self, others: &Self) -> bool {
        let same = |(one, other): (&OfVault, &OfVault)| Arc::ptr_eq(&one.0, &other.0);
        self.0.len() == others.0.len() && self.0.iter().zip(&others.0).all(same)
    }

    /// These and `newer`, and whether one had to give way. It is the one that came last before, since a vault
    /// that takes another key keeps what stands in it, so that the newest holds most of that one.
    pub(super) fn and(&self, newer: &Self) -> (Self, bool) {
        let mut all = self.0.clone();
        let mut gave_way = false;
        for vault in &newer.0 {
            let joined = all.iter().enumerate().find_map(|(at, before)| {
                let both = under_one_key(&before.0, &vault.0)?;
                Some((at, OfVault(Arc::new(both))))
            });
            match joined {
                Some((at, both)) => all[at] = both,
                None => all.push(vault.clone()),
            }
            if all.len() > VAULTS {
                all.remove(VAULTS - 1);
                gave_way = true;
            }
        }
        (Self(all), gave_way)
    }
}

/// The matcher that finds what both find, or `None` where their fingerprints were taken under two keys.
fn under_one_key(before: &Matcher, newer: &Matcher) -> Option<Matcher> {
    let (before, newer) = (before.handed(), newer.handed());
    let prints = |of: &Handed| Prints::from_text(of.as_bytes().get(SEALED..)?);
    let (key, _) = newer.as_bytes().split_first_chunk::<32>()?;
    let (before, newer) = (prints(&before)?, prints(&newer)?);
    if before.key() != newer.key() {
        return None;
    }
    let mut all = newer.clone();
    let has: HashSet<_> = (newer.prints().iter())
        .map(|print| (&print.handle, print.len, print.tag))
        .collect();
    let more = before.prints().iter();
    let more: Vec<_> = more
        .filter(|print| !has.contains(&(&print.handle, print.len, print.tag)))
        .collect();
    let handles: HashSet<_> = more.iter().map(|print| &print.handle).collect();
    for handle in handles {
        // What is put in for a handle takes the place of what it had.
        let had = newer
            .prints()
            .iter()
            .filter(|print| &print.handle == handle);
        let more = more.iter().copied().filter(|print| &print.handle == handle);
        all.put(handle, had.chain(more).cloned().collect());
    }
    Some(Matcher::of(MatchKey::from_bytes(*key), all))
}

/// What was handed over is not whole, or was changed on its way. A keeper then stores nothing that a
/// session writes, since nobody could say what stands in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotWhole;

impl fmt::Display for NotWhole {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("what the output is searched by did not arrive whole")
    }
}

impl Keeping {
    /// What `sought` says.
    pub fn of(sought: &Sought) -> Result<Self, NotWhole> {
        let known = Matcher::from_handed(&sought.known.0).ok_or(NotWhole)?;
        let file = sought.added.as_ref();
        let added = file.into_iter().flat_map(|file| &file.patterns);
        let added = added.map(|one| {
            let form = one.form.parse::<Form>().map_err(|_| NotWhole);
            form.map(|form| patterns::Added {
                name: one.name.clone(),
                project: None,
                form,
            })
        });
        let added = added.collect::<Result<Vec<_>, _>>()?;
        let allowed = file.and_then(|file| file.allowed.as_ref());
        let allowed = allowed.map(OfAllowed::read).transpose()?;
        let vaults = Vaults::of(OfVault(Arc::new(known)));
        let searched = Searched::of(vaults, added, allowed, file.is_some());
        Ok(Self(Arc::new(searched)))
    }

    /// What a keeper that searches by this goes on by once it is given `newer`: by both, and whether
    /// something of before had to give way, since there was more of it than a keeper takes ([`VAULTS`],
    /// [`ADDED`]).
    ///
    /// Nothing that was looked for is taken away while the session lives. What a file allows is that of the
    /// last one: the person allows a text there, and takes that back there.
    #[must_use]
    pub fn and(&self, newer: &Self) -> (Self, bool) {
        let (vaults, mut gave_way) = self.0.vaults.and(&newer.0.vaults);
        let last = if newer.0.of_file { newer } else { self };
        let others = if newer.0.of_file { self } else { newer };
        let mut added: Vec<_> = (others.0.added.iter())
            .filter(|one| !last.0.added.contains(one))
            .cloned()
            .collect();
        let room = ADDED.saturating_sub(last.0.added.len());
        gave_way |= added.len() > room;
        added.truncate(room);
        added.extend(last.0.added.iter().cloned());
        let of_file = self.0.of_file || newer.0.of_file;
        let searched = Searched::of(vaults, added, last.0.allowed.clone(), of_file);
        (Self(Arc::new(searched)), gave_way)
    }

    /// The line of the standard output as it may be stored, without its line end.
    pub fn line<'l>(&self, line: &'l [u8]) -> Cow<'l, [u8]> {
        if line.trim_ascii().is_empty() {
            return Cow::Borrowed(line);
        }
        if serde_json::from_slice::<IgnoredAny>(line).is_err() {
            return Cow::Owned(unsearched(line.len(), NO_JSON));
        }
        // A fault of this build must not end the thread that reads the session's output.
        let masked = panic::catch_unwind(AssertUnwindSafe(|| input(line, &*self.0)));
        match masked {
            Ok(None) => Cow::Borrowed(line),
            Ok(Some(masked)) => {
                let words = masked.withheld().first().map(|first| first.words.clone());
                let found = !masked.found().is_empty();
                let text = masked.into_text();
                // The words for a line of which nothing is left are one string.
                let string = |text: &[u8]| text.trim_ascii_start().first() == Some(&b'"');
                Cow::Owned(if string(&text) && !string(line) {
                    unsearched(line.len(), &words.unwrap_or_default())
                } else {
                    marked(text, found)
                })
            }
            Err(_) => Cow::Owned(unsearched(line.len(), FAULT)),
        }
    }

    /// How much of a text without an end is held back: as much as the longest value takes.
    fn tail(&self) -> usize {
        let known = self.0.vaults.longest().saturating_mul(ESCAPED);
        known.max(self.0.patterns.longest()).max(1)
    }

    /// The standard error of the session.
    pub fn flow(&self) -> Flow {
        Flow {
            tail: self.tail(),
            keeping: self.clone(),
            text: Vec::new(),
            given: 0,
        }
    }
}

/// The line that stands in the place of `length` bytes that could not be searched, for the reason `why`,
/// which holds no value.
fn unsearched(length: usize, why: &str) -> Vec<u8> {
    serde_json::json!({"type": WITHHELD, "bytes": length, "why": why})
        .to_string()
        .into_bytes()
}

/// `line` with [`MASKED`] at its end, where it is an object of JSON. `found` says whether a secret was found
/// in it.
fn marked(mut line: Vec<u8>, found: bool) -> Vec<u8> {
    let end = line.trim_ascii_end().len();
    let object = line.trim_ascii_start().first() == Some(&b'{') && line[..end].ends_with(b"}");
    if object {
        let empty = line[..end - 1].trim_ascii() == b"{";
        let comma = if empty { "" } else { "," };
        let says = if found {
            "true".to_owned()
        } else {
            format!("\"{UNSEARCHED}\"")
        };
        line.truncate(end - 1);
        line.extend(format!("{comma}\"{MASKED}\":{says}}}").bytes());
    }
    line
}

/// A text that comes in parts, of which each part is masked once nothing that begins in it can go on in the
/// next.
pub struct Flow {
    keeping: Keeping,
    /// As many bytes as a value takes at the most.
    tail: usize,
    /// What came, as it came: the end of what was given on, and behind it what was not yet.
    text: Vec<u8>,
    /// How many bytes at the start of [`Flow::text`] were given on. They are searched again, since a secret
    /// behind them may be known by a word that stands in them, and never given on again.
    given: usize,
}

impl fmt::Debug for Flow {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Flow({} bytes held)", self.held())
    }
}

impl Flow {
    /// How many bytes came and were not given on.
    fn held(&self) -> usize {
        self.text.len() - self.given
    }

    /// Searches by `keeping` from now on, also what it holds back.
    pub fn seeks(&mut self, keeping: Keeping) {
        self.tail = keeping.tail();
        self.keeping = keeping;
    }

    /// What may be stored now that `more` came.
    pub fn take(&mut self, more: &[u8]) -> Vec<u8> {
        self.text.extend_from_slice(more);
        // Each time as much is given on as is held back, so a byte is searched three times at the most.
        if self.held() < 2 * self.tail {
            return Vec::new();
        }
        self.upto(self.text.len() - self.tail)
    }

    /// What is left, once nothing more comes.
    pub fn end(mut self) -> Vec<u8> {
        self.upto(self.text.len())
    }

    /// What was not given on yet and stands before the byte `until`, masked. A line is not cut where it need
    /// not be. Of a value that goes on behind the cut nothing is given on: the words for it come with what
    /// stands behind it, once the text goes on so far ([`stands_at`]).
    fn upto(&mut self, until: usize) -> Vec<u8> {
        let masked = panic::catch_unwind(AssertUnwindSafe(|| mask(&self.text, &*self.keeping.0)));
        let rewritten = match masked {
            Ok(Masked::Clean) => None,
            Ok(Masked::Rewritten(rewritten)) => Some(rewritten),
            Ok(Masked::Held(_)) | Err(_) => return self.withheld(until),
        };
        let places = rewritten.as_ref().map_or(&[][..], Rewritten::places);
        let mut cut = until;
        if until < self.text.len() {
            let line = self.text[self.given..until]
                .iter()
                .rposition(|&byte| byte == b'\n');
            cut = line.map_or(until, |line| self.given + line + 1);
            cut = whole_character(&self.text, cut).max(self.given);
        }
        let stored = match &rewritten {
            None => self.text[self.given..cut].to_vec(),
            Some(rewritten) => {
                rewritten.text()[stands_at(places, self.given)..stands_at(places, cut)].to_vec()
            }
        };
        self.gave(cut);
        stored
    }

    /// What stands in the place of what was not given on yet and stands before the byte `until`, which could
    /// not be searched. It is searched again together with what comes behind it, which is not stored either
    /// as long as that cannot be: a value may begin in it.
    fn withheld(&mut self, until: usize) -> Vec<u8> {
        let mut words = unsearched(
            until - self.given,
            "the text could not be searched to its end",
        );
        words.push(b'\n');
        self.gave(until);
        words
    }

    /// Keeps of what stands before the byte `cut`, which was given on now, as much as a value takes.
    fn gave(&mut self, cut: usize) {
        let from = cut.saturating_sub(self.tail);
        self.text.drain(..from);
        self.given = cut - from;
    }
}

/// Where the byte `was` of a text stands in what was made of it, of which `places` were masked. A byte within
/// a place stands at the beginning of it, so that what is given on from there has the words for all of it.
fn stands_at(places: &[Place], was: usize) -> usize {
    let before = places.iter().rev().find(|place| place.was.start < was);
    before.map_or(was, |place| {
        if was < place.was.end {
            place.at.start
        } else {
            place.at.end + (was - place.was.end)
        }
    })
}

/// The last place up to `at` that cuts no character of `text`.
fn whole_character(text: &[u8], at: usize) -> usize {
    if at == text.len() {
        return at;
    }
    let begins = |&at: &usize| text[at] & 0xC0 != 0x80;
    (at.saturating_sub(3)..=at).rev().find(begins).unwrap_or(at)
}
