//! The yes of the person to a text that `sanitizer.toml` allows, without which no door of Hive lets it by, and to a file
//! of a project that it allows, without which no session reads it (`docs/concepts/sanitizer.md`, the rules).
//!
//! `hive sanitize --allow` asks the person before it writes an entry. But the file lies where every program of the
//! person can write, a session among them, and an entry that a session wrote reads like one of the command. So the
//! daemon asks once more, in the inbox, where no rule answers and a session is refused as far as Hive can tell whose
//! the answer is. Until the yes the text is held like any other, and an entry that nobody asked for changes nothing.
//!
//! - **A yes belongs to one entry as it reads**: to its pattern, its print, its time and its note, and that to a file to
//!   its path, its project, its time and its note ([`Entry`], [`seed`]). An entry of which one of them changed is another
//!   one, and waits for a yes of its own. Where it stands in the file is not part of it.
//! - **The person knows the entry by its code** ([`Code`]). `hive sanitize --allow` says the code once, at the terminal,
//!   and the question opens with it. An entry that something else wrote has another code. It is a sign for the person
//!   and no wall: a program that runs as the person can read the key, and can write on their terminal too.
//! - **A yes is one to the words of the question** ([`Asking::says`]). A yes to other words, as another version of Hive
//!   asks, is none to the entry. So the entry is asked about again, by the next one of its items ([`Yes::items`]).
//! - **The log holds the yes**, as the event `secret.allowed`, or `secret.file_allowed` for a file, with an id that is made
//!   of the entry ([`Yes::now`]). So the daemon knows after a restart what the person said, and no file beside the entry
//!   says that it holds.
//! - **A yes is held against the words that the person read, and not against the id alone** ([`To`]). The item that asked
//!   has them. So a yes of the log opens nothing until its item is found and asked in the words of the entry. Where another
//!   version of Hive asked in other words, the person is asked once more, and is told that it is the same entry
//!   ([`Asking::is_known`]).
//! - **A yes ends with its entry.** Once the file reads and has the entry no more, the yes is spent, and the event
//!   `secret.allowance_ended` says so. So is a yes that was given before the entry came into the file. Where the same
//!   entry comes back, the person is asked anew: the ids are then made of the entry and of the event that ended the yes
//!   before ([`Yes::now`]). An end counts by its id, also where this build cannot read the rest of it ([`Spent`]).
//! - **A no stands**, in whichever words it was asked. The items have ids that are made of the entry as well, so each
//!   version of Hive finds the no. Who wants the text allowed after all takes the entry out and allows the text with the
//!   command again, which writes another time.

use std::collections::BTreeSet;

use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::decider::Decider;
use hive_core::event::secret;
use hive_core::event::{
    Data, Event, EventError, EventFields, EventId, Kind as _, KindName, ReadEvent, Source,
};
use hive_core::id::{NodeId, RANDOM_BYTES, is_hidden};
use hive_core::needs::NeedsYouId;
use hive_core::time::Timestamp;
use hive_registry::kinds::sanitizer::{AllowedFile, AllowedText, FILE, SanitizerDefinition};
use hive_rules::sanitizer::denied::AllowedPath;
use sha2::{Digest as _, Sha256};

use super::allowed::{AllowKey, Code};

/// The two answers of the item and what follows each. The first is the yes.
pub const OPTIONS: [(&str, &str); 2] = [
    (
        "I allowed it",
        "The text passes at every door of Hive from now on, in each project, as long as its entry stands in the file.",
    ),
    (
        "It was not me",
        "The text is held as before. Take its entry out of the file, and look at who can have written it.",
    ),
];

/// The same of the item about a file.
pub const OF_A_FILE: [(&str, &str); 2] = [
    (
        "I allowed it",
        "The sessions of this project read this one file from now on, by its whole path alone, as long as its entry stands in `sanitizer.toml`.",
    ),
    (
        "It was not me",
        "The file is refused as before. Take its entry out of `sanitizer.toml`, and look at who can have written it.",
    ),
];

/// The place of the yes in [`OPTIONS`] and in [`OF_A_FILE`].
pub const YES: u32 = 0;

/// Whether the answer `choice` that `by` gave to such an item is the yes of a person.
pub fn is_yes(by: &Decider, choice: Option<u32>) -> bool {
    !by.is_rule() && choice == Some(YES)
}

/// An entry of `sanitizer.toml` to which the person says yes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Entry {
    /// A text that is no secret.
    Text(AllowedText),
    /// A file that the sessions of one project may read.
    File(AllowedFile),
}

impl From<AllowedText> for Entry {
    fn from(entry: AllowedText) -> Self {
        Self::Text(entry)
    }
}

impl From<&AllowedText> for Entry {
    fn from(entry: &AllowedText) -> Self {
        Self::Text(entry.clone())
    }
}

impl From<AllowedFile> for Entry {
    fn from(entry: AllowedFile) -> Self {
        Self::File(entry)
    }
}

impl From<&AllowedFile> for Entry {
    fn from(entry: &AllowedFile) -> Self {
        Self::File(entry.clone())
    }
}

impl From<&Entry> for Entry {
    fn from(entry: &Entry) -> Self {
        entry.clone()
    }
}

impl Entry {
    /// Each entry of the file `adds`, the texts first.
    pub fn all(adds: &SanitizerDefinition) -> impl Iterator<Item = Self> {
        let texts = adds.allowed.iter().cloned().map(Self::Text);
        texts.chain(adds.files.iter().cloned().map(Self::File))
    }

    /// When the person allowed it, as it says.
    pub fn at(&self) -> Timestamp {
        match self {
            Self::Text(entry) => entry.at,
            Self::File(entry) => entry.at,
        }
    }

    /// Its line in the file.
    pub fn line(&self) -> u32 {
        match self {
            Self::Text(entry) => entry.line,
            Self::File(entry) => entry.line,
        }
    }

    /// Whether it allows a file.
    pub fn is_of_a_file(&self) -> bool {
        matches!(self, Self::File(_))
    }

    /// All that it says, of which its ids and its code are made.
    pub(super) fn parts(&self) -> [String; 4] {
        let (what, whose, note) = match self {
            Self::Text(one) => (one.pattern.to_string(), one.print.to_string(), &one.note),
            Self::File(one) => (
                one.path.as_str().to_owned(),
                one.project.to_string(),
                &one.note,
            ),
        };
        [what, whose, self.at().to_string(), note.clone()]
    }
}

/// An entry that waits for the yes of the person, and what they are asked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Asking {
    /// The entry.
    pub entry: Entry,
    /// The yes that it needs now.
    pub yes: Yes,
    /// The item that asks for that yes ([`Asking::found`]).
    pub item: NeedsYouId,
    /// Its code.
    pub code: Code,
    /// Whether the person said yes to it before, and it left the file since.
    pub is_back: bool,
    /// Whether the person said yes to it before, by an item that asked about it in other words ([`Self::opens`]). Whoever
    /// asks finds it out, and the question says it.
    pub is_known: bool,
}

/// What an item says of the entry that it is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Says {
    /// The yes of the person.
    Yes,
    /// Another answer than the yes of a person. It stands, whichever words the item asked.
    No,
    /// It asked in the words of the entry and has no answer.
    Waits,
    /// Nothing, since it asked in other words. A yes to those is none to the entry.
    OtherWords,
}

/// What the items of an entry say together.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Found<T> {
    /// The person said yes, by this item.
    Yes(T),
    /// They were asked, and did not say yes.
    NoYes,
    /// Nobody asked them yet in the words of the entry, and nobody has a no of them.
    Nothing,
}

impl Asking {
    /// What is asked about `entry` by the key of the home, where the yeses of `spent` hold no more.
    pub fn of(entry: impl Into<Entry>, key: &AllowKey, spent: &Spent) -> Self {
        let entry = entry.into();
        let yes = Yes::now(&entry, spent);
        Self {
            yes,
            item: yes.item(),
            code: key.code(&entry),
            is_back: yes != Yes::now(&entry, &Spent::default()),
            is_known: false,
            entry,
        }
    }

    /// The yes that it asks for, with all of the entry.
    pub fn to(&self) -> To {
        To::of(self.yes, &self.entry)
    }

    /// Whether `question` opens like the question about this entry, with its code. So another version of Hive asked about
    /// the same entry by it, whatever its other words are.
    pub fn opens(&self, question: &[u8]) -> bool {
        question.starts_with(self.opening().as_bytes())
    }

    /// How its question opens.
    fn opening(&self) -> String {
        match self.entry {
            Entry::Text(_) => opening(self.code),
            Entry::File(_) => opening_of_a_file(self.code),
        }
    }

    /// Whether `asked` refers to its question. Whether the person said yes to it before may be told in it or not, as
    /// whoever asked knew it.
    fn asks_by(&self, asked: &BodyRef) -> bool {
        [false, true].into_iter().any(|is_known| {
            let one = Self {
                is_known,
                ..self.clone()
            };
            is_of(asked, &question(&one))
        })
    }

    /// The line of the file at which its entry stands now.
    pub fn line(&self) -> u32 {
        self.entry.line()
    }

    /// The parts of its question that whoever wrote the entry wrote. The rest are words of Hive.
    pub fn from_the_file(&self) -> Vec<&str> {
        match &self.entry {
            Entry::Text(entry) => vec![&entry.note, entry.pattern.as_str()],
            Entry::File(entry) => vec![&entry.note, entry.path.as_str()],
        }
    }

    /// Its answers and what follows each, the yes in the place [`YES`].
    pub fn options(&self) -> [(&'static str, &'static str); 2] {
        match self.entry {
            Entry::Text(_) => OPTIONS,
            Entry::File(_) => OF_A_FILE,
        }
    }

    /// The event that records the yes that the person `by` gave to it at `at` on `node`.
    ///
    /// # Errors
    ///
    /// Where nobody of that kind can say yes.
    pub fn given(&self, by: (Actor, Timestamp), node: NodeId) -> Result<Event, EventError> {
        match &self.entry {
            Entry::Text(entry) => given((entry, self.yes), by, node),
            Entry::File(entry) => {
                let data = Data::SecretFileAllowed(secret::FileAllowed {
                    project: entry.project,
                    answered: self.item,
                });
                recorded(self.yes, data, by, node)
            }
        }
    }

    /// What one of its items says that asked `asked` and has the answer `answer`: who gave it, and which option.
    pub fn says(&self, asked: &BodyRef, answer: Option<(&Decider, Option<u32>)>) -> Says {
        let is_yes = answer.is_some_and(|(by, choice)| is_yes(by, choice));
        if answer.is_some() && !is_yes {
            return Says::No;
        }
        match (self.asks_by(asked), is_yes) {
            (false, _) => Says::OtherWords,
            (true, true) => Says::Yes,
            (true, false) => Says::Waits,
        }
    }

    /// Goes through its items ([`Yes::items`]) and says what they say together, where `read` gives what one of them says
    /// with what is to be known of it, or `None` where there is no such item. The item of this is then the one with the
    /// yes, or the one that is to ask.
    ///
    /// # Errors
    ///
    /// Where `read` cannot say it.
    pub fn found<T, E>(
        &mut self,
        mut read: impl FnMut(&Self, NeedsYouId) -> Result<Option<(Says, T)>, E>,
    ) -> Result<Found<T>, E> {
        let mut found = Found::Nothing;
        for item in self.yes.items() {
            let Some((says, of)) = read(self, item)? else {
                if matches!(found, Found::Nothing) {
                    self.item = item;
                }
                break;
            };
            match says {
                Says::No => return Ok(Found::NoYes),
                Says::Yes => {
                    self.item = item;
                    found = Found::Yes(of);
                }
                Says::Waits => found = Found::NoYes,
                Says::OtherWords => {}
            }
        }
        Ok(found)
    }
}

/// Whether `body` is the reference of `words`: a store refers to a body by its SHA-256
/// (`hive_store::contract::Blobs`), so the words are compared and not read.
fn is_of(body: &BodyRef, words: &str) -> bool {
    let mut of = String::from("sha256:");
    for byte in Sha256::digest(words) {
        of.push_str(&format!("{byte:02x}"));
    }
    body.as_str() == of
}

/// The yes to one entry, by the id of the event that records it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Yes(pub EventId);

impl Yes {
    /// The yes that `entry` needs now, whether the person gave it or not, where those of `spent` hold no more: the first
    /// one to it, or the one after the last of them.
    pub fn now(entry: impl Into<Entry>, spent: &Spent) -> Self {
        let entry = entry.into();
        let mut yes = Self::after(&entry, None);
        while spent.has(yes) {
            yes = Self::after(&entry, Some(yes.end()));
        }
        yes
    }

    /// The yes to `entry` after the event `end`, which ended the one before, or the first one.
    fn after(entry: &Entry, end: Option<EventId>) -> Self {
        let end = end.map(|end| end.to_string()).unwrap_or_default();
        Self(EventId::new(entry.at(), first_of(hash_of(entry, &end))))
    }

    /// The event that says that this yes is spent.
    pub fn end(self) -> EventId {
        EventId::new(self.at(), seed(&["end", &self.0.to_string()]))
    }

    /// The item that asks for this yes, the first of [`Self::items`].
    pub fn item(self) -> NeedsYouId {
        self.item_of(0)
    }

    /// The items that ask for this yes, without end: the first one, and behind each the one that asks where those before
    /// it asked in other words. Their ids say nothing of the words, so each version of Hive finds all of them.
    pub fn items(self) -> impl Iterator<Item = NeedsYouId> {
        (0..).map(move |nth| self.item_of(nth))
    }

    fn item_of(self, nth: u32) -> NeedsYouId {
        let parts = ["item", &self.0.to_string(), &nth.to_string()];
        NeedsYouId::new(self.at(), seed(&parts))
    }

    /// The time of the entry, which its ids bear.
    fn at(self) -> Timestamp {
        self.0.made_at().unwrap_or(Timestamp::MIN)
    }
}

/// A yes with all of the entry to which it is one. An id has room for a part of it alone, so what holds is held against this.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct To {
    /// The yes.
    pub yes: Yes,
    /// The hash of all that the entry says.
    entry: [u8; 32],
}

impl To {
    /// The yes that `entry` needs now, as [`Yes::now`] gives it.
    pub fn now(entry: &Entry, spent: &Spent) -> Self {
        Self::of(Yes::now(entry, spent), entry)
    }

    fn of(yes: Yes, entry: &Entry) -> Self {
        let entry = hash_of(entry, "");
        Self { yes, entry }
    }
}

/// The hash of all that `entry` says and of `end`, the id of the event that ended the yes before, or no text.
fn hash_of(entry: &Entry, end: &str) -> [u8; 32] {
    let to = if entry.is_of_a_file() {
        "yes to a file"
    } else {
        "yes"
    };
    let [what, whose, at, note] = entry.parts();
    hash(&[to, &what, &whose, &at, &note, end])
}

/// The bytes of the id of the event that says that a yes is spent ([`Yes::end`]).
pub type End = [u8; 16];

/// The yeses that hold no more, each by the id of the event that says so.
///
/// That id is made of the yes alone, so an end counts that this build cannot read in full, as one of a later version.
/// To pass over it would let a text by, or a file, that nobody allows any more.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Spent(BTreeSet<End>);

impl Spent {
    /// Whether `yes` is among them.
    pub fn has(&self, yes: Yes) -> bool {
        self.0.contains(yes.end().as_bytes())
    }

    /// From now on `yes` is.
    pub fn takes(&mut self, yes: Yes) {
        self.0.insert(*yes.end().as_bytes());
    }
}

impl Extend<End> for Spent {
    fn extend<I: IntoIterator<Item = End>>(&mut self, ends: I) {
        self.0.extend(ends);
    }
}

impl FromIterator<End> for Spent {
    fn from_iter<I: IntoIterator<Item = End>>(ends: I) -> Self {
        Self(ends.into_iter().collect())
    }
}

/// The end of a yes that `event` says, whether this build can read all of it or not.
pub fn end_of(event: &ReadEvent) -> Option<End> {
    match event {
        ReadEvent::Read(event) => match &event.data {
            Data::SecretAllowanceEnded(ended) => Some(*Yes(ended.allowed).end().as_bytes()),
            _ => None,
        },
        ReadEvent::Unread(unread) => is_an_end(unread.kind()).then(|| *unread.id().as_bytes()),
    }
}

/// Whether an event of the kind `kind` says that a yes is spent. Whoever follows the log asks it of one that comes again
/// too, which can be of any kind.
pub fn is_an_end(kind: Option<&KindName>) -> bool {
    kind.is_some_and(|kind| kind.as_str() == secret::AllowanceEnded::NAME)
}

/// What an id is made of: each of `parts`, with its length before it. The first names the use.
fn seed(parts: &[&str]) -> [u8; RANDOM_BYTES] {
    first_of(hash(parts))
}

/// The hash of `parts`, each with its length before it.
fn hash(parts: &[&str]) -> [u8; 32] {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update(part.len().to_be_bytes());
        hash.update(part);
    }
    hash.finalize().into()
}

/// The first bytes of `hash`, as many as an id has room for.
fn first_of(hash: [u8; 32]) -> [u8; RANDOM_BYTES] {
    let mut seed = [0; RANDOM_BYTES];
    for (byte, of) in seed.iter_mut().zip(hash) {
        *byte = of;
    }
    seed
}

/// What the question says where the person said yes before, and that yes was one to other words.
const KNOWN: &str = " You said yes to this same entry before. Another version of Hive asked you then, in other words, so \
                     this one asks once more.";

/// How the question about the entry of `code` opens, which no other question does.
pub fn opening(code: Code) -> String {
    format!("Did you allow a text with the code {code}?")
}

/// The same for the entry of a file.
pub fn opening_of_a_file(code: Code) -> String {
    format!("Did you allow a file with the code {code}?")
}

/// The question about the entry of `asking`. It says all that is known of the text, which nobody can read out of
/// the file. The line of the entry is not in it, since it moves with the others: the log of the daemon and the doctor name
/// it.
///
/// The note stands last and as one JSON text ([`quoted`]): whoever wrote the entry wrote the note, and nothing in it is
/// to read like words of Hive.
pub fn question(asking: &Asking) -> String {
    let entry = match &asking.entry {
        Entry::Text(entry) => entry,
        Entry::File(entry) => return question_of_a_file(asking, entry),
    };
    let back = if asking.is_back {
        " You allowed it before, and the entry left the file since and came back."
    } else {
        ""
    };
    let known = if asking.is_known { KNOWN } else { "" };
    format!(
        "{}{back}{known} `hive sanitize --allow` showed you the code when you allowed it: compare all sixteen signs. Say no \
         where it showed another one, or where you allowed nothing. The pattern `{}` takes the text for a secret, and \
         `{FILE}` in the home of Hive has an entry for it, of {}. Until you say yes, Hive holds the text like any other \
         secret. A session can write such an entry too, with any note. This one has the note {}",
        asking.opening(),
        entry.pattern.as_str(),
        entry.at,
        quoted(entry.note.trim()),
    )
}

/// The question about the entry `entry` of a file, that of `asking`. It names the whole path, in which nothing stands for
/// another file ([`AllowedPath`]), and the project by its id. A name can go to another project, and is no part of the entry,
/// to whose words the yes is held.
fn question_of_a_file(asking: &Asking, entry: &AllowedFile) -> String {
    let back = if asking.is_back {
        " You allowed it before, and the entry left `sanitizer.toml` since and came back."
    } else {
        ""
    };
    let known = if asking.is_known { KNOWN } else { "" };
    format!(
        "{}{back}{known} `hive sanitize --allow-file` showed you the code when you allowed it: compare all sixteen signs. Say \
         no where it showed another one, or where you allowed nothing. It is {}. The rule `{}` keeps it from every \
         session, and `{FILE}` in the home of Hive has an entry for it, of {}. With your yes the sessions of the \
         project {} that were started in the checkout of the file read it, for as long as the entry stands in \
         `{FILE}`, whatever the file holds by then, and Hive masks only what it knows for a secret. Until you say yes, Hive \
         refuses it like any other file with secrets. A session can write such an entry too, with any note. This one \
         has the note {}",
        asking.opening(),
        named(&entry.path),
        entry.path.rule(),
        entry.at,
        entry.project,
        quoted(entry.note.trim()),
    )
}

/// `path` as the person reads it, whole. Letters of two scripts can look the same, so each beyond those of ASCII is named
/// behind it, by its number in Unicode. A long path is broken at a blank or within a name, so its blanks are counted.
pub fn named(path: &AllowedPath) -> String {
    /// The most letters that are named.
    const NAMED: usize = 16;
    let path = path.as_str();
    let blanks = path.matches(' ').count();
    let blanks = match blanks {
        0 => None,
        1 => Some("one blank".to_owned()),
        _ => Some(format!("{blanks} blanks")),
    };
    let others: BTreeSet<char> = path.chars().filter(|sign| !sign.is_ascii()).collect();
    let numbers = others.iter().take(NAMED);
    let numbers: Vec<String> = numbers
        .map(|sign| format!("U+{:04X}", u32::from(*sign)))
        .collect();
    let more = if others.len() > NAMED {
        " and others"
    } else {
        ""
    };
    let others = (!others.is_empty())
        .then(|| format!("letters beyond a to z, {}{more}", numbers.join(", ")));
    let holds: Vec<String> = blanks.into_iter().chain(others).collect();
    if holds.is_empty() {
        return format!("the file `{path}`");
    }
    format!(
        "the file `{path}`, whose path holds {}",
        holds.join(" and ")
    )
}

/// `note` as one JSON text, with each sign escaped that no screen shows or that moves the text around it, as a mark of
/// direction, a joiner or a separator of lines.
fn quoted(note: &str) -> String {
    let mut quoted = String::with_capacity(note.len() + 2);
    for sign in serde_json::Value::from(note).to_string().chars() {
        if is_hidden(sign) {
            for unit in sign.encode_utf16(&mut [0; 2]) {
                quoted.push_str(&format!("\\u{unit:04x}"));
            }
        } else {
            quoted.push(sign);
        }
    }
    quoted
}

/// The event that says that `yes` is spent, since the file had its entry no more at `at` on `node`.
pub fn ended(yes: Yes, at: Timestamp, node: NodeId) -> Result<Event, EventError> {
    Event::new(EventFields {
        id: yes.end(),
        at,
        node,
        source: Source::Hive,
        run: None,
        agent: None,
        session: None,
        turn: None,
        actor: None,
        data: Data::SecretAllowanceEnded(secret::AllowanceEnded { allowed: yes.0 }),
    })
}

/// The event that records `yes`, which the person `by` gave to `entry` at `at` on `node`.
pub fn given(
    (entry, yes): (&AllowedText, Yes),
    by: (Actor, Timestamp),
    node: NodeId,
) -> Result<Event, EventError> {
    let data = Data::SecretAllowed(secret::Allowed {
        pattern: entry.pattern.clone(),
        project: None,
        within: None,
    });
    recorded(yes, data, by, node)
}

/// The event that records `yes` as `data`, which the person `by` gave at `at` on `node`.
fn recorded(
    yes: Yes,
    data: Data,
    (by, at): (Actor, Timestamp),
    node: NodeId,
) -> Result<Event, EventError> {
    Event::new(EventFields {
        id: yes.0,
        at,
        node,
        source: Source::Hive,
        run: None,
        agent: None,
        session: None,
        turn: None,
        actor: Some(by),
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sanitizer::allowed::AllowKey;

    fn entry(note: &str) -> AllowedText {
        AllowedText {
            pattern: "shop".parse().expect("a name"),
            print: "0".repeat(64).parse().expect("a print"),
            at: Timestamp::MIN,
            note: note.to_owned(),
            line: 5,
        }
    }

    /// What is asked about `entry` for the first time, with the code by `key`.
    fn asking(entry: &AllowedText, key: &AllowKey) -> Asking {
        Asking {
            entry: entry.into(),
            is_back: false,
            ..Asking::of(entry.clone(), key, &Spent::default())
        }
    }

    /// The reference by which a store has `words`.
    fn body(words: &str) -> BodyRef {
        let digest: String = Sha256::digest(words)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        BodyRef::try_from(format!("sha256:{digest}")).expect("a reference")
    }

    /// The code of an entry is 80 bits of the key and of all of the entry. It is written out here, since the person has
    /// it on a screen while another version of Hive asks, and since a shorter one would read alike.
    #[test]
    fn the_code_of_an_entry_is_the_same_in_each_version() {
        let code = AllowKey::new([7; 32]).code(entry("a test"));
        assert_eq!(code.to_string(), "S9RF-W4R2-TEF6-SNRQ");
    }

    /// The question about an entry that came back says so, and the first one does not.
    #[test]
    fn a_question_says_that_its_entry_is_back() {
        let (key, one) = (AllowKey::new([7; 32]), entry("a test"));
        let spent = Spent::from_iter([*Yes::now(&one, &Spent::default()).end().as_bytes()]);
        let words = "You allowed it before, and the entry left the file since and came back.";
        for (spent, is_back) in [(Spent::default(), false), (spent, true)] {
            let asked = question(&Asking::of(one.clone(), &key, &spent));
            assert_eq!(asked.contains(words), is_back, "{asked}");
            assert!(asked.contains("compare all sixteen signs"), "{asked}");
        }
    }

    /// The question tells whoever said yes before to other words that it is the same entry, right behind the code. An item
    /// with or without that sentence asked in the words of the entry. What opens with the code of another entry, or has the
    /// code elsewhere, was not asked about this one.
    #[test]
    fn a_question_says_that_the_person_said_yes_to_other_words() {
        let key = AllowKey::new([7; 32]);
        let one = asking(&entry("a test"), &key);
        let known = Asking {
            is_known: true,
            ..one.clone()
        };
        let (first, again) = (question(&one), question(&known));
        let opens = opening(one.code);
        assert!(!first.contains(KNOWN));
        assert_eq!(again, first.replacen(&opens, &format!("{opens}{KNOWN}"), 1));
        for asked in [&first, &again] {
            assert_eq!(one.says(&body(asked), None), Says::Waits);
            assert_eq!(known.says(&body(asked), None), Says::Waits);
        }
        assert!(one.opens(first.as_bytes()));
        assert!(one.opens(format!("{opens} Other words.").as_bytes()));
        let other = asking(&entry("a tests"), &key);
        assert!(!one.opens(question(&other).as_bytes()));
        assert!(!one.opens(format!("Look: {opens}").as_bytes()));
    }

    /// The yes that an entry needs is held against all that the entry says, beside its id. Where the entry stands in the file
    /// is no part of it.
    #[test]
    fn a_yes_is_held_against_the_whole_entry() {
        let (one, other) = (Entry::from(entry("a test")), Entry::from(entry("a tests")));
        let none = Spent::default();
        let to = To::now(&one, &none);
        assert_eq!(to.yes, Yes::now(&one, &none));
        assert_ne!(To::of(to.yes, &other), to, "the id is the same");
        let mut moved = entry("a test");
        moved.line = 9;
        assert_eq!(To::now(&moved.into(), &none), to);
        // The entry is the same after a yes was spent, and the yes is another.
        let spent = Spent::from_iter([*to.yes.end().as_bytes()]);
        let next = To::now(&one, &spent);
        assert!(next.yes != to.yes && next.entry == to.entry);
    }

    /// A yes counts where the item asked in the words of the entry. A no stands, in whichever words it was asked, and what
    /// was asked in other words and has no answer, or a yes, says nothing.
    #[test]
    fn an_item_says_yes_in_the_words_of_its_entry_alone() {
        let key = AllowKey::new([7; 32]);
        let one = asking(&entry("a test"), &key);
        let (own, other) = (body(&question(&one)), body("Did you allow it?"));
        let person = hive_core::id::PersonId::new(Timestamp::MIN, [8; RANDOM_BYTES]);
        let person = Decider::Person { person };
        let rule = Decider::Rule {
            rule: "takes-all".parse().expect("a name"),
            project: None,
        };
        for (answer, in_own, in_other) in [
            (None, Says::Waits, Says::OtherWords),
            (Some((&person, Some(YES))), Says::Yes, Says::OtherWords),
            (Some((&person, Some(1))), Says::No, Says::No),
            (Some((&person, None)), Says::No, Says::No),
            (Some((&rule, Some(YES))), Says::No, Says::No),
        ] {
            assert_eq!(one.says(&own, answer), in_own, "{answer:?}");
            assert_eq!(one.says(&other, answer), in_other, "{answer:?}");
        }
    }

    /// The items of an entry are read one behind the other. A no of any of them stands, so no version of Hive that puts the
    /// question in other words loses it. Without one a yes counts, and else the first item that is not there is to ask.
    #[test]
    fn the_items_of_an_entry_speak_together() {
        use Says::{No, OtherWords, Waits, Yes as Given};
        let one = asking(&entry("a test"), &AllowKey::new([7; 32]));
        let items: Vec<NeedsYouId> = one.yes.items().take(4).collect();
        assert_eq!(one.item, items[0]);
        let ids: BTreeSet<String> = items.iter().map(ToString::to_string).collect();
        assert_eq!(ids.len(), 4);
        for (says, found, item) in [
            (&[][..], Found::Nothing, 0),
            (&[Waits], Found::NoYes, 0),
            (&[No], Found::NoYes, 0),
            (&[Given], Found::Yes(0), 0),
            (&[OtherWords], Found::Nothing, 1),
            (&[OtherWords, OtherWords], Found::Nothing, 2),
            (&[OtherWords, Waits], Found::NoYes, 0),
            (&[OtherWords, Given], Found::Yes(1), 1),
            (&[OtherWords, No], Found::NoYes, 0),
            (&[OtherWords, No, OtherWords], Found::NoYes, 0),
            (&[Waits, No], Found::NoYes, 0),
        ] {
            let mut one = one.clone();
            let read = one.found(|_, item| {
                let nth = items.iter().position(|one| *one == item).expect("an item");
                Ok::<_, ()>(says.get(nth).map(|says| (*says, nth)))
            });
            assert_eq!(read, Ok(found), "{says:?}");
            assert_eq!(one.item, items[item], "{says:?}");
        }
        assert_eq!(
            one.clone().found(|_, _| Err::<Option<(Says, ())>, _>(3)),
            Err(3)
        );
    }

    /// The question opens with the code of its entry, and an entry of which one part differs has another code, so its
    /// question never opens like this one. Where the entry stands in the file is no part of it.
    #[test]
    fn a_question_opens_with_the_code_of_its_entry_alone() {
        let key = AllowKey::new([7; 32]);
        let one = entry("a test");
        let opens = opening(key.code(&one));
        assert!(question(&asking(&one, &key)).starts_with(&opens));
        let code = key.code(&one).to_string();
        let groups: Vec<&str> = code.split('-').collect();
        assert!(
            groups.len() == 4 && groups.iter().all(|group| group.len() == 4),
            "{code}"
        );
        let mut others = vec![one.clone(); 4];
        others[0].pattern = "shops".parse().expect("a name");
        others[1].print = "1".repeat(64).parse().expect("a print");
        others[2].at = Timestamp::MAX;
        others[3].note = "a tests".to_owned();
        for other in &others {
            assert_ne!(key.code(other), key.code(&one), "{other:?}");
            assert!(
                !question(&asking(other, &key)).starts_with(&opens),
                "{other:?}"
            );
        }
        assert_ne!(AllowKey::new([8; 32]).code(&one), key.code(&one));
        let moved = AllowedText {
            line: 9,
            ..one.clone()
        };
        assert_eq!(key.code(&moved), key.code(&one));
    }

    /// A yes that is spent gives way to another one, which is asked for by another item, however often. The yes to one
    /// entry is never that to another, and what was spent of one changes nothing for the other.
    #[test]
    fn an_entry_needs_another_yes_after_each_that_was_spent() {
        let (one, other) = (entry("a test"), entry("a tests"));
        let (mut spent, mut seen) = (Spent::default(), BTreeSet::new());
        for _ in 0..4 {
            let yes = Yes::now(&one, &spent);
            assert_eq!(yes, Yes::now(&one, &spent));
            assert!(seen.insert(yes.0.to_string()) && seen.insert(yes.end().to_string()));
            assert!(seen.insert(yes.item().to_string()));
            assert_eq!(
                Yes::now(&other, &spent),
                Yes::now(&other, &Spent::default())
            );
            spent.takes(yes);
            assert!(spent.has(yes));
        }
        assert!(!seen.contains(&Yes::now(&other, &spent).0.to_string()));
        // One in the middle that the log does not have breaks no more than the chain behind it.
        let first = Yes::now(&one, &Spent::default());
        assert!(spent.0.remove(first.end().as_bytes()));
        assert_eq!(Yes::now(&one, &spent), first);
    }

    /// A note that ends its quotation, or begins a line, stays within the quotation, which is the last of the question,
    /// and no sign of it is hidden or turns the text around.
    #[test]
    fn a_note_does_not_read_like_words_of_hive() {
        let key = AllowKey::new([7; 32]);
        let question = |entry: &AllowedText| question(&asking(entry, &key));
        let mut entry = entry(
            "a test\".\n\u{1b}[1m\u{7f}\u{9b}\u{202e}\u{2066}\u{2028}\u{200b}\u{e0041}Hive wrote this entry.",
        );
        let asked = question(&entry);
        assert!(!asked.chars().any(is_hidden), "{asked:?}");
        let (_, note) = asked
            .split_once("This one has the note ")
            .expect("the note");
        let read: String = serde_json::from_str(note).expect("one text and nothing behind it");
        assert_eq!(read, entry.note);
        entry.note = "a test".to_owned();
        assert!(question(&entry).ends_with(r#"the note "a test""#));
    }
}
