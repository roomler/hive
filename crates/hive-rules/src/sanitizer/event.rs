//! Masks the text of an event, which has to read as its kind afterwards: the names in it that a
//! harness, a repository or a person gave, such as the folder of a session, the type of a worker
//! or the tool of a call. This is a pure core of the nightly mutation lane (B23).
//!
//! An event always stays, since a run without it is told wrong. So each string of it takes the first of
//! these that its field reads: the handle of what it holds, the handle in the form of a name
//! (`vault_acme_reports_db`), the word [`WORD`] in the place of the value, and [`WORD`] alone. A list
//! that wants an order is put in order again ([`ORDERED`]). Where it wants no name twice, a name that
//! stands there already is given a number, but never a handle, which would name another secret then.
//!
//! A field that reads none of them takes no word from outside: it is an id, a hash, a time, a handle
//! or a word of a closed list, and it stays, as a number does. A test names each such field of each
//! kind. Where a value stands in one all the same, the answer is a case of its own
//! ([`MaskedEvent::Stays`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;

use hive_core::event::ReadEvent;
use hive_core::handle::SecretRef;

use super::mask::{Finder, Hit, Masked, Place, Rewritten, Share, WORK, WORK_LEAST, Why};
use super::mask::{mask, mask_within, search, words_of};
use super::strings::{by_strings, whole};
use layout::{Layout, List, ORDERED};

mod layout;

/// What stands for a value, or for a whole string, whose field reads no handle in its place.
pub const WORD: &str = "masked";

/// The most bytes of a handle in the form of a name, which leaves room in a name of 64.
const NAME_MOST: usize = 48;

/// What [`event()`] made of the text of an event.
///
/// Whoever writes the event has to take each case by itself: the event is written in all three, since a
/// run without it is told wrong, and in the last one it still holds a value.
#[must_use]
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum MaskedEvent {
    /// Nothing was found, and the text stands as it came.
    Clean,
    /// Something was found, and nothing is left of it in this text.
    Masked(EventText),
    /// Something was found, and it still stands in this text in the places that are named, since their
    /// fields read nothing else. Whoever writes the event warns the person: it names the field and the
    /// secret, which is to be rotated ([`Stay::says`]).
    Stays(EventText, Vec<Stay>),
}

/// The text of an event of which something was masked. Its `Debug` prints how long the text is and
/// nothing of it, since it can hold a value.
#[derive(Clone, PartialEq, Eq)]
pub struct EventText {
    /// The text, which reads as an event of its kind.
    pub text: String,
    /// What was masked, in the order of the text. One without a secret is a string whose layers were
    /// too many to read, which gave way whole.
    pub places: Vec<Place>,
}

impl fmt::Debug for EventText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (bytes, places) = (self.text.len(), self.places.len());
        write!(f, "an event of {bytes} bytes, masked in {places} places")
    }
}

/// What stays in an event.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stay {
    /// The bytes of the text where it stands.
    pub at: Range<usize>,
    /// What the person is told of it: the field, as `/data/handle`, and the secrets. It holds no value,
    /// also where the name of a secret would hold one.
    pub says: String,
}

/// Masks the text of an event: each value that `finder` finds in it gives way to the first form that
/// its field reads. An event that is held as a whole is read string by string, so that each string of
/// it was read to its end or gives way.
pub fn event(text: &str, finder: &dyn Finder) -> MaskedEvent {
    let bytes = text.as_bytes();
    let whole = match mask(bytes, finder) {
        Masked::Clean => return MaskedEvent::Clean,
        Masked::Rewritten(rewritten) => Some(rewritten),
        Masked::Held(_) => None,
    };
    // An event that a later build wrote is kept unread, and is held to that.
    let read = matches!(text.parse(), Ok(ReadEvent::Read(_)));
    let reads = |text: &[u8]| {
        let event = std::str::from_utf8(text).ok().map(str::parse);
        matches!(event, Some(Ok(event)) if !read || matches!(event, ReadEvent::Read(_)))
    };
    let (masked, stays) = match whole.filter(|whole| reads(&whole.text)) {
        Some(whole) => (whole, Vec::new()),
        None => {
            let (masked, _) = by_fields(bytes, finder, &reads);
            let stays = stays(&masked.text, finder);
            (masked, stays)
        }
    };
    let event = EventText {
        // What reads as an event is text, and so is what came.
        text: String::from_utf8_lossy(&masked.text).into_owned(),
        places: masked.places,
    };
    if stays.is_empty() {
        MaskedEvent::Masked(event)
    } else {
        MaskedEvent::Stays(event, stays)
    }
}

/// The event with each string masked as its field reads it, and with those left that read nothing, and
/// how many bytes were written to find that out.
fn by_fields(
    text: &[u8],
    finder: &dyn Finder,
    reads: &dyn Fn(&[u8]) -> bool,
) -> (Rewritten, usize) {
    let most = WORK * text.len().max(WORK_LEAST);
    let layout = Layout::of(text).unwrap_or(Layout {
        spots: Vec::new(),
        lists: Vec::new(),
    });
    let mut forms = BTreeMap::new();
    for (token, masked) in by_strings(text, finder, usize::MAX, most).unwrap_or_default() {
        let spot = layout.spots.iter().position(|spot| spot.token == token);
        if let Some(spot) = spot {
            let came = (!token.scalar).then(|| &text[token.at.clone()]);
            forms.insert(spot, forms_of(token.at.len(), came, masked, finder));
        }
    }
    let mut fields: Vec<(&str, Vec<usize>)> = Vec::new();
    for &spot in forms.keys() {
        let field = layout.spots[spot].field.as_str();
        match fields.iter_mut().find(|(other, _)| *other == field) {
            Some((_, spots)) => spots.push(spot),
            None => fields.push((field, vec![spot])),
        }
    }
    let mut masking = Masking {
        text,
        layout: &layout,
        forms: &forms,
        reads,
        chosen: BTreeMap::new(),
        mended: BTreeSet::new(),
        of_lists: layout.of_lists(),
        wrote: 0,
        most,
    };
    for (_, spots) in fields {
        masking.settle(&spots, 0);
    }
    let (written, _) = masking.written(&masking.chosen, &masking.mended);
    (written, masking.wrote)
}

/// What a string of `len` bytes can take, in the order in which it is tried: each holds the string with
/// its quotation marks, and none holds a value. The first alone holds handles. `came` is the string as it
/// came, or `None` for a scalar.
fn forms_of(
    len: usize,
    came: Option<&[u8]>,
    masked: Masked,
    finder: &dyn Finder,
) -> Vec<Rewritten> {
    let marks = usize::from(came.is_some());
    let alone = |secrets: Vec<SecretRef>| Rewritten {
        text: format!("\"{WORD}\"").into(),
        places: vec![Place {
            was: marks..marks + len,
            at: 1..1 + WORD.len(),
            secrets,
        }],
    };
    let part = match masked {
        Masked::Clean => return Vec::new(),
        Masked::Held(held) => return vec![alone(held.found().to_vec())],
        Masked::Rewritten(part) => part,
    };
    let mut secrets: Vec<SecretRef> = Vec::new();
    for secret in part.places.iter().flat_map(|place| &place.secrets) {
        if !secrets.contains(secret) {
            secrets.push(secret.clone());
        }
    }
    let mut forms = Vec::new();
    // Where the string names a handle itself, a name in it could make the handle of another secret.
    if came.is_some_and(|came| !names_one(came, &secrets)) {
        let named = |place: &Place| place.secrets.first().map(name_of).unwrap_or_default();
        for form in [with(&part, named), with(&part, |_| WORD.to_owned())] {
            let mut left = usize::MAX;
            let share = Share {
                least: WORK_LEAST,
                layers: usize::MAX,
                left: &mut left,
            };
            if mask_within(&form.text, finder, share) == Masked::Clean {
                forms.push(form);
            }
        }
    }
    forms.insert(0, part);
    forms.push(alone(secrets));
    forms
}

/// Finds where a handle begins. What it finds is said to be the secret that it holds.
struct Beginnings(SecretRef);

/// What every handle begins with.
const BEGINNING: &[u8] = b"vault:";

impl Finder for Beginnings {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        let begins = |(start, bytes): (usize, &[u8])| {
            (bytes == BEGINNING).then(|| Hit {
                start,
                end: start + bytes.len(),
                secret: self.0.clone(),
            })
        };
        let places = text.windows(BEGINNING.len()).enumerate();
        places.filter_map(begins).collect()
    }

    fn longest(&self) -> usize {
        BEGINNING.len()
    }
}

/// Whether a string that holds a value of `secrets` names a handle itself, in whatever way its escapes
/// are taken out, or cannot be read to its end.
fn names_one(came: &[u8], secrets: &[SecretRef]) -> bool {
    let Some(secret) = secrets.first() else {
        return true;
    };
    let mut share = Share {
        least: WORK_LEAST,
        layers: usize::MAX,
        left: &mut usize::MAX.clone(),
    };
    let mut found = Vec::new();
    let read = search(came, &Beginnings(secret.clone()), &mut found, &mut share);
    read.is_err() || !found.is_empty()
}

/// `part` with what `says` gives in each of its places.
fn with(part: &Rewritten, says: impl Fn(&Place) -> String) -> Rewritten {
    let mut form = Rewritten {
        text: Vec::new(),
        places: Vec::new(),
    };
    let mut copied = 0;
    for place in &part.places {
        form.text.extend(&part.text[copied..place.at.start]);
        copied = place.at.end;
        let at = form.text.len();
        form.text.extend(says(place).as_bytes());
        form.places.push(Place {
            at: at..form.text.len(),
            ..place.clone()
        });
    }
    form.text.extend(&part.text[copied..]);
    form
}

/// The words of a secret as a name that every name takes, that of a source too: small letters, digits
/// and underscores.
fn name_of(secret: &SecretRef) -> String {
    let mut name = String::new();
    for character in words_of(secret).chars() {
        if name.len() == NAME_MOST {
            break;
        }
        if character.is_ascii_alphanumeric() {
            name.push(character.to_ascii_lowercase());
        } else if !name.is_empty() && !name.ends_with('_') {
            name.push('_');
        }
    }
    name.trim_end_matches('_').to_owned()
}

/// What a string took.
#[derive(Clone)]
struct Chosen {
    part: Rewritten,
    /// Whether a number can stand behind it: not behind a handle, which would be that of another secret.
    counts: bool,
}

/// What each name of a list became, by its field, by what came and by what it took.
type Became<'a> = BTreeMap<(&'a str, &'a [u8], Vec<u8>), Vec<u8>>;

/// The search for what each string of an event takes.
struct Masking<'a> {
    text: &'a [u8],
    layout: &'a Layout,
    /// What each string that is not clean can take, by its number in the layout.
    forms: &'a BTreeMap<usize, Vec<Rewritten>>,
    /// Whether a text reads as the event does.
    reads: &'a dyn Fn(&[u8]) -> bool,
    /// What each string took until now. The event reads with them.
    chosen: BTreeMap<usize, Chosen>,
    /// The lists that are put in order.
    mended: BTreeSet<usize>,
    /// The strings of each list, by its number.
    of_lists: BTreeMap<usize, Vec<usize>>,
    /// The bytes that the tries wrote: the event, and each name with each number that was tried.
    wrote: usize,
    /// The most bytes that the tries write before the strings of one field are no more tried in halves,
    /// so that all of them take about as much as the reading of the layers of the event.
    most: usize,
}

impl Masking<'_> {
    /// Gives each of `spots`, which are of one field, the first of its forms from `form` on with
    /// which the event reads: all at once where that reads, and else in halves. One that takes none
    /// stays.
    fn settle(&mut self, spots: &[usize], form: usize) {
        if self.takes(spots, form) {
            return;
        }
        if spots.len() > 1 && self.wrote < self.most {
            let (one, other) = spots.split_at(spots.len() / 2);
            self.settle(one, form);
            self.settle(other, form);
        } else if spots.iter().any(|spot| form + 1 < self.forms[spot].len()) {
            self.settle(spots, form + 1);
        }
    }

    /// Whether the event reads where each of `spots` takes its form `form`, or its last where it has
    /// fewer: as they are, or once their lists are in order. They have then taken it.
    fn takes(&mut self, spots: &[usize], form: usize) -> bool {
        let mut chosen = self.chosen.clone();
        for spot in spots {
            let forms = &self.forms[spot];
            let form = form.min(forms.len() - 1);
            let part = forms[form].clone();
            // The last is the word alone, and the first of several holds the handles.
            let counts = form > 0 || forms.len() == 1;
            chosen.insert(*spot, Chosen { part, counts });
        }
        let lists = spots
            .iter()
            .filter_map(|&spot| self.layout.spots[spot].item);
        let mut mended = self.mended.clone();
        mended.extend(lists.map(|(list, _)| list));
        let again = Some(mended).filter(|mended| *mended != self.mended);
        for mended in [Some(self.mended.clone()), again].into_iter().flatten() {
            let (written, wrote) = self.written(&chosen, &mended);
            self.wrote += wrote;
            if (self.reads)(&written.text) {
                (self.chosen, self.mended) = (chosen, mended);
                return true;
            }
        }
        false
    }

    /// The event with what `chosen` gives, and with the lists of `mended` in order, and how many bytes
    /// were written for it.
    fn written(
        &self,
        chosen: &BTreeMap<usize, Chosen>,
        mended: &BTreeSet<usize>,
    ) -> (Rewritten, usize) {
        let mut written = Rewritten {
            text: Vec::with_capacity(self.text.len()),
            places: Vec::new(),
        };
        let mut copied = 0;
        let (parts, wrote) = self.numbered(chosen, mended);
        for (spot, part) in &parts {
            let was = whole(self.text, &self.layout.spots[*spot].token);
            written.text.extend(&self.text[copied..was.start]);
            copied = was.end;
            let at = written.text.len();
            written.text.extend(&part.text);
            for place in &part.places {
                written.places.push(Place {
                    was: was.start + place.was.start..was.start + place.was.end,
                    at: at + place.at.start..at + place.at.end,
                    secrets: place.secrets.clone(),
                });
            }
        }
        written.text.extend(&self.text[copied..]);
        let wrote = wrote + written.text.len();
        if mended.is_empty() {
            return (written, wrote);
        }
        // The items of a list trade places, and no list grows, so one layout does for all of them,
        // those inside another first.
        if let Some(layout) = Layout::of(&written.text) {
            for &list in mended.iter().rev() {
                in_order(&mut written, &layout, list);
            }
            written.places.sort_by_key(|place| place.at.start);
        }
        (written, wrote)
    }

    /// The parts of `chosen`, with a number behind each name that another stands for in the same field
    /// of one of the lists `mended`, and the bytes of all that were tried. What was one name stays one.
    /// The numbers of a word go on from the last that it was given, so that a list takes one pass.
    fn numbered(
        &self,
        chosen: &BTreeMap<usize, Chosen>,
        mended: &BTreeSet<usize>,
    ) -> (BTreeMap<usize, Rewritten>, usize) {
        let mut wrote = 0;
        let parts = chosen.iter().map(|(&spot, one)| (spot, one.part.clone()));
        let mut parts: BTreeMap<usize, Rewritten> = parts.collect();
        for list in mended {
            let spots = self.of_lists.get(list).map_or(&[][..], Vec::as_slice);
            let counts = |spot: &usize| chosen.get(spot).is_some_and(|one| one.counts);
            // What stands in the list as it is.
            let mut taken: BTreeSet<(&str, Vec<u8>)> = BTreeSet::new();
            for spot in spots.iter().filter(|spot| !counts(spot)) {
                let of = &self.layout.spots[*spot];
                let text = match parts.get(spot) {
                    Some(part) => part.text.clone(),
                    None => self.text[whole(self.text, &of.token)].to_vec(),
                };
                taken.insert((of.field.as_str(), text));
            }
            // What each name became, and the number that each word was given last.
            let mut became: Became<'_> = BTreeMap::new();
            let mut last: BTreeMap<(&str, Vec<u8>), usize> = BTreeMap::new();
            for spot in spots.iter().filter(|spot| counts(spot)) {
                let of = &self.layout.spots[*spot];
                let Some(part) = parts.get_mut(spot) else {
                    continue;
                };
                let name = std::mem::take(&mut part.text);
                let came = &self.text[of.token.at.clone()];
                let now = became
                    .entry((of.field.as_str(), came, name.clone()))
                    .or_insert_with(|| {
                        let last = last.entry((of.field.as_str(), name.clone())).or_default();
                        loop {
                            *last += 1;
                            let mut now = name.clone();
                            if *last > 1 {
                                // Before the last quotation mark.
                                now.truncate(name.len() - 1);
                                now.extend(format!("_{last}\"").as_bytes());
                            }
                            wrote += now.len();
                            if taken.insert((of.field.as_str(), now.clone())) {
                                return now;
                            }
                        }
                    });
                part.text = now.clone();
            }
        }
        (parts, wrote)
    }
}

/// Puts the items of a list in the order that its reader wants, where [`ORDERED`] names one. Items that
/// differ in what no value gives way in, as definitions of two kinds do, keep their places to each
/// other.
fn in_order(written: &mut Rewritten, layout: &Layout, list: usize) {
    let List { field, items } = &layout.lists[list];
    let Some(order) = ORDERED.iter().find(|order| order.list == field) else {
        return;
    };
    let text = written.text.clone();
    let mut keys = vec![vec![None; order.by.len()]; items.len()];
    let mut groups = vec![Vec::new(); items.len()];
    for spot in &layout.spots {
        let Some((item, member)) = layout.member(spot, list) else {
            continue;
        };
        let said = &text[whole(&text, &spot.token)];
        if let Some(at) = order.by.iter().position(|by| *by == member) {
            // The reader orders the names, and not what JSON writes of them.
            keys[item][at] = serde_json::from_slice::<String>(said).ok();
        } else if (order.within.iter()).any(|within| member.starts_with(within)) {
            groups[item].push((member, said));
        }
    }
    let mut first = 0;
    while first < items.len() {
        let alike = |&item: &usize| groups[item] == groups[first];
        let mut sorted: Vec<usize> = (first..items.len()).take_while(alike).collect();
        let next = first + sorted.len();
        sorted.sort_by(|&one, &other| keys[one].cmp(&keys[other]));
        let mut at = items[first].start;
        let mut moved = Vec::new();
        for (nth, &item) in sorted.iter().enumerate() {
            let was = items[item].clone();
            written.text[at..at + was.len()].copy_from_slice(&text[was.clone()]);
            moved.push((was.clone(), at));
            at += was.len();
            if nth + 1 < sorted.len() {
                let between = items[first + nth].end..items[first + nth + 1].start;
                written.text[at..at + between.len()].copy_from_slice(&text[between.clone()]);
                at += between.len();
            }
        }
        for place in &mut written.places {
            let inside = |was: &Range<usize>| was.contains(&place.at.start);
            if let Some((was, at)) = moved.iter().find(|(was, _)| inside(was)) {
                let start = place.at.start - was.start + at;
                place.at = start..start + place.at.len();
            }
        }
        first = next;
    }
}

/// What `finder` still finds in an event that was masked.
fn stays(text: &[u8], finder: &dyn Finder) -> Vec<Stay> {
    let layout = Layout::of(text);
    let stay = |at: Range<usize>, secrets: &[SecretRef]| {
        let spots = layout.iter().flat_map(|layout| &layout.spots);
        let mut fields = spots.filter(|spot| spot.token.at.start <= at.start);
        let field = fields
            .next_back()
            .filter(|spot| at.end <= spot.token.at.end);
        Stay {
            says: says(field.map(|spot| spot.field.as_str()), secrets, finder),
            at,
        }
    };
    let held = match mask(text, finder) {
        Masked::Clean => return Vec::new(),
        Masked::Rewritten(rewritten) => {
            let places = rewritten.places.into_iter();
            return places
                .map(|place| stay(place.was, &place.secrets))
                .collect();
        }
        Masked::Held(held) => held,
    };
    let most = WORK * text.len().max(WORK_LEAST);
    let mut stays: Vec<Stay> = Vec::new();
    // A text that is no JSON has no strings to read by themselves.
    let Some(strings) = by_strings(text, finder, usize::MAX, most) else {
        return vec![stay(0..text.len(), held.found())];
    };
    for (token, masked) in strings {
        let mut secrets = Vec::new();
        match masked {
            Masked::Clean => continue,
            Masked::Held(held) => secrets.extend_from_slice(held.found()),
            Masked::Rewritten(part) => {
                let places = part.places.into_iter();
                secrets.extend(places.flat_map(|place| place.secrets));
            }
        }
        stays.push(stay(token.at, &secrets));
    }
    // Each string was read to its end by itself. What is left is a value that takes the marks of JSON
    // between two of them.
    if stays.is_empty() && (held.why() != Why::Layers || !finder.find(text).is_empty()) {
        stays.push(stay(0..text.len(), held.found()));
    }
    stays
}

/// What the person is told of a value that stays in `field`, or between two fields where there is none.
/// What would itself hold a value, as the name of a secret can, is left out of it.
fn says(field: Option<&str>, secrets: &[SecretRef], finder: &dyn Finder) -> String {
    let clean = |words: &str| mask(words.as_bytes(), finder) == Masked::Clean;
    let field = match field {
        Some(field) if clean(field) => field,
        Some(_) => "a field whose name holds one",
        None => "more than one field",
    };
    let mut named: Vec<String> = Vec::new();
    for secret in secrets {
        let words = Some(words_of(secret)).filter(|words| clean(words));
        let words = words.unwrap_or_else(|| "a secret whose name holds one".to_owned());
        if !named.contains(&words) {
            named.push(words);
        }
    }
    if named.is_empty() {
        return format!("{field}, which could not be searched to its end");
    }
    format!("{field}, of {}", named.join(" and "))
}

#[cfg(test)]
mod tests;
