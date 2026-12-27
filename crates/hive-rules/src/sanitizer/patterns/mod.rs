//! The patterns: the forms in which secrets come, for a value that no vault holds
//! (`docs/concepts/sanitizer.md`, how a secret is recognised). This is a pure core of the nightly
//! mutation lane (B23).
//!
//! [`Patterns`] is a [`Finder`], so the one function that masks asks it as it asks the matcher of the
//! vault, and [`Together`] asks both. It holds no value and needs no key, so it finds what it finds
//! also where the vault is closed.
//!
//! **Only what has a fixed shape is a pattern**, as the person decided: the key of a provider that
//! begins with that provider's own signs ([`shipped`]), the block of a private key, a signed token and a
//! connection string with a password in it ([`spoken`]), and what the person or a project writes as a
//! [`Form`]. A row of signs that only looks drawn by chance is none: hashes, ids and the data of a test
//! are such rows as well.
//!
//! **What stands in the place of a secret and is none passes**: a handle, also where its name begins as a
//! key does, a variable, a name of a program, a word such as `password`, a password that is the name of its
//! user or has fewer than six signs, a row of few signs, and the keys of the documentation of AWS, which
//! hold the word EXAMPLE. So does what base64 holds by chance, and the id of a key in a signed link, which says who
//! signed it and opens nothing ([`beside`]). A held prompt or a refused call for one of these
//! would teach whoever reads it to pass over the next one. So does what the person allowed ([`allowed`]), and what
//! reaches out of such a text is none of it.
//!
//! A text is read once. At each byte its next two are looked up, and only where a pattern begins with
//! them is that pattern asked, which reads as far as its bound.

use std::cmp::Reverse;
use std::ops::Range;
use std::sync::Arc;

use hive_core::handle::{PatternName, SecretRef};
use hive_core::id::ProjectId;

use super::mask::{Finder, Hit};
#[cfg(test)]
use super::steps;

pub mod allowed;
mod beside;
pub mod form;
mod shipped;
mod spoken;

#[cfg(test)]
mod tests;

pub use allowed::{Allows, TextPrint};
pub use form::{Form, FormError, NoForm};
pub(super) use spoken::plain;

use beside::Beside;

use form::{Row, apart};

/// The names of the patterns that ship with Hive and that no form writes.
const PRIVATE_KEY: &str = "private-key";
const BASIC_CREDENTIALS: &str = "basic-credentials";
const SIGNED_TOKEN: &str = "signed-token";
const CONNECTION_STRING: &str = "connection-string";
const AWS_SECRET_KEY: &str = "aws-secret-key";

/// The fewest different signs of what a form of the shipped ones finds behind its beginning.
const DIFFERENT: usize = 4;

/// What the documentation of AWS writes into a key that is none.
const EXAMPLE: &[u8] = b"EXAMPLE";

/// A pattern that the person adds.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Added {
    /// Its name.
    pub name: PatternName,
    /// The project whose file adds it, or `None` for one of the installation.
    pub project: Option<ProjectId>,
    /// Its form.
    pub form: Form,
}

/// The patterns that a text is searched by.
#[derive(Clone, Debug)]
pub struct Patterns {
    /// What is looked for, in the order of what each begins with.
    sought: Vec<Sought>,
    /// The two bytes that one of them begins with, one bit for each pair.
    pairs: Box<[u64]>,
    longest: usize,
    /// What is found and passes all the same.
    allowed: Option<Arc<dyn Allows>>,
}

/// One thing that is looked for.
#[derive(Clone, Debug)]
struct Sought {
    /// What it begins with: two bytes or more.
    begins: Vec<u8>,
    /// How far behind a beginning the next one can stand: one as `acme-a` can overlap with itself.
    apart: usize,
    /// What a hit names.
    secret: SecretRef,
    /// The place of the first that names the same, among all that is looked for.
    named: usize,
    how: How,
}

/// How a place is read at which a text holds what a pattern begins with.
#[derive(Clone, Debug)]
enum How {
    /// By a form that ships with Hive, of which the first bytes stay.
    Shipped {
        form: Form,
        keeps: usize,
        beside: Beside,
    },
    /// By a form that the person adds.
    Added(Form),
    Key,
    Basic,
    Token,
    Address,
    Setting,
    AwsSecret,
}

impl Patterns {
    /// The patterns that ship with Hive, and `added`.
    pub fn new(added: impl IntoIterator<Item = Added>) -> Self {
        let mut sought = Vec::new();
        for shipped in shipped::SHIPPED {
            for form in shipped.forms {
                let beside = Beside::of(shipped.name, form);
                let form: Form = form
                    .parse()
                    .unwrap_or_else(|why| unreachable!("{form} is a form: {why:?}"));
                let keeps = shipped.keeps;
                let begins = form.begins().to_vec();
                let how = How::Shipped {
                    form,
                    keeps,
                    beside,
                };
                sought.push(Sought::new(begins, of_hive(shipped.name), how));
            }
        }
        let mut spoken = |begins: &[u8], name, how| {
            sought.push(Sought::new(begins.to_vec(), of_hive(name), how));
        };
        spoken(spoken::KEY_BEGINS, PRIVATE_KEY, How::Key);
        for word in spoken::BASIC {
            spoken(word, BASIC_CREDENTIALS, How::Basic);
        }
        spoken(spoken::TOKEN_BEGINS, SIGNED_TOKEN, How::Token);
        spoken(spoken::ADDRESS, CONNECTION_STRING, How::Address);
        for name in spoken::PASSWORDS {
            spoken(name, CONNECTION_STRING, How::Setting);
        }
        for name in shipped::AWS_SECRET_NAMES {
            spoken(name.as_bytes(), AWS_SECRET_KEY, How::AwsSecret);
        }
        sought.extend(added.into_iter().map(|added| {
            let secret = SecretRef::Pattern {
                pattern: added.name,
                project: added.project,
            };
            let begins = added.form.begins().to_vec();
            Sought::new(begins, secret, How::Added(added.form))
        }));
        Self::of(sought)
    }

    fn of(mut sought: Vec<Sought>) -> Self {
        sought.sort_by(|one, other| one.begins.cmp(&other.begins));
        for nth in 0..sought.len() {
            let first = sought[..nth]
                .iter()
                .position(|one| one.secret == sought[nth].secret);
            sought[nth].named = first.unwrap_or(nth);
        }
        let mut pairs = vec![0; 1 << 10].into_boxed_slice();
        for one in &sought {
            let pair = pair(&one.begins);
            pairs[pair >> 6] |= 1 << (pair & 63);
        }
        let longest = sought.iter().map(Sought::longest).max().unwrap_or(0);
        Self {
            sought,
            pairs,
            longest,
            allowed: None,
        }
    }

    /// The names of the patterns that ship with Hive, in their order, each once.
    pub fn names() -> Vec<&'static str> {
        let mut names: Vec<_> = shipped::SHIPPED.iter().map(|one| one.name).collect();
        names.extend([
            PRIVATE_KEY,
            BASIC_CREDENTIALS,
            SIGNED_TOKEN,
            CONNECTION_STRING,
            AWS_SECRET_KEY,
        ]);
        names.sort_unstable();
        names
    }
}

/// The reference to a pattern that ships with Hive.
fn of_hive(name: &str) -> SecretRef {
    let pattern = name
        .parse()
        .unwrap_or_else(|why| unreachable!("{name} is a name of a pattern: {why:?}"));
    SecretRef::Pattern {
        pattern,
        project: None,
    }
}

/// The first two bytes of `text`, which has as many, as a number.
fn pair(text: &[u8]) -> usize {
    usize::from(text[0]) << 8 | usize::from(text[1])
}

impl Sought {
    fn new(begins: Vec<u8>, secret: SecretRef, how: How) -> Self {
        Self {
            apart: apart(&begins),
            begins,
            secret,
            named: 0,
            how,
        }
    }

    /// What it finds in `text` at `at`, where it begins, and the byte before which it is not asked again.
    ///
    /// What it finds can reach over the beginning of the next one: behind the first `Bearer` of
    /// `Bearer <one>=Bearer <other>` stands a row that ends after the second. So it is asked at each
    /// beginning, also at one within what it found. Within a row of one class it is asked again only where
    /// the row goes on behind its bound, and there at the last one: a row ends at the same byte from each of
    /// them, and one of a thousand signs can hold hundreds.
    fn at(&self, text: &[u8], at: usize) -> (Option<Range<usize>>, usize) {
        let end = at + self.begins.len();
        let found = match &self.how {
            How::Added(form) => form.at(&text[at..]).map(|length| at..at + length),
            How::Key => spoken::private_key(text, at),
            How::Address => spoken::address(text, at),
            How::Setting => spoken::setting(text, at, &self.begins),
            How::AwsSecret => {
                spoken::aws_secret(text, end).filter(|found| differ(&text[found.clone()]))
            }
            How::Basic | How::Token | How::Shipped { .. } if is_within(text, at) => None,
            How::Basic => spoken::basic(text, end),
            How::Token => return spoken::signed_token(text, at),
            How::Shipped {
                form,
                keeps,
                beside,
            } => form.at(&text[at..]).and_then(|length| {
                let found = at..at + length;
                if spoken::in_a_handle(text, &found) || beside.says_it_is_none(text, &found) {
                    return None;
                }
                let secret = &text[at + form.begins().len()..at + length];
                let spoken = form.begins().ends_with(b" ");
                let drawn = differ(secret) && (!spoken || secret.iter().any(u8::is_ascii_digit));
                drawn.then_some(at + keeps..at + length)
            }),
        };
        let row = match &self.how {
            How::Shipped { form, .. } | How::Added(form) => form.row(),
            _ => None,
        };
        let next = row.map_or(at + self.apart, |row| {
            self.behind_a_row(text, at, row, found.is_some())
        });
        (found, next)
    }

    /// The byte before which it is not asked again where a `row` of one class stands behind its beginning at `at`.
    /// A row ends at the same byte from each beginning within it. So where it is too short from this one, it is
    /// from each, and where it was found to its end, each finds a part of that.
    fn behind_a_row(&self, text: &[u8], at: usize, row: Row<'_>, is_found: bool) -> usize {
        let next = at + self.apart;
        let begins = at + self.begins.len();
        let (least, most) = row.bounds();
        // No more are counted than say whether it is found again at a beginning within what it finds.
        let counted = if is_found { most + least } else { least };
        let signs = row.signs(&text[begins..], counted);
        if signs >= least && !is_found {
            return next;
        }
        // From here on a beginning goes on behind that end.
        let over = begins + signs.min(most) + 1;
        let over = over.saturating_sub(self.begins.len()).max(next);
        if signs <= most {
            return over;
        }
        // The row goes on, and the last beginning within what was found reaches furthest.
        let is_added = matches!(self.how, How::Added(_));
        let finds = |&at: &usize| {
            #[cfg(test)]
            steps::count(1);
            at + self.begins.len() + least <= begins + signs
                && text[at..].starts_with(&self.begins)
                && (is_added || !is_within(text, at))
        };
        (next..over).rev().find(finds).unwrap_or(over)
    }

    /// The most bytes from the first that it reads to the last.
    fn longest(&self) -> usize {
        match &self.how {
            How::Added(form) => form.longest() + 1,
            How::Shipped { form, .. } => form.longest() + beside::REACH,
            How::Key => spoken::KEY,
            How::Basic => self.begins.len() + spoken::BASIC_SIGNS,
            How::Token => 3 * spoken::TOKEN + 3,
            How::Address => 3 * spoken::WORD + 8,
            How::Setting => 3 * spoken::WORD + self.begins.len() + 3,
            How::AwsSecret => self.begins.len() + 64,
        }
    }
}

/// Whether what stands behind the beginning of a form is drawn, and no row of few signs that stands for
/// a key in a text about one.
fn differ(secret: &[u8]) -> bool {
    let mut signs = [false; 256];
    for &byte in secret {
        signs[usize::from(byte)] = true;
    }
    let example = secret.windows(EXAMPLE.len()).any(|part| part == EXAMPLE);
    !example && signs.iter().filter(|&&sign| sign).count() >= DIFFERENT
}

/// Whether a letter or a digit right before `at` says that what begins there is a part of something longer. The one
/// that ends the colour of a terminal does not.
fn is_within(text: &[u8], at: usize) -> bool {
    at > 0 && text[at - 1].is_ascii_alphanumeric() && !spoken::ends_a_colour(text, at)
}

/// How many of the patterns that a file adds say by their name what they find at one place. Where more of them
/// find something there, the first of these counts for it as well, so that there are never many more hits than a
/// text has places.
const AT_ONE_PLACE: usize = 8;

/// The hits of the patterns that a file adds which reach on, each with the number of its pattern.
#[derive(Default)]
struct Open(Vec<(usize, usize)>);

impl Open {
    /// Adds what the pattern `nth` found to `hits`. Where it goes on with what the same one found before, the two
    /// are one.
    fn add(&mut self, hits: &mut Vec<Hit>, nth: usize, found: Range<usize>, secret: &SecretRef) {
        self.0.retain(|&(_, hit)| hits[hit].end > found.start);
        let same = self.0.iter().find(|(of, _)| *of == nth);
        let first = || (self.0.first()).filter(|_| self.0.len() >= AT_ONE_PLACE);
        if let Some(&(_, hit)) = same.or_else(first) {
            hits[hit].end = hits[hit].end.max(found.end);
        } else {
            self.0.push((nth, hits.len()));
            hits.push(Hit {
                start: found.start,
                end: found.end,
                secret: secret.clone(),
            });
        }
    }
}

impl Patterns {
    /// The same, which pass what `allowed` holds.
    #[must_use]
    pub fn allowing(self, allowed: Option<Arc<dyn Allows>>) -> Self {
        Self { allowed, ..self }
    }

    /// Whether the person allowed `text`, which was found as `secret`.
    fn allows(&self, secret: &SecretRef, text: &[u8]) -> bool {
        match (&self.allowed, secret) {
            (Some(allowed), SecretRef::Pattern { pattern, .. }) => allowed.allows(pattern, text),
            _ => false,
        }
    }

    /// What the patterns find at the byte `at` of `text` and the person did not allow: the name of each and what it
    /// takes for a secret, each once.
    pub fn found_at(&self, text: &[u8], at: usize) -> Vec<(PatternName, Range<usize>)> {
        let mut there: Vec<(PatternName, Range<usize>)> = Vec::new();
        self.each_place(text, |found| {
            for (one, found) in found {
                let SecretRef::Pattern { pattern, .. } = &one.secret else {
                    continue;
                };
                let is_new = || {
                    there
                        .iter()
                        .all(|one| *one != (pattern.clone(), found.clone()))
                };
                let holds = found.contains(&at) && is_new();
                if holds && !self.allows(&one.secret, &text[found.clone()]) {
                    there.push((pattern.clone(), found.clone()));
                }
            }
        });
        there
    }

    /// What finds in a text only what these patterns find and `names` has a name for, each under that name. By it
    /// whoever lets a text pass can say afterwards which places of it passed, however they are written there.
    pub fn those_of<'a>(&'a self, names: &'a Names) -> ThoseOf<'a> {
        ThoseOf {
            patterns: self,
            names,
        }
    }

    /// Hands to `gives` what is found at each place of `text` at which something is.
    fn each_place<'p>(&'p self, text: &[u8], mut gives: impl FnMut(&[(&'p Sought, Range<usize>)])) {
        // The byte before which each is not asked again.
        let mut until = vec![0; self.sought.len()];
        let mut there = Vec::new();
        for (at, two) in text.windows(2).enumerate() {
            let pair = pair(two);
            if self.pairs[pair >> 6] >> (pair & 63) & 1 == 0 {
                continue;
            }
            let first = self.sought.partition_point(|one| one.begins[..2] < *two);
            for (one, until) in self.sought.iter().zip(&mut until).skip(first) {
                if one.begins[..2] != *two {
                    break;
                }
                #[cfg(test)]
                steps::count(1);
                if at < *until || !text[at..].starts_with(&one.begins) {
                    continue;
                }
                let (found, next) = one.at(text, at);
                *until = next;
                there.extend(found.map(|found| (one, found)));
            }
            if !there.is_empty() {
                gives(&there);
                there.clear();
            }
        }
    }
}

impl Finder for Patterns {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        let mut hits = Vec::new();
        let mut open = Open::default();
        // What the person allowed that reaches furthest, for each name. A part of it is allowed with it. What begins
        // before it or reaches out of it is another text, and is found also where it is asked later: an address
        // finds its password far behind the place at which it is asked.
        let mut lifted = vec![0..0; self.sought.len()];
        self.each_place(text, |found| {
            for (one, found) in found {
                // Of two that end at one byte the longer one holds the other.
                let reach = |range: &Range<usize>| (range.end, Reverse(range.start));
                let reaches = reach(found) > reach(&lifted[one.named]);
                if reaches && self.allows(&one.secret, &text[found.clone()]) {
                    lifted[one.named] = found.clone();
                }
            }
            for (one, found) in found {
                let lifted = &lifted[one.named];
                let is_part = lifted.start <= found.start && found.end <= lifted.end;
                // It is allowed itself also where one that reaches further took the place.
                if is_part || self.allows(&one.secret, &text[found.clone()]) {
                    continue;
                }
                if matches!(one.how, How::Added(_)) {
                    open.add(&mut hits, one.named, found.clone(), &one.secret);
                } else {
                    hits.push(Hit {
                        start: found.start,
                        end: found.end,
                        secret: one.secret.clone(),
                    });
                }
            }
        });
        hits
    }

    fn longest(&self) -> usize {
        self.longest
    }
}

/// Gives what a pattern found the name under which it is told, or none where nobody asks for it.
pub type Names = dyn Fn(&PatternName, &[u8]) -> Option<SecretRef> + Send + Sync;

/// A part of what the patterns find ([`Patterns::those_of`]).
#[derive(Clone, Copy)]
pub struct ThoseOf<'a> {
    patterns: &'a Patterns,
    names: &'a Names,
}

impl Finder for ThoseOf<'_> {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        let mut hits = Vec::new();
        self.patterns.each_place(text, |found| {
            for (one, found) in found {
                let SecretRef::Pattern { pattern, .. } = &one.secret else {
                    continue;
                };
                hits.extend(
                    (self.names)(pattern, &text[found.clone()]).map(|secret| Hit {
                        start: found.start,
                        end: found.end,
                        secret,
                    }),
                );
            }
        });
        hits
    }

    fn longest(&self) -> usize {
        self.patterns.longest
    }
}

/// The values of a vault and the patterns, asked together.
#[derive(Clone, Copy)]
pub struct Together<'a> {
    /// What finds the values that have a handle.
    pub known: &'a dyn Finder,
    /// The patterns.
    pub patterns: &'a Patterns,
}

impl Finder for Together<'_> {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        let mut hits = self.known.find(text);
        hits.extend(self.patterns.find(text));
        hits
    }

    fn longest(&self) -> usize {
        self.known.longest().max(self.patterns.longest())
    }

    fn known(&self) -> Option<&dyn Finder> {
        Some(self.known)
    }
}
