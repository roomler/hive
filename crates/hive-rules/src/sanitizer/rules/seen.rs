//! What stands in the text that an ask carries, as it was searched before the list is asked.
//!
//! An ask has a few milliseconds ([`ASK_MOST`](crate::list::asker::ASK_MOST)), and one that takes longer holds
//! up those of every other session. A search takes as long as its text is, and longer for one that is made to
//! take long. So no rule searches: whoever makes an ask searches its text first, on a thread that no other
//! session waits for ([`seen`]), and the rules go by what that gave ([`Seen`]). What goes on in the place of a
//! result is written then as well, since that takes as long as the result is. A rule gives on what was written.
//!
//! **The search has an end.** It reads [`SEARCHED_MOST`] bytes of a text at the most, and [`LAYERS_MOST`] of its
//! layers of escapes. A text with more of either was not searched to its end, and the rules take it for one in
//! which a value may stand. So they take one that nobody searched, as where the search was not back in time
//! ([`Seen::nobody`]).

use std::collections::BTreeMap;
use std::hash::{BuildHasher as _, RandomState};
use std::sync::LazyLock;

use hive_core::handle::SecretRef;
use serde_json::value::RawValue;

use super::super::images::mended;
use super::super::input::{Within, input_within, shortened, unread};
use super::super::mask::mask_in;
use super::super::{Finder, Masked, Place, Rewritten, Why, mask};
use crate::contract::Subject;

/// The most bytes of the text of an ask that are searched. A longer one in which nothing was found passes all the
/// same where the whole input was searched that brought it ([`Seen::clean`]).
pub const SEARCHED_MOST: usize = 1024 * 1024;

/// The most bytes that the layers of escapes of such a text hold together, with what is searched again in it.
pub const LAYERS_MOST: usize = 1024 * 1024;

/// The most bytes of a result that are written over within the ask, where nobody put anything down before it.
const WRITTEN_MOST: usize = 64 * 1024;

/// The most places that a reason names.
const NAMED: usize = 3;

/// The most bytes of the name of a member that a reason names.
const NAME_MOST: usize = 64;

/// Which text it is that something was seen in, by its length and by hashes of it, of the part that can be searched
/// ([`SEARCHED_MOST`]) and of its ends. The key of the hashes is that of
/// this process, so none of them says anything of a text to whoever reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OfText {
    length: usize,
    whole: u64,
    ends: u64,
}

/// The bytes at each end of a text by which it is told from another where there is no time to read all of it.
const ENDS: usize = 4 * 1024;

static KEY: LazyLock<RandomState> = LazyLock::new(RandomState::new);

impl OfText {
    /// The text that `subject` carries. It takes up to a millisecond, so it is asked before the list is.
    pub fn of(subject: &Subject) -> Self {
        let (text, ends) = Self::parts(subject);
        Self {
            length: text.len(),
            whole: KEY.hash_one(&text[..text.len().min(SEARCHED_MOST)]),
            ends,
        }
    }

    /// Whether `subject` can carry this text, by its length and its ends. It takes as long for each text, so a rule
    /// can ask it.
    pub fn can_be(&self, subject: &Subject) -> bool {
        let (text, ends) = Self::parts(subject);
        (text.len(), ends) == (self.length, self.ends)
    }

    /// The text that `subject` carries, with the hash of its kind and of its ends.
    fn parts(subject: &Subject) -> (&[u8], u64) {
        let text = match subject {
            Subject::Prompt { text, .. } => text.as_str(),
            Subject::ToolCall { input, .. } | Subject::Spawn { input, .. } => input.get(),
            Subject::ToolResult { output, .. } => output.get(),
            Subject::Lifecycle => "",
        };
        let text = text.as_bytes();
        let first = &text[..text.len().min(ENDS)];
        let last = &text[text.len().saturating_sub(ENDS)..];
        let kind = std::mem::discriminant(subject);
        (text, KEY.hash_one((kind, first, last)))
    }
}

/// What the search of a text gave. It holds no value.
#[derive(Clone, Debug)]
pub struct Seen {
    /// The text, or `None` where it was searched as a part of what brought it.
    of: Option<OfText>,
    unsearched: Option<Unsearched>,
    secrets: Vec<SecretRef>,
    stands: String,
    /// The result that goes on in the place of the one that came.
    masked: Option<Box<RawValue>>,
    /// What it does not say itself.
    unsaid: Unsaid,
}

/// What is to be said beside a result that was written over, since it does not say so itself.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) struct Unsaid {
    /// Whether it was cut.
    pub(super) cut: bool,
    /// Whether an image or a document in it gave way.
    pub(super) image: bool,
}

/// Why a text was not searched to its end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unsearched {
    /// Nobody searched it, or the search was not back in time.
    Nobody,
    /// The daemon, which searches it, did not answer.
    Silent,
    /// The same, and it says that it starts.
    Starts,
    /// The daemon knows no session of this name, though the hook is of one that it launched.
    Unknown,
    /// Its layers of escapes hold more than is read.
    Layers,
    /// It is longer than is read.
    Long,
    /// It was, and a secret that was found cannot be masked in it.
    Stays,
}

impl Unsearched {
    /// What is to be said of the text, without its subject.
    pub fn words(self) -> &'static str {
        match self {
            Self::Nobody => "was not searched for secrets in time",
            Self::Silent => {
                "could not be searched for secrets, since the daemon of Hive does not answer"
            }
            Self::Starts => {
                "could not be searched for secrets, since the daemon of Hive is starting"
            }
            Self::Unknown => {
                "could not be searched for secrets, since Hive does not know this session any more: its id changed, \
                 as at a `/clear`"
            }
            Self::Layers => "has too many layers of escapes to be searched to its end",
            Self::Long => "is too long to be searched for secrets",
            Self::Stays => "holds a secret that cannot be masked in it",
        }
    }
}

impl From<Why> for Unsearched {
    fn from(why: Why) -> Self {
        match why {
            Why::Layers => Self::Layers,
            Why::Size => Self::Long,
            Why::Stays => Self::Stays,
        }
    }
}

impl Seen {
    /// What is seen in a text that was searched to its end, by itself or as a part of what brought it, and in
    /// which nothing was found.
    pub fn clean() -> Self {
        Self {
            of: None,
            unsearched: None,
            secrets: Vec::new(),
            stands: String::new(),
            masked: None,
            unsaid: Unsaid::default(),
        }
    }

    /// What is seen in the text that `subject` carries, which nobody searched, or not in time. In the place of a
    /// result words are written over all of it that could hold a value, before the ask as in a search ([`seen`]).
    pub fn nobody(subject: &Subject) -> Self {
        Self::not_searched(subject, Unsearched::Nobody)
    }

    /// The same, where it is known `why` nobody did.
    pub(super) fn not_searched(subject: &Subject, why: Unsearched) -> Self {
        let (masked, unsaid) = unread_in(subject, why).unzip();
        Self {
            of: Some(OfText::of(subject)),
            unsearched: Some(why),
            masked,
            unsaid: unsaid.unwrap_or_default(),
            ..Self::clean()
        }
    }

    /// What is said of the text that `subject` carries where nobody put down anything of it before the ask, so that
    /// little time is left. In the place of a result that is longer than [`WRITTEN_MOST`] stand words alone, for which
    /// a harness may give the one that came. A shorter one is written over as in [`Seen::nobody`].
    pub fn nothing(subject: &Subject) -> Self {
        let (masked, unsaid) = match subject {
            Subject::ToolResult { output, .. } if output.get().len() > WRITTEN_MOST => {
                let words = words_alone(&unsearched_for(Unsearched::Nobody));
                (Some(words), None)
            }
            _ => unread_in(subject, Unsearched::Nobody).unzip(),
        };
        Self {
            unsearched: Some(Unsearched::Nobody),
            masked,
            unsaid: unsaid.unwrap_or_default(),
            ..Self::clean()
        }
    }

    /// Whether this was seen in the text `of`. What was seen in a part of a whole that was searched is said of each.
    pub fn is_of(&self, of: &OfText) -> bool {
        self.of.is_none_or(|is| is == *of)
    }

    /// Whether lists of the result that goes on end before their end, or objects of many members do. It says so
    /// nowhere itself, since a harness may take no other member.
    pub fn is_cut(&self) -> bool {
        self.unsaid.cut
    }

    /// Whether an image or a document of the result that goes on gave way. An image of one point that stands in its
    /// place says so nowhere.
    pub fn is_without_an_image(&self) -> bool {
        self.unsaid.image
    }

    /// Whether all of it was searched, and nothing was found.
    pub fn is_clean(&self) -> bool {
        self.unsearched.is_none() && self.secrets.is_empty()
    }

    /// Why it was not searched to its end, or `None` where it was.
    pub fn unsearched(&self) -> Option<Unsearched> {
        self.unsearched
    }

    /// The secrets that were found, each once. Of a text that was not searched to its end they are those that
    /// were found until then, and there can be none.
    pub fn secrets(&self) -> &[SecretRef] {
        &self.secrets
    }

    /// The secrets in words, with the place of each where it is known, or `None` where nothing was found. The
    /// words name neither a value nor how long one is.
    pub fn stands(&self) -> Option<&str> {
        Some(self.stands.as_str()).filter(|stands| !stands.is_empty())
    }

    /// The result that goes on in the place of the one that came, with words in the place of each value and of all
    /// that was not searched, or `None` where nothing changes in it.
    pub fn masked(&self) -> Option<&RawValue> {
        self.masked.as_deref()
    }
}

/// The words in the place of what was not searched, for this reason. The call of a result has run, so whoever is told
/// to make it again is told that too.
fn unsearched_for(why: Unsearched) -> String {
    let again = match why {
        Unsearched::Silent => ". The call ran. Make it again later, where that does no harm",
        Unsearched::Starts => ". The call ran. Make it again in a moment, where that does no harm",
        Unsearched::Unknown => ". The call ran. Tell the person that another session is needed",
        _ => "",
    };
    format!("[withheld: it {}{again}]", why.words())
}

/// The result that `subject` carries with these words over all of it that could hold a value, and what is said beside it,
/// or `None` where nothing in it could.
fn unread_in(subject: &Subject, why: Unsearched) -> Option<(Box<RawValue>, Unsaid)> {
    let Subject::ToolResult { output, .. } = subject else {
        return None;
    };
    let came = output.get().as_bytes();
    let is = unread(came, &unsearched_for(why));
    (is != came).then(|| {
        let (is, unsaid) = short(is);
        (as_json(is), unsaid)
    })
}

/// The result `text`, which was written over the one that came, as it goes on. An image whose data was written over
/// gives way to one that is an image. The result is copied within the ask, once for the rules after this one and once
/// for the answer, so that of a long one the first [`SEARCHED_MOST`] bytes stay. With it goes what is said beside it.
fn short(text: Vec<u8>) -> (Vec<u8>, Unsaid) {
    let (text, image) = mended(text);
    if text.len() <= SEARCHED_MOST {
        return (text, Unsaid { cut: false, image });
    }
    let short = shortened(&text, SEARCHED_MOST);
    let cut = short.len() < text.len();
    (short, Unsaid { cut, image })
}

/// `text`, which was written over a text of JSON and is one, or words in its place where it is none.
fn as_json(text: Vec<u8>) -> Box<RawValue> {
    String::from_utf8(text)
        .ok()
        .and_then(|text| RawValue::from_string(text).ok())
        .unwrap_or_else(|| words_alone("[masked: the result could not be written over]"))
}

/// `words` as a result.
fn words_alone(words: &str) -> Box<RawValue> {
    serde_json::value::to_raw_value(words)
        .unwrap_or_else(|error| unreachable!("words are JSON: {error}"))
}

/// What `finder` finds in the text that `subject` carries. It takes some milliseconds for each 100 KB, so it is
/// asked before the list is, and on no thread that another session waits for.
pub fn seen(subject: &Subject, finder: &dyn Finder) -> Seen {
    Seen {
        of: Some(OfText::of(subject)),
        ..searched(subject, finder)
    }
}

fn searched(subject: &Subject, finder: &dyn Finder) -> Seen {
    match subject {
        Subject::Prompt { text, .. } => within(text, finder, SEARCHED_MOST, LAYERS_MOST),
        Subject::ToolCall { input, .. } | Subject::Spawn { input, .. } => {
            let text = input.get();
            of(text, finder, SEARCHED_MOST, LAYERS_MOST, |rewritten| {
                in_members(input, rewritten.places(), finder)
            })
        }
        Subject::ToolResult { output, .. } => of_a_result(output, finder),
        Subject::Lifecycle => Seen::clean(),
    }
}

/// What `finder` finds in `text`, however long that takes, with the line and the character at which each secret
/// begins.
pub fn seen_in(text: &str, finder: &dyn Finder) -> Seen {
    within(text, finder, usize::MAX, usize::MAX)
}

fn within(text: &str, finder: &dyn Finder, bytes: usize, layers: usize) -> Seen {
    of(text, finder, bytes, layers, |rewritten| {
        at_places(text, rewritten.places(), finder)
    })
}

/// What is found in `text`, of which `stands` says where.
fn of(
    text: &str,
    finder: &dyn Finder,
    bytes: usize,
    layers: usize,
    stands: impl FnOnce(&Rewritten) -> String,
) -> Seen {
    if text.len() > bytes {
        return Seen {
            unsearched: Some(Unsearched::Long),
            ..Seen::clean()
        };
    }
    match mask_in(text.as_bytes(), finder, layers) {
        Masked::Clean => Seen::clean(),
        Masked::Held(held) => Seen {
            unsearched: Some(held.why().into()),
            secrets: held.found().to_vec(),
            stands: names(held.found(), finder),
            ..Seen::clean()
        },
        Masked::Rewritten(rewritten) => Seen {
            stands: stands(&rewritten),
            secrets: each_once(rewritten.places().iter().flat_map(|place| &place.secrets)),
            ..Seen::clean()
        },
    }
}

/// What is found in the result of a tool, and the result that goes on. A string of it that is not searched to
/// its end gives way to words by itself, the longest first, and the rest stays: a harness drops a result that has
/// not the shape of the tool's own, and gives the one that came on. Why the first of them was not is told of all.
fn of_a_result(output: &RawValue, finder: &dyn Finder) -> Seen {
    let within = Within {
        bytes: SEARCHED_MOST,
        layers: LAYERS_MOST,
    };
    let Some(input) = input_within(output.get().as_bytes(), finder, within) else {
        return Seen::clean();
    };
    // A harness gives the result that came where the one in its place has other names.
    if !input.names_stand() {
        let words = format!("[withheld: it {}]", Unsearched::Long.words());
        let (text, unsaid) = short(unread(output.get().as_bytes(), &words));
        let mut secrets = input.found().to_vec();
        // A name that stays there can be a value.
        let masked = match mask_in(&text, finder, LAYERS_MOST) {
            Masked::Rewritten(rewritten) => {
                secrets.extend(
                    rewritten
                        .places()
                        .iter()
                        .flat_map(|place| place.secrets.clone()),
                );
                as_json(rewritten.into_text())
            }
            Masked::Clean => as_json(text),
            Masked::Held(held) => {
                secrets.extend(held.found().iter().cloned());
                words_alone(&words)
            }
        };
        let secrets = each_once(secrets.iter());
        return Seen {
            unsearched: Some(input.unread().map_or(Unsearched::Long, Unsearched::from)),
            stands: names(&secrets, finder),
            secrets,
            masked: Some(masked),
            unsaid,
            ..Seen::clean()
        };
    }
    let secrets = input.found().to_vec();
    // Where one string has too many layers beside the others, the text was not searched across two of them.
    let across = (!input.searched()).then_some(Why::Layers);
    let unsearched = input.unread().or(across).map(Unsearched::from);
    let (text, unsaid) = short(input.into_text());
    Seen {
        of: None,
        unsearched,
        stands: names(&secrets, finder),
        secrets,
        masked: Some(as_json(text)),
        unsaid,
    }
}

/// Each of `secrets` once.
fn each_once<'s>(secrets: impl Iterator<Item = &'s SecretRef>) -> Vec<SecretRef> {
    let mut each: Vec<SecretRef> = Vec::new();
    for secret in secrets {
        if !each.contains(secret) {
            each.push(secret.clone());
        }
    }
    each
}

/// The words for secrets: each by its handle or by what it looks like, or none of the two where the name
/// itself would hold a value.
pub fn names(secrets: &[SecretRef], finder: &dyn Finder) -> String {
    let named = secrets.iter().map(|secret| {
        let words = match secret {
            SecretRef::Handle { handle } => format!("the value of `{}`", handle.as_str()),
            SecretRef::Pattern { pattern, .. } => format!("what looks like `{}`", pattern.as_str()),
        };
        if is_clean(&words, finder) {
            words
        } else {
            "a secret".to_owned()
        }
    });
    let mut each: Vec<String> = Vec::new();
    for words in named {
        if !each.contains(&words) {
            each.push(words);
        }
    }
    each.join(" and ")
}

fn is_clean(text: &str, finder: &dyn Finder) -> bool {
    matches!(mask(text.as_bytes(), finder), Masked::Clean)
}

/// The secrets at `places` of `text`, each with the line and the character at which it begins. One that begins in
/// the line in which the one before it ends has no character, since the two would say how long that one is, and
/// no line either where that one has several.
fn at_places(text: &str, places: &[Place], finder: &dyn Finder) -> String {
    let mut before = (0, 0);
    let mut said: Vec<String> = Vec::new();
    for place in places.iter().take(NAMED) {
        let (line, sign) = position(text, place.was.start);
        let names = names(&place.secrets, finder);
        let (began, ended) = before;
        said.push(if line != ended {
            format!("{names} in line {line} from character {sign} on")
        } else if began == ended {
            format!("{names} further on in line {line}")
        } else {
            format!("{names} further on")
        });
        before = (line, position(text, place.was.end).0);
    }
    if places.len() > NAMED {
        said.push(format!("more in {} other places", places.len() - NAMED));
    }
    said.join(", ")
}

/// The line of the byte `at` of `text`, and its character in the line, each from 1.
fn position(text: &str, at: usize) -> (usize, usize) {
    let before = text.get(..at).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    let begins = before.rfind('\n').map_or(0, |end| end + 1);
    (line, before[begins..].chars().count() + 1)
}

/// The secrets at `places` of the input of a call, and the members of it in which they stand, by their names. A
/// name is not said where it holds a value itself, or a sign that a terminal would act on, and there are
/// [`NAMED`] at the most.
fn in_members(input: &RawValue, places: &[Place], finder: &dyn Finder) -> String {
    let text = input.get();
    let members: BTreeMap<String, &RawValue> = serde_json::from_str(text).unwrap_or_default();
    let holds_one = |value: &RawValue| {
        // The value is a part of the text of the input.
        let start = value.get().as_ptr().addr() - text.as_ptr().addr();
        let after = places.partition_point(|place| place.was.end <= start);
        (places.get(after)).is_some_and(|place| place.was.start < start + value.get().len())
    };
    let is_said = |name: &str| {
        name.len() <= NAME_MOST
            && !name.contains(|sign: char| sign == '`' || sign.is_control())
            && is_clean(name, finder)
    };
    let members: Vec<String> = members
        .into_iter()
        .filter(|(name, value)| holds_one(value) && is_said(name))
        .map(|(name, _)| name)
        .take(NAMED)
        .collect();
    let secrets = each_once(places.iter().flat_map(|place| &place.secrets));
    let names = names(&secrets, finder);
    if members.is_empty() {
        names
    } else {
        format!("{names}, in `{}`", members.join("`, `"))
    }
}
