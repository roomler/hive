//! Masks a line that a harness gave, as the input of a hook or a line of a transcript, before an
//! adapter reads it. This is a pure core of the nightly mutation lane (B23).
//!
//! A line that is held is neither passed on as it came nor dropped without a word, since the state of
//! a session is told from its lines. So it is read once more, each string by itself and the shortest
//! first: one that is clean stays, one that holds a value takes the handle, and one that is held gives
//! way to words that say why, and that name the secrets which were found in it, for whoever rotates
//! them. What comes out is searched as a whole. Where a value stays in it, or the line is no JSON, the
//! words stand in the place of the line, as one string that no adapter reads as an input.
//!
//! **The words are never an identity.** They are alike for every string that they stand for, so two
//! folders of which nothing else is left would be one. The answer tells which strings were withheld
//! ([`Input::withheld`]) and gives the line without them as well ([`Input::emptied`]). The words of a
//! pattern are alike for all that it finds, and so is `[masked]`, which stands where a handle would
//! hold a value itself. So a string in which such words were put is told among them. Its text stays in
//! the line, for whoever reads it and knows nothing by it. A handle stands for one value alone, so a
//! string with one stays what it is. It does not say how the text wrote the value: a folder with the
//! value in it and one with its hex are one, and so are two ids that differ in nothing but the three
//! characters beside a value in base64, which its hit takes in.

use std::borrow::Cow;
use std::ops::Range;

use hive_core::handle::SecretRef;

use super::mask::{BARE, Finder, Held, Masked, Place, Rewritten, Share, WORK, WORK_LEAST, Why};
use super::mask::{finds, mask, mask_in, mask_within, words_of};
use super::places::tokens;
use super::strings::{by_strings, whole};

/// The most secrets that the words in the place of a held text name.
const NAMED: usize = 8;

/// The least bytes of a value that a vault guards, as the matcher of the vault has it. What is shorter holds none.
pub const VALUE_LEAST: usize = 12;

/// The words of a harness that are as long as a value can be, or hold another sign than a small letter, and its
/// names of members with a digit in them. A reader tells one form of a result from another by them.
const FORMS: [&[u8]; 14] = [
    b"application/pdf",
    b"async_launched",
    b"base64",
    b"ephemeral_1h_input_tokens",
    b"ephemeral_5m_input_tokens",
    b"file_unchanged",
    b"files_with_matches",
    b"image/gif",
    b"image/jpeg",
    b"image/png",
    b"image/webp",
    b"remote_launched",
    b"teammate_spawned",
    b"tool_reference",
];

/// The most strings of one text that nobody read which words stand for. An empty one stands for each more, or
/// a text of many short ones would grow many times.
const WORDS_MOST: usize = 64;

/// The fewest members of an object that is ended before its end. A tool gives no more in one that a harness reads.
const MEMBERS: usize = 256;

/// The most letters of a name that stays in a text that nobody read.
const NAME_MOST: usize = 32;

/// What the reading of a line may take.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Within {
    /// The most bytes that are read of it.
    pub(super) bytes: usize,
    /// The most bytes that its layers of escapes hold together.
    pub(super) layers: usize,
}

impl Within {
    /// As much as the line itself allows ([`WORK`]).
    pub(super) const ALL: Self = Self {
        bytes: usize::MAX,
        layers: usize::MAX,
    };
}

/// A line as it is passed on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Input {
    text: Vec<u8>,
    withheld: Vec<Withheld>,
    found: Vec<SecretRef>,
    stood: Vec<Stood>,
    searched: bool,
    /// Whether each name of a member that was not read to its end stands there, and no words in its place.
    names_stand: bool,
}

/// Where the value of a secret stood in the line that came.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stood {
    /// The bytes of the line that hold it, or `None` where they are not known: it goes over several strings of a line
    /// that was read string by string.
    pub at: Option<Range<usize>>,
    /// The secret.
    pub secret: SecretRef,
}

/// A string that was withheld, or in which words were put that are alike for different values.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Withheld {
    /// The bytes of the string as it stands there now, with its quotation marks.
    pub at: Range<usize>,
    /// What the person is told of it: the words that say why it was withheld, or those that were put in
    /// it. They hold no value, and nothing else of the string.
    pub words: String,
    /// The secrets that these words stand for, each once. The handle of a value beside them stands in the
    /// text itself.
    pub secrets: Vec<SecretRef>,
    /// Why it was withheld, or `None` where words were put in it alone.
    why: Option<Why>,
    /// Whether an empty string can take its place: it is no name of a member and no number.
    leaves: bool,
}

impl Input {
    /// The text of the line. Its end is as it came.
    pub fn text(&self) -> &[u8] {
        &self.text
    }

    /// The text, for whoever keeps it.
    pub fn into_text(self) -> Vec<u8> {
        self.text
    }

    /// What was withheld, in the order of the text: nothing is known by one of these strings.
    pub fn withheld(&self) -> &[Withheld] {
        &self.withheld
    }

    /// The secrets of which a value was found in the line, each once, in the order in which they were
    /// found: those whose handle stands in the text, and those that are told with what was withheld.
    pub fn found(&self) -> &[SecretRef] {
        &self.found
    }

    /// Where each of these secrets stood in the line that came, so that whoever asks in which part of the line one was
    /// searches nothing again. A secret that stood in several places is told of each.
    pub fn stood(&self) -> impl Iterator<Item = Stood> + '_ {
        let is_placed = |secret: &SecretRef| self.stood.iter().any(|stood| stood.secret == *secret);
        let others = (self.found.iter()).filter(move |secret| !is_placed(secret));
        let others = others.map(|secret| Stood {
            at: None,
            secret: secret.clone(),
        });
        self.stood.iter().cloned().chain(others)
    }

    /// Whether the text was searched to its end as a whole, so that no part of it holds a value.
    ///
    /// Where it was not, each string was searched to its end by itself, and the escapes of all of them
    /// together stand in too many orders. Across two strings a value was then looked for only as it is
    /// written without an escape. So one that takes the marks of JSON between them can still stand
    /// there, and whoever keeps more than one string of the text searches it again. It says nothing of
    /// [`Input::emptied`] where something was withheld, since that is another text.
    pub fn searched(&self) -> bool {
        self.searched
    }

    /// Whether no name of a member gave way to words. Where one did the line has another shape.
    pub(super) fn names_stand(&self) -> bool {
        self.names_stand
    }

    /// Why the first string that was withheld was not read to its end, or `None` where each was.
    pub(super) fn unread(&self) -> Option<Why> {
        self.withheld.iter().find_map(|withheld| withheld.why)
    }

    /// The line with an empty string in the place of each one that was withheld, for whoever knows
    /// something by it. No id and no folder of Hive is empty, and no count is a string, so a reader
    /// refuses the field and says so. A field that is not there would say something else: a hook
    /// without the id of a sub-agent is one of the session's own agent, and a count that is missing is
    /// zero. Where a harness itself says something by an empty string, or its reader does without the
    /// field, that is what it reads, so whoever gives it the line says what was withheld. The name of a member keeps its words, by which no reader asks for one. Of a line that was
    /// withheld as a whole nothing but an empty string is left.
    pub fn emptied(&self) -> Vec<u8> {
        let mut text = Vec::with_capacity(self.text.len());
        let mut copied = 0;
        for withheld in self.withheld.iter().filter(|withheld| withheld.leaves) {
            text.extend(&self.text[copied..withheld.at.start]);
            text.extend(b"\"\"");
            copied = withheld.at.end;
        }
        text.extend(&self.text[copied..]);
        text
    }
}

/// The line with each value that `finder` finds masked, or `None` where it is clean and stands as it
/// came.
pub fn input(line: &[u8], finder: &dyn Finder) -> Option<Input> {
    input_within(line, finder, Within::ALL)
}

/// The same for whoever has to answer soon. A line that is longer than `within` says is read string by string at
/// once, and one string after the other gives way to words, the longest first, until the rest can be read.
pub(super) fn input_within(line: &[u8], finder: &dyn Finder, within: Within) -> Option<Input> {
    let masked = if line.len() > within.bytes {
        Masked::Held(Held::unread())
    } else {
        mask_in(line, finder, within.layers)
    };
    let held = match masked {
        Masked::Clean => return None,
        Masked::Rewritten(rewritten) => {
            let stood = rewritten.places.iter().flat_map(|place| stood_at(0, place));
            let stood = stood.collect();
            return Some(told(rewritten, Vec::new(), (Vec::new(), stood)));
        }
        Masked::Held(held) => held,
    };
    let read = string_by_string(line, finder, within, held.found().to_vec());
    Some(read.unwrap_or_else(|| {
        let words = withheld(&held, finder);
        let mut text = quoted(&words).into_bytes();
        let withheld = Withheld {
            at: 0..text.len(),
            words,
            secrets: held.found().to_vec(),
            why: Some(held.why()),
            leaves: true,
        };
        text.extend(&line[line.trim_ascii_end().len()..]);
        Input {
            text,
            withheld: vec![withheld],
            found: held.found().to_vec(),
            stood: Vec::new(),
            searched: true,
            names_stand: false,
        }
    }))
}

/// `line`, a text of JSON that nobody searched, with words in the place of all that could hold a value. Its shape
/// stays, or a harness would not take it. These stand as they are: a name of letters, a name with digits or a
/// word of small letters that is too short to be a value, one of [`FORMS`], and a number that is as short. Of a
/// longer one a zero is left. `words` hold no character that JSON escapes.
pub(super) fn unread(line: &[u8], words: &str) -> Vec<u8> {
    let mut text = Vec::new();
    let mut copied = 0;
    let (mut put, mut named) = (0, 0);
    for token in tokens(line).unwrap_or_default() {
        let is = &line[token.at.clone()];
        let was = whole(line, &token);
        let of_letters = is
            .iter()
            .all(|sign| sign.is_ascii_alphabetic() || *sign == b'_');
        let is_short = is.len() < VALUE_LEAST;
        let is_a_name = !token.scalar && is_name(&line[was.end..]);
        let stays = if token.scalar {
            is_short
        } else if is_a_name {
            let has_digits = || {
                is.iter()
                    .all(|sign| sign.is_ascii_alphanumeric() || *sign == b'_')
            };
            of_letters && is.len() <= NAME_MOST || is_short && has_digits()
        } else {
            is_short && of_letters && is.to_ascii_lowercase() == is
        };
        if stays || FORMS.contains(&is) {
            continue;
        }
        text.extend(&line[copied..was.start]);
        copied = was.end;
        if token.scalar {
            text.push(b'0');
            continue;
        }
        put += 1;
        let mut words = Cow::Borrowed(if put > WORDS_MOST { "" } else { words });
        if is_a_name {
            named += 1;
            words = told_apart(&words, named).into();
        }
        text.extend(quoted(&words).into_bytes());
    }
    text.extend(&line[copied..]);
    text
}

/// `text`, one of JSON, of which each list ends once `most` bytes are written, and each object that has
/// [`MEMBERS`] by then. A harness takes a shorter list as it takes a long one, and an object without a member that
/// it asks for it does not take. So every other object stays whole, and what is left is seldom much longer.
pub(super) fn shortened(text: &[u8], most: usize) -> Vec<u8> {
    let mut short = Vec::with_capacity(most);
    // For each object and list that is open whether it is a list, and how many members it has.
    let mut open: Vec<(bool, usize)> = Vec::new();
    // How many are open in the rest of the one that was ended, which is passed over.
    let mut over: Option<usize> = None;
    let mut read = 0;
    let end = text.len()..text.len();
    let places = tokens(text).unwrap_or_default();
    let places = places.iter().map(|token| whole(text, token));
    for at in places.chain([end]) {
        for &sign in &text[read..at.start] {
            match (sign, &mut over) {
                (b'{' | b'[', Some(within)) => *within += 1,
                (b'}' | b']', Some(within @ 1..)) => *within -= 1,
                (b'}' | b']', _) => {
                    over = None;
                    open.pop();
                    short.push(sign);
                }
                (_, Some(_)) => {}
                (b'{' | b'[', None) => {
                    open.push((sign == b'[', 1));
                    short.push(sign);
                }
                (b',', None) => {
                    let full = short.len() >= most;
                    match open.last_mut() {
                        Some((is_a_list, members))
                            if full && (*is_a_list || *members >= MEMBERS) =>
                        {
                            over = Some(0);
                        }
                        within => {
                            if let Some((_, members)) = within {
                                *members += 1;
                            }
                            short.push(sign);
                        }
                    }
                }
                (sign, None) => short.push(sign),
            }
        }
        read = at.end;
        if over.is_none() {
            short.extend(&text[at]);
        }
    }
    short
}

/// `words`, which stand in the place of the name `nth` of those that gave way, so that no two are alike: a reader
/// takes the last of two members of one name for both.
fn told_apart(words: &str, nth: usize) -> String {
    match (words, nth) {
        (words, 1) => words.to_owned(),
        ("", nth) => format!("[{nth}]"),
        (words, nth) => format!("{words} {nth}"),
    }
}

/// The line with each string and each scalar masked by itself, or `None` where it is no JSON or a
/// value stays in it. All of them together take half the work of one text of the length of the line,
/// so that what comes out can be searched as a whole. `found` are the secrets that are known to stand in it.
fn string_by_string(
    line: &[u8],
    finder: &dyn Finder,
    within: Within,
    found: Vec<SecretRef>,
) -> Option<Input> {
    let most = (WORK / 2).saturating_mul(line.len().max(WORK_LEAST));
    let mut input = Input {
        text: Vec::with_capacity(line.len().min(within.bytes)),
        withheld: Vec::new(),
        found,
        stood: Vec::new(),
        searched: true,
        names_stand: true,
    };
    let mut copied = 0;
    let (mut unread, mut named) = (0, 0);
    for (token, masked) in by_strings(line, finder, within.bytes, most.min(within.layers))? {
        let was = whole(line, &token);
        input.text.extend(&line[copied..was.start]);
        copied = was.end;
        let start = input.text.len();
        let leaves = token.scalar || !is_name(&line[was.end..]);
        match masked {
            Masked::Clean => input.text.extend(&line[was]),
            Masked::Rewritten(part) => {
                adds(
                    &mut input.found,
                    part.places.iter().flat_map(|place| &place.secrets),
                );
                let stood = (part.places.iter()).flat_map(|place| stood_at(was.start, place));
                input.stood.extend(stood);
                let at = start..start + part.text.len();
                let alike = part
                    .places
                    .iter()
                    .filter(|place| is_alike(&part.text, place));
                input.withheld.extend(put_in(at, &part.text, alike, leaves));
                input.text.extend(part.text);
            }
            Masked::Held(held) => {
                adds(&mut input.found, held.found());
                input.stood.extend(held.found().iter().map(|secret| Stood {
                    at: Some(was.clone()),
                    secret: secret.clone(),
                }));
                let is_unread = held.why() == Why::Size;
                unread += usize::from(is_unread && !token.scalar);
                let mut words = if unread > WORDS_MOST {
                    String::new()
                } else {
                    withheld(&held, finder)
                };
                if !leaves {
                    input.names_stand = false;
                    named += 1;
                    words = told_apart(&words, named);
                }
                // A number that nobody read stays one, or the line would lose its shape.
                let is_a_number = is_unread && token.scalar;
                if is_a_number && was.len() < VALUE_LEAST {
                    input.text.extend(&line[was]);
                    continue;
                }
                if is_a_number {
                    input.text.push(b'0');
                } else {
                    input.text.extend(quoted(&words).as_bytes());
                }
                input.withheld.push(Withheld {
                    at: start..input.text.len(),
                    words,
                    secrets: held.found().to_vec(),
                    why: Some(held.why()),
                    leaves: leaves && !is_a_number,
                });
            }
        }
    }
    input.text.extend(&line[copied..]);
    // The words hold no escape, so what is written has no more layers than what came, and the work is
    // that of the line.
    let share = Share {
        least: line.len().max(WORK_LEAST),
        layers: usize::MAX,
        left: &mut within.layers.clone(),
    };
    match mask_within(&input.text, finder, share) {
        Masked::Clean => Some(input),
        Masked::Rewritten(rewritten) => {
            let names_stand = input.names_stand;
            moved(input, rewritten).map(|input| Input {
                names_stand,
                ..input
            })
        }
        // Each string was read to its end by itself. Only the orders of the escapes of all of them
        // are too many, and what can be left is a value that takes the marks of JSON between two. The
        // answer says so.
        Masked::Held(held) => {
            input.searched = false;
            let read = held.why() == Why::Layers && !finds(&input.text, finder);
            read.then_some(input)
        }
    }
}

/// Adds to `found` each of `secrets` that is not among them yet.
fn adds<'s>(found: &mut Vec<SecretRef>, secrets: impl IntoIterator<Item = &'s SecretRef>) {
    for secret in secrets {
        if !found.contains(secret) {
            found.push(secret.clone());
        }
    }
}

/// Each secret of `place`, which stands in a text that begins at the byte `from` of the line that came.
fn stood_at(from: usize, place: &Place) -> impl Iterator<Item = Stood> + '_ {
    place.secrets.iter().map(move |secret| Stood {
        at: Some(from + place.was.start..from + place.was.end),
        secret: secret.clone(),
    })
}

/// Whether what follows a string says that it is the name of a member.
fn is_name(behind: &[u8]) -> bool {
    behind.trim_ascii_start().first() == Some(&b':')
}

/// Whether what stands in `place` of `text` is alike for different values: the words of a pattern, or
/// those for a secret that is not named.
fn is_alike(text: &[u8], place: &Place) -> bool {
    let words = &text[place.at.clone()];
    let words = words.strip_prefix(b"\"").unwrap_or(words);
    // The first bytes of both.
    words.starts_with(BARE.trim_end_matches(']').as_bytes())
}

/// The string at `at` in which the words of `places` of `text` were put, or `None` where there are none.
fn put_in<'p>(
    at: Range<usize>,
    text: &[u8],
    places: impl Iterator<Item = &'p Place>,
    leaves: bool,
) -> Option<Withheld> {
    let mut words: Vec<String> = Vec::new();
    let mut secrets: Vec<SecretRef> = Vec::new();
    for place in places {
        let put = String::from_utf8_lossy(&text[place.at.clone()]);
        let put = put.trim_matches('"');
        if !words.iter().any(|word| word == put) {
            words.push(put.to_owned());
        }
        adds(&mut secrets, &place.secrets);
    }
    (!words.is_empty()).then(|| Withheld {
        at,
        words: words.join(" and "),
        secrets,
        why: None,
        leaves,
    })
}

/// The line `rewritten` of which `withheld`, the secrets `found` and where they `stood` are known, and in which places
/// were masked: each string in which words were put there that are alike for different values is withheld as well.
fn told(
    rewritten: Rewritten,
    mut withheld: Vec<Withheld>,
    (mut found, stood): (Vec<SecretRef>, Vec<Stood>),
) -> Input {
    let Rewritten { text, places } = rewritten;
    adds(&mut found, places.iter().flat_map(|place| &place.secrets));
    let alike: Vec<&Place> = places
        .iter()
        .filter(|place| is_alike(&text, place))
        .collect();
    // What is no JSON has no strings, and no adapter reads it.
    let strings = if alike.is_empty() {
        None
    } else {
        tokens(&text)
    };
    let mut alike = alike.into_iter().peekable();
    for token in strings.into_iter().flatten() {
        let at = whole(&text, &token);
        let mut inside = Vec::new();
        while let Some(place) = alike.next_if(|place| place.at.start < at.end) {
            inside.push(place);
        }
        let leaves = !is_name(&text[at.end..]);
        withheld.extend(put_in(at, &text, inside.into_iter(), leaves));
    }
    withheld.sort_by_key(|one| one.at.start);
    // What was masked in it was written over a text that was searched to its end, and searched again.
    Input {
        text,
        withheld,
        found,
        stood,
        searched: true,
        names_stand: true,
    }
}

/// `input` as it is written once more, with what was withheld where it stands then, or `None` where a
/// value was found over the words.
fn moved(input: Input, rewritten: Rewritten) -> Option<Input> {
    let mut withheld = input.withheld;
    for one in &mut withheld {
        let mut start = one.at.start;
        for place in &rewritten.places {
            if place.was.start >= one.at.end {
                break;
            }
            if place.was.end > one.at.start {
                return None;
            }
            // Where this place ends now, and what stands between it and the words.
            start = place.at.end + (one.at.start - place.was.end);
        }
        one.at = start..start + one.at.len();
    }
    Some(told(rewritten, withheld, (input.found, input.stood)))
}

/// What stands for a text that is held: why, and the secrets that were found in it, unless their
/// names would hold a value themselves. It holds nothing else of the text, and no character that
/// JSON escapes.
fn withheld(held: &Held, finder: &dyn Finder) -> String {
    let why = withheld_for(held.why());
    let found: Vec<String> = held.found().iter().take(NAMED).map(words_of).collect();
    let named = format!(
        "[{}, and it holds {}]",
        why.trim_matches(['[', ']']),
        found.join(" and ")
    );
    if found.is_empty() || mask(named.as_bytes(), finder) != Masked::Clean {
        return why;
    }
    named
}

/// What stands for a text that is held for this reason, and in which nothing was found.
fn withheld_for(why: Why) -> String {
    let why = match why {
        Why::Layers => "too many layers of escapes to search it for secrets",
        Why::Size => "too large to search it for secrets",
        Why::Stays => "a secret stays in it",
    };
    format!("[withheld: {why}]")
}

/// The words as a string of JSON.
fn quoted(words: &str) -> String {
    format!("\"{words}\"")
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, Value, json};

    use super::super::mask::{LAYERS, Masked, WORK, mask};
    use super::super::tests::{Planted, handle, pattern};
    use super::{
        Input, MEMBERS, VALUE_LEAST, WORDS_MOST, Why, Within, input, input_within, shortened,
        unread,
    };

    const HANDLE: &str = "vault:acme/reports-db";
    const VALUE: &str = "planted-value-01";
    const DEEP: &str = "[withheld: too many layers of escapes to search it for secrets]";

    /// A backslash behind more layers of escapes than are read.
    fn deep() -> String {
        format!("\\{}", "x5c".repeat(LAYERS + 4))
    }

    /// The input as it is passed on, which holds no value and is not held.
    fn passed(line: &str, finder: &Planted) -> String {
        let text = given(line, finder).into_text();
        assert_eq!(mask(&text, finder), Masked::Clean, "{line}");
        String::from_utf8(text).unwrap_or_else(|why| panic!("{why}"))
    }

    fn given(line: &str, finder: &Planted) -> Input {
        input(line.as_bytes(), finder).unwrap_or_else(|| panic!("clean: {line}"))
    }

    /// The line without what was withheld.
    fn emptied(line: &str, finder: &Planted) -> Value {
        let text = String::from_utf8(given(line, finder).emptied());
        read(&text.unwrap_or_else(|why| panic!("{why}")))
    }

    fn read(line: &str) -> Value {
        serde_json::from_str(line).unwrap_or_else(|why| panic!("{line}: {why}"))
    }

    #[test]
    fn a_clean_line_stands_and_one_with_a_value_takes_the_handle() {
        let finder = Planted::one(VALUE);
        assert_eq!(input(b"{\"cwd\":\"/srv\"}\n", &finder), None);
        assert_eq!(
            passed("{\"cwd\":\"/srv/planted-value-01\"}\n", &finder),
            format!("{{\"cwd\":\"/srv/[{HANDLE}]\"}}\n")
        );
    }

    /// The string that cannot be read to its end gives way alone, and says why. All else of the line
    /// is read, a value in it among them.
    #[test]
    fn a_held_line_is_read_string_by_string() {
        let came = json!({
            "session_id": "0042",
            "cwd": "/srv/planted-value-01",
            "tool_input": { "command": deep(), "timeout": 7 },
            "tool_name": "Bash",
        });
        let now = passed(&format!("{came}\r\n"), &Planted::one(VALUE));
        assert!(now.ends_with("}\r\n"), "{now}");
        let expected = json!({
            "session_id": "0042",
            "cwd": format!("/srv/[{HANDLE}]"),
            "tool_input": { "command": DEEP, "timeout": 7 },
            "tool_name": "Bash",
        });
        assert_eq!(read(&now), expected);
    }

    /// What was found in a string before it was held is named, and nothing else of the string is left.
    #[test]
    fn the_words_name_what_was_found() {
        let came = json!({ "command": format!("login planted-value-01 {}", deep()) }).to_string();
        let named = "[withheld: too many layers of escapes to search it for secrets, and it holds \
                     vault:acme/reports-db]";
        let now = passed(&came, &Planted::one(VALUE));
        assert_eq!(read(&now), json!({ "command": named }));
        // A handle that is a value itself is not named.
        let finder = Planted::new(&[(VALUE, HANDLE), (HANDLE, "vault:b/c")]);
        assert_eq!(read(&passed(&came, &finder)), json!({ "command": DEEP }));
        // Each of two is named, and told to whoever asks what was withheld.
        let finder = Planted::new(&[(VALUE, HANDLE), ("another-planted", "vault:b/c")]);
        let both = format!("planted-value-01 another-planted {}", deep());
        let now = given(&json!([both]).to_string(), &finder);
        let words = named.replace(HANDLE, &format!("{HANDLE} and vault:b/c"));
        assert_eq!(now.text(), json!([words]).to_string().as_bytes());
        let [withheld] = now.withheld() else {
            panic!("one string: {:?}", now.withheld());
        };
        assert_eq!(withheld.secrets, [handle(HANDLE), handle("vault:b/c")]);
    }

    /// Each secret of the line is told once, wherever its values stand and whether the line is masked as
    /// one or string by string.
    #[test]
    fn each_secret_of_a_line_is_told_once() {
        let finder = Planted::new(&[(VALUE, HANDLE), ("another-planted", "vault:b/c")])
            .and_pattern("a key-one", "api-key");
        let two = [handle(HANDLE), pattern("api-key")];
        for (beside, all) in [
            ("a word".to_owned(), false),
            (deep(), false),
            (deep(), true),
        ] {
            let last = if all { "another-planted" } else { "" };
            let came = json!([
                VALUE,
                format!("{VALUE} a key-one"),
                format!("{last}{beside}")
            ]);
            let now = given(&came.to_string(), &finder);
            let mut found = two.to_vec();
            found.extend(all.then(|| handle("vault:b/c")));
            assert_eq!(now.found(), found, "{came}");
        }
        // One of which nothing is left is told as well.
        let now = given(&format!("{VALUE} {}", deep()), &finder);
        assert_eq!(now.found(), [handle(HANDLE)]);
    }

    /// Where a secret stood is told by the bytes of the line that came, whether the line is masked as one or string by
    /// string, and a value that stood over two strings of the second is told without a place.
    #[test]
    fn where_a_secret_stood_is_told_by_the_line_that_came() {
        let finder = Planted::new(&[(VALUE, HANDLE), ("over\",\"two", "vault:b/c")]);
        for beside in ["a word".to_owned(), deep()] {
            let is_whole = beside == "a word";
            let came = json!([format!("a {VALUE}"), beside, "over", "two", VALUE]).to_string();
            let now = given(&came, &finder);
            let (mut placed, mut unplaced) = (Vec::new(), Vec::new());
            for stood in now.stood() {
                match stood.at {
                    Some(at) => placed.push((came[at].to_owned(), stood.secret)),
                    None => unplaced.push(stood.secret),
                }
            }
            let over = handle("vault:b/c");
            let mut is = vec![(VALUE.to_owned(), handle(HANDLE)); 2];
            if is_whole {
                // Each string of the two holds a part of it.
                is.insert(1, ("two".to_owned(), over.clone()));
                is.insert(1, ("over".to_owned(), over.clone()));
            }
            assert_eq!(placed, is, "{is_whole}");
            assert_eq!(unplaced, if is_whole { vec![] } else { vec![over] });
        }
        // One of which nothing is left is told by the whole string.
        let came = json!([format!("{VALUE} {}", deep())]).to_string();
        let now = given(&came, &finder);
        let stood: Vec<_> = now.stood().collect();
        assert_eq!(stood.len(), 1);
        assert_eq!(stood[0].at, Some(1..came.len() - 1));
    }

    /// Two patterns that find texts which overlap have one place and the words of the one that found more,
    /// and both are told. A value inside what a pattern finds has its handle beside the words.
    #[test]
    fn each_secret_of_one_place_is_told() {
        let looks = "[masked: looks like api-key]";
        for beside in ["a word".to_owned(), deep()] {
            let finder = Planted::one(VALUE)
                .and_pattern("a key-one", "api-key")
                .and_pattern("one-two", "token")
                .and_pattern("key=planted-value-01", "api-key");
            let came = json!({ "a": "a key-one-two", "d": beside }).to_string();
            let now = given(&came, &finder);
            let first = &now.withheld()[0];
            assert_eq!(first.words, looks);
            assert_eq!(first.secrets, [pattern("api-key"), pattern("token")]);
            let came = json!({ "a": format!("key={VALUE}"), "d": beside }).to_string();
            let now = given(&came, &finder);
            let first = &now.withheld()[0];
            assert_eq!(
                now.text()[first.at.clone()],
                *format!("\"{looks}[{HANDLE}]\"").as_bytes()
            );
            assert_eq!(
                (first.words.as_str(), &first.secrets[..]),
                (looks, &[pattern("api-key")][..])
            );
        }
    }

    /// A line that no reading takes apart gives way whole: one that is no JSON, and one whose value
    /// stands in the marks of JSON.
    #[test]
    fn a_line_that_stays_held_gives_way_whole() {
        let finder = Planted::one(VALUE);
        assert_eq!(
            passed(&format!("a {} b\n", deep()), &finder),
            format!("\"{DEEP}\"\n")
        );
        let finder = Planted::one("},{},{},{},{");
        assert_eq!(
            passed("[{},{},{},{},{},{}]", &finder),
            format!("\"[withheld: a secret stays in it, and it holds {HANDLE}]\"")
        );
        // The value takes a part of the words that stand for a string.
        let finder = Planted::one("secrets]\",\"b\":\"x");
        let came = json!({ "a": deep(), "b": "xy" }).to_string();
        assert_eq!(passed(&came, &finder), format!("\"{DEEP}\""));
    }

    /// What was withheld is told by its place, and an empty string can stand there.
    #[test]
    fn what_was_withheld_is_told_and_can_be_emptied() {
        let finder = Planted::one(VALUE);
        let came = json!({
            "cwd": deep(),
            "session_id": VALUE,
            "message": [deep(), "a word"],
        });
        let now = given(&came.to_string(), &finder);
        let words: Vec<&[u8]> = (now.withheld().iter())
            .map(|withheld| &now.text()[withheld.at.clone()])
            .collect();
        assert_eq!(words, [format!("\"{DEEP}\"").as_bytes(); 2]);
        assert_eq!(
            emptied(&came.to_string(), &finder),
            json!({ "cwd": "", "session_id": HANDLE, "message": ["", "a word"] })
        );
        // One without a string that was withheld is what it is.
        let clean = json!({ "cwd": VALUE });
        assert!(given(&clean.to_string(), &finder).withheld().is_empty());
        assert_eq!(
            emptied(&clean.to_string(), &finder),
            json!({ "cwd": HANDLE })
        );
        // Two names that give way are told apart, or a reader would take the last member for both.
        let other = format!("{}a", deep());
        let two = json!({ deep(): 1, other: 2 }).to_string();
        let second = format!("{DEEP} 2");
        assert_eq!(emptied(&two, &finder), json!({ DEEP: 1, second: 2 }));
        // The name of a member stays with its words, and all beside it is what it is.
        let named = json!({ "cwd": "/srv", "said": { deep(): deep() } }).to_string();
        assert_eq!(
            emptied(&named, &finder),
            json!({ "cwd": "/srv", "said": { DEEP: "" } })
        );
        let line = format!("a {} b\r\n", deep());
        assert_eq!(given(&line, &finder).emptied(), b"\"\"\r\n");
    }

    /// Two values that one pattern finds take the same words, so nothing is known by a string that holds
    /// them. It is told and can be emptied, and its text stays for whoever reads it. A string with a
    /// handle is what it is.
    #[test]
    fn what_a_pattern_masked_is_no_identity() {
        let finder = Planted::one(VALUE)
            .and_pattern("key-one", "api-key")
            .and_pattern("key-two", "api-key")
            .and_pattern("123456789012", "number");
        let looks = "[masked: looks like api-key]";
        // Once as a line that is masked as a whole, and once string by string.
        for beside in ["a word".to_owned(), deep()] {
            for key in ["key-one", "key-two"] {
                let came = json!({
                    "a": format!("/srv/{key}/{key}"),
                    "b": VALUE,
                    "c": 123_456_789_012_u64,
                    "d": beside,
                });
                let now = given(&came.to_string(), &finder);
                let line: Value = serde_json::from_slice(now.text()).expect("the line stays JSON");
                assert_eq!(line["a"], format!("/srv/{looks}/{looks}"));
                assert_eq!(line["b"], HANDLE);
                let words = now.withheld().iter().map(|one| one.words.as_str());
                let words: Vec<&str> = words.filter(|words| *words != DEEP).collect();
                assert_eq!(words, [looks, "[masked: looks like number]"]);
                assert_eq!(now.withheld()[0].secrets, [pattern("api-key")]);
                let first = &now.text()[now.withheld()[0].at.clone()];
                assert_eq!(first, line["a"].to_string().as_bytes());
                let emptied = emptied(&came.to_string(), &finder);
                assert_eq!((&emptied["a"], &emptied["c"]), (&json!(""), &json!("")));
                assert_eq!(emptied["b"], HANDLE);
            }
        }
        // Of two patterns in one string both are told, with what each found.
        for beside in ["a word".to_owned(), deep()] {
            let came = json!({ "a": "key-one 123456789012", "d": beside }).to_string();
            let now = given(&came, &finder);
            let first = &now.withheld()[0];
            assert_eq!(
                first.words,
                format!("{looks} and [masked: looks like number]")
            );
            assert_eq!(first.secrets, [pattern("api-key"), pattern("number")]);
        }
        // The name of a member keeps the words.
        let named = json!({ "key-one": 1 }).to_string();
        assert_eq!(emptied(&named, &finder), json!({ looks: 1 }));
        let named = json!({ "key-one": 1, "d": deep() }).to_string();
        assert_eq!(emptied(&named, &finder), json!({ looks: 1, "d": "" }));
        // Of a line that a value goes through from string to string, each string is told.
        let finder = Planted::one(VALUE).and_pattern("7,8,9,10", "numbers");
        for beside in ["a word".to_owned(), deep()] {
            let came = json!({ "a": [7, 8, 9, 10], "b": beside, "c": "a word" });
            let emptied = emptied(&came.to_string(), &finder);
            assert!(!emptied.to_string().contains("masked"), "{emptied}");
            assert_eq!(emptied["c"], "a word");
        }
        // Words that stood there when the line came are its own.
        let finder = Planted::one(VALUE);
        let quoted = json!({ "a": looks, "b": VALUE }).to_string();
        assert!(given(&quoted, &finder).withheld().is_empty());
    }

    /// The words for a secret whose name holds a value are alike for each such secret.
    #[test]
    fn a_secret_that_is_not_named_is_no_identity() {
        let finder = Planted::new(&[("reports-db-one", "vault:acme/reports-db-one")]);
        let came = json!({ "cwd": "/srv/reports-db-one", "n": 1 }).to_string();
        let now = given(&came, &finder);
        assert_eq!(now.withheld().len(), 1);
        assert_eq!(now.withheld()[0].words, "[masked]");
        assert_eq!(emptied(&came, &finder), json!({ "cwd": "", "n": 1 }));
    }

    /// Where a value takes marks of JSON between two strings, the places of what was withheld are
    /// those of the line as it is written then.
    #[test]
    fn the_places_of_what_was_withheld_are_those_of_the_line_as_it_is_passed_on() {
        let finder = Planted::new(&[("123456789012", HANDLE), ("7,8,9,10", "vault:b/c")]);
        let came = json!({ "a": [7, 8, 9, 10], "b": deep(), "c": 123_456_789_012_u64 });
        let now = given(&came.to_string(), &finder);
        for withheld in now.withheld() {
            assert_eq!(
                &now.text()[withheld.at.clone()],
                format!("\"{DEEP}\"").as_bytes()
            );
        }
        assert_eq!(now.withheld().len(), 1);
        assert_eq!(mask(now.text(), &finder), Masked::Clean);
        assert!(now.names_stand());
        // A name that gave way is told also where the line is written once more.
        let came = format!("{{\"a\":[7,8,9,10],{}:1}}", json!(deep()));
        assert!(!given(&came, &finder).names_stand());
    }

    /// What stands right beside a string, as in a line that was written wrongly, is none of it.
    #[test]
    fn what_stands_right_beside_a_string_is_told_by_itself() {
        let finder = Planted::one(VALUE).and_pattern("123456789012", "number");
        let now = given(r#"["a word"123456789012]"#, &finder);
        assert_eq!(now.withheld().len(), 1, "{:?}", now.withheld());
        assert_eq!(now.emptied(), br#"["a word"""]"#);
        // The number gives way once the line is searched as a whole.
        let finder = Planted::one("quiet\",1234");
        let now = given(&format!("[\"quiet\",1234{}]", json!(deep())), &finder);
        let withheld = now.withheld().iter().map(|one| &now.text()[one.at.clone()]);
        assert_eq!(
            withheld.collect::<Vec<_>>(),
            [format!("\"{DEEP}\"").as_bytes()]
        );
    }

    /// Many strings, each with more work in it than its share, take together no more than one text of
    /// the length of the line. Those that are left give way. The shortest are read first, so that an id
    /// or a folder is read wherever it stands.
    #[test]
    fn many_strings_share_the_work_of_one_line() {
        let finder = Planted::one(VALUE);
        // Three layers of each of two kinds, in a string of JSON, are 23 layers in all orders.
        let text = format!(
            "{}\\{} %{}",
            "a word ".repeat(28),
            "x5c".repeat(3),
            "25".repeat(3)
        );
        assert_eq!(
            input(Value::from(text.as_str()).to_string().as_bytes(), &finder),
            None
        );
        let mut strings = vec![Value::from(text.as_str()); 1000];
        let folder = r"C:\work\shop";
        // The last of them holds the line as a whole, so that each is read by itself.
        strings.extend([VALUE.into(), folder.into(), deep().into()]);
        // The longest is read last, when no work is left, and has no escape that would need some.
        let plain = "a word ".repeat(60);
        strings.push(format!("{plain}{VALUE}").into());
        let came = Value::from(strings).to_string();
        let before = finder.asked();
        let now = given(&came, &finder);
        let times = (finder.asked() - before) / came.len();
        assert!(times <= 3 * WORK, "asked about {times} times the line");
        let withheld = now.withheld().len();
        assert!((2..1000).contains(&withheld), "{withheld} are withheld");
        let now: Value = serde_json::from_slice(now.text()).expect("the line stays JSON");
        assert_eq!(now[0], text.as_str());
        assert_eq!(now[999], DEEP);
        assert_eq!(now[1000], HANDLE);
        assert_eq!(now[1001], folder);
        assert_eq!(now[1002], DEEP);
        assert_eq!(now[1003], format!("{plain}{HANDLE}"));
    }

    const LARGE: &str = "[withheld: too large to search it for secrets]";

    /// A line that is longer than its door reads is read string by string, the shortest first, and what is over
    /// the bound gives way to words, though nobody knows whether a value stands in it.
    #[test]
    fn a_line_over_the_bound_keeps_its_short_strings() {
        let finder = Planted::one(VALUE);
        let long = "a line ".repeat(100);
        let came = json!({ "err": format!("a {VALUE}"), "file": "a.rs", "lines": 7, "out": long });
        let came = came.to_string();
        let within = |came: &str, bytes| {
            let within = Within {
                bytes,
                layers: usize::MAX,
            };
            input_within(came.as_bytes(), &finder, within).expect("a value stands in it")
        };
        // As long as the line, all of it is searched as one.
        let whole = within(&came, came.len());
        assert_eq!(Some(&whole), input(came.as_bytes(), &finder).as_ref());
        let over = within(&came, long.len());
        let now: Value = serde_json::from_slice(over.text()).expect("the line stays JSON");
        let err = format!("a {HANDLE}");
        assert_eq!(
            now,
            json!({ "err": err, "file": "a.rs", "lines": 7, "out": LARGE })
        );
        assert_eq!(over.found(), whole.found());
        // A string that is held for its layers says what was found in it until then.
        let came = json!({ "held": format!("{VALUE} {}", deep()), "out": long }).to_string();
        assert_eq!(within(&came, long.len()).found(), whole.found());
        // With no byte to read nothing stays but what is empty, and a number that is too short to be a value.
        let none = within(r#"["a.rs","",12345678901,123456789012]"#, 0);
        let now = String::from_utf8_lossy(none.text());
        assert_eq!(read(&now), json!([LARGE, "", 12_345_678_901_u64, 0]));
        assert!(none.found().is_empty());
        // A number stays one where the line is emptied, too.
        let emptied = none.emptied();
        assert_eq!(emptied, br#"["","",12345678901,0]"#);
        // Of many that nobody read the first say so, and the others are empty.
        let many = Value::from(vec!["a"; 2 * WORDS_MOST]).to_string();
        let now = read(&String::from_utf8_lossy(within(&many, 0).text()));
        let of_each = [vec![LARGE; WORDS_MOST], vec![""; WORDS_MOST]].concat();
        assert_eq!(now, Value::from(of_each));
    }

    /// To read a string takes longer than its bytes say, so each counts as 32 bytes at the least, but for one that
    /// is empty, which is not read.
    #[test]
    fn many_short_strings_count_by_their_number() {
        let finder = Planted::one(VALUE);
        let within = |strings: Vec<&str>, bytes| {
            let within = Within {
                bytes,
                layers: usize::MAX,
            };
            let came = Value::from(strings).to_string();
            let read = input_within(came.as_bytes(), &finder, within);
            let read = read.expect("it is longer than is read");
            let now: Vec<String> = serde_json::from_slice(read.text()).expect("strings");
            now.iter().filter(|one| *one == "a").count()
        };
        assert_eq!(within(vec!["a"; 100], 64), 2);
        assert_eq!(within([vec![""; 100], vec!["a"; 3]].concat(), 96), 3);
    }

    /// Why a string was not read is told of the first one, and of none where each was read, whatever was found.
    #[test]
    fn a_line_says_why_a_string_of_it_was_not_read() {
        let finder = Planted::one(VALUE);
        let within = |came: Value, bytes| {
            let within = Within {
                bytes,
                layers: usize::MAX,
            };
            let read = input_within(came.to_string().as_bytes(), &finder, within);
            read.expect("not clean").unread()
        };
        let long = "a ".repeat(100);
        assert_eq!(within(json!([VALUE, long]), usize::MAX), None);
        assert_eq!(within(json!([VALUE, long]), 100), Some(Why::Size));
        assert_eq!(
            within(json!([deep(), VALUE]), usize::MAX),
            Some(Why::Layers)
        );
        assert_eq!(within(json!([long, deep()]), 100), Some(Why::Size));
        assert_eq!(within(json!([deep(), long]), 100), Some(Why::Layers));
    }

    /// The bound of the layers holds for the line as one and for its strings together.
    #[test]
    fn a_line_with_more_layers_than_its_door_reads_is_held_string_by_string() {
        let finder = Planted::one(VALUE);
        let layers = "\\n%25".repeat(200);
        let came = json!({ "file": "a.rs", "out": layers, "value": VALUE }).to_string();
        let within = |layers| {
            let within = Within {
                bytes: usize::MAX,
                layers,
            };
            let read =
                input_within(came.as_bytes(), &finder, within).expect("a value stands in it");
            serde_json::from_slice::<Value>(read.text()).expect("the line stays JSON")
        };
        let masked = json!({ "file": "a.rs", "out": layers, "value": HANDLE });
        assert_eq!(within(1 << 20), masked);
        let bounded = json!({ "file": "a.rs", "out": DEEP, "value": HANDLE });
        assert_eq!(within(1 << 10), bounded);
    }

    /// Of a text that nobody read the shape stays, and nothing that could be a value.
    /// A list ends where the text is long enough, wherever it stands, and an object keeps each member that a harness
    /// can ask for.
    #[test]
    fn of_a_text_that_is_made_shorter_the_lists_end_and_the_objects_stay() {
        let short = |text: &str, most| {
            let short = String::from_utf8(shortened(text.as_bytes(), most));
            short.unwrap_or_else(|why| panic!("{why}"))
        };
        for (text, most, is) in [
            ("[1, 2, 3]", 9, "[1, 2, 3]"),
            ("[1, 2, 3]", 5, "[1, 2]"),
            ("[1, 2, 3]", 0, "[1]"),
            ("[]", 0, "[]"),
            (r#"["a,]", "b"] "#, 0, r#"["a,]"] "#),
            (r#"[[1, 2], [3], {"a": [4, 5]}]"#, 0, "[[1]]"),
            (r#"[1, [2, "]", {"a": "]"}], 3]"#, 2, "[1]"),
            (
                r#"{"a": [1, [2], 3], "b": {"c": [4, 5], "d": 6}, "e": []}"#,
                0,
                r#"{"a": [1], "b": {"c": [4], "d": 6}, "e": []}"#,
            ),
            (
                r#"{"a": [1, {"b": 2, "c": 3}, 4]}"#,
                9,
                r#"{"a": [1, {"b": 2, "c": 3}]}"#,
            ),
        ] {
            assert_eq!(short(text, most), is, "{text} in {most}");
        }
        let many = |count: usize| {
            let members: Vec<String> = (0..count).map(|n| format!("\"a{n}\":{n}")).collect();
            format!("{{{}}}", members.join(","))
        };
        assert_eq!(short(&many(MEMBERS), 0), many(MEMBERS));
        assert_eq!(short(&many(MEMBERS + 9), 0), many(MEMBERS));
        assert_eq!(short(&many(MEMBERS + 9), 1 << 20), many(MEMBERS + 9));
    }

    #[test]
    fn of_an_unread_text_the_shape_stays() {
        let unread = |came: Value| {
            let text = String::from_utf8(unread(came.to_string().as_bytes(), LARGE));
            read(&text.unwrap_or_else(|why| panic!("{why}")))
        };
        let shape = json!({
            "type": "text", "mode": "files_with_matches", "status": "async_launched", "isImage": false,
            "none": null, "lines": 7, "ratio": -1.5e3, "content": [{ "type": "image" }], "empty": "",
            "file": { "base64": "", "type": "image/png" },
        });
        assert_eq!(unread(shape.clone()), shape);
        // The result of a worker, as a harness gives it.
        let of_a_worker = |said: &str| {
            json!({
                "status": "completed", "prompt": said, "agentId": said, "agentType": said,
                "content": [{ "type": "text", "text": said }],
                "totalDurationMs": 81234, "totalTokens": 23456, "totalToolUseCount": 7,
                "usage": {
                    "input_tokens": 4, "cache_creation_input_tokens": 1234,
                    "cache_read_input_tokens": 21000, "output_tokens": 987,
                    "server_tool_use": { "web_search_requests": 0, "web_fetch_requests": 0 },
                    "service_tier": "standard", "inference_geo": null, "speed": "standard",
                    "cache_creation": {
                        "ephemeral_1h_input_tokens": 0, "ephemeral_5m_input_tokens": 1234,
                    },
                },
            })
        };
        assert_eq!(unread(of_a_worker("It says a1.")), of_a_worker(LARGE));
        // One that goes on beside the session, a command that does, and an image that was read.
        let beside = |said: &str| {
            json!([
                {
                    "isAsync": true, "status": "async_launched", "agentId": said,
                    "description": said, "prompt": said, "outputFile": said,
                    "canReadOutputFile": true,
                },
                {
                    "stdout": "", "stderr": "", "interrupted": false, "isImage": false,
                    "noOutputExpected": false, "backgroundTaskId": said,
                },
                {
                    "type": "image",
                    "file": {
                        "base64": said, "type": "image/png", "originalSize": 34567,
                        "dimensions": {
                            "originalWidth": 800, "originalHeight": 600,
                            "displayWidth": 800, "displayHeight": 600,
                        },
                    },
                },
            ])
        };
        assert_eq!(unread(beside("iVBORw0KGgo=")), beside(LARGE));
        let word = "a".repeat(VALUE_LEAST);
        assert_eq!(
            unread(json!({
                "stdout": "ls", "path": "a.rs", "word": word, "short": &word[1..], "Mode": "Text",
                "number": 123_456_789_012_u64, "n": 12_345_678_901_u64, "e\u{301}": "é",
            })),
            json!({
                "stdout": "ls", "path": LARGE, "word": LARGE, "short": &word[1..], "Mode": LARGE,
                "number": 0, "n": 12_345_678_901_u64, LARGE: LARGE,
            })
        );
        // A name with digits stays where it is too short to be a value, and no two that give way are alike.
        let names = unread(json!({ "a_1": 1, "a1234567890": 2, "a-1": 3, "a12345678901": 4 }));
        let second = format!("{LARGE} 2");
        assert_eq!(
            names,
            json!({ "a_1": 1, "a1234567890": 2, LARGE: 3, second: 4 })
        );
        let many: Vec<String> = (0..2 * WORDS_MOST)
            .map(|n| format!("\"a-{n}\":{n}"))
            .collect();
        let many = unread(read(&format!("{{{}}}", many.join(","))));
        let values: Vec<_> = many.as_object().into_iter().flat_map(Map::values).collect();
        let mut values: Vec<_> = values.into_iter().filter_map(Value::as_u64).collect();
        values.sort_unstable();
        assert_eq!(values, (0..2 * WORDS_MOST as u64).collect::<Vec<_>>());
        // The words stand for the first strings alone, so that many short ones do not grow.
        let many = unread(Value::from(vec!["a.rs"; WORDS_MOST + 2]));
        let words = |is: &str| {
            (many.as_array().into_iter().flatten())
                .filter(|one| *one == is)
                .count()
        };
        assert_eq!((words(LARGE), words("")), (WORDS_MOST, 2));
    }

    /// One short string with more layers than are read gives way alone, also in a long line in which
    /// every byte stands beside an escape, and where it could be read to its end by itself.
    #[test]
    fn a_string_of_too_many_layers_never_costs_the_line() {
        let finder = Planted::one(VALUE);
        let many = format!("\\{} %{}", "x5c".repeat(6), "25".repeat(6));
        assert_eq!(
            input(Value::from(many.as_str()).to_string().as_bytes(), &finder),
            None
        );
        let long = "\\n a line".repeat(20_000);
        let came = json!({ "cwd": "/srv/shop", "many": many, "message": long }).to_string();
        let now = given(&came, &finder);
        let now: Value = serde_json::from_slice(now.text()).expect("the line stays JSON");
        assert_eq!(
            now,
            json!({ "cwd": "/srv/shop", "many": DEEP, "message": long })
        );
    }

    /// Strings of which each has few layers can have very many together, each an order of the escapes
    /// of all. Each was read to its end then, and the line is passed on.
    #[test]
    fn strings_that_are_each_read_pass_also_where_the_line_has_too_many_layers() {
        let finder = Planted::one(VALUE);
        let one = format!("\\{}", "x5c".repeat(10));
        let other = format!("%{}", "25".repeat(10));
        let came = json!([one, "a word", other, VALUE]).to_string();
        let whole = mask(came.as_bytes(), &finder);
        assert!(matches!(whole, Masked::Held(_)), "{whole:?}");
        let now = given(&came, &finder);
        let now: Value = serde_json::from_slice(now.text()).expect("the line stays JSON");
        assert_eq!(now, json!([one, "a word", other, HANDLE]));
    }

    /// A value that takes the marks of JSON between two strings, written with an escape, is found in a line
    /// that is searched as a whole. Where the strings of a line have too many layers together it is not,
    /// and the answer says that the line was not searched to its end. It says so in no other case.
    #[test]
    fn a_line_that_was_not_searched_to_its_end_says_so() {
        let finder = Planted::one("planted\",\"b\":\"value");
        let call = r#"{"a":"plante\u0064","b":"value"}"#;
        for (layers, searched) in [(2, true), (12, false)] {
            let one = format!("\\{}", "x5c".repeat(layers));
            let other = format!("%{}", "25".repeat(layers));
            for beside in ["", "planted\",\"b\":\"value"] {
                let beside = json!([one, other, beside]);
                let came = format!("{{\"beside\":{beside},\"call\":{call}}}");
                let now = given(&came, &finder);
                let stands = String::from_utf8_lossy(now.text()).contains(call);
                assert_eq!((now.searched(), stands), (searched, !searched), "{came}");
            }
        }
        // Where such a value stands there without an escape, the line is not passed on.
        let one = format!("\\{}", "x5c".repeat(12));
        let other = format!("%{}", "25".repeat(12));
        let beside = json!([one, other]);
        let came = format!("{{\"beside\":{beside},\"a\":\"planted\",\"b\":\"value\"}}");
        let named = DEEP.replace(']', &format!(", and it holds {HANDLE}]"));
        assert_eq!(passed(&came, &finder), format!("\"{named}\""));
        // A string that is held gives way to words, and what comes out is searched with them.
        let finder = Planted::one(VALUE);
        for came in [
            json!([VALUE]).to_string(),
            json!([deep(), VALUE]).to_string(),
            json!([deep()]).to_string(),
            format!("no JSON {}", deep()),
        ] {
            assert!(given(&came, &finder).searched(), "{came}");
        }
    }
}
