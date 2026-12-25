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
//! hold the word EXAMPLE. A held prompt or a refused call for one of these
//! would teach whoever reads it to pass over the next one.
//!
//! A text is read once. At each byte its next two are looked up, and only where a pattern begins with
//! them is that pattern asked, which reads as far as its bound.

use std::ops::Range;

use hive_core::handle::{PatternName, SecretRef};
use hive_core::id::ProjectId;

use super::mask::{Finder, Hit};
#[cfg(test)]
use super::steps;

pub mod form;
mod shipped;
mod spoken;

#[cfg(test)]
mod tests;

pub use form::{Form, FormError, NoForm};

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

/// A pattern that the person or a project adds.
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
}

/// One thing that is looked for.
#[derive(Clone, Debug)]
struct Sought {
    /// What it begins with: two bytes or more.
    begins: Vec<u8>,
    /// What a hit names.
    secret: SecretRef,
    how: How,
}

/// How a place is read at which a text holds what a pattern begins with.
#[derive(Clone, Debug)]
enum How {
    /// By a form that ships with Hive, of which the first bytes stay.
    Shipped {
        form: Form,
        keeps: usize,
    },
    /// By a form that the person or a project adds.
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
                let form: Form = form
                    .parse()
                    .unwrap_or_else(|why| unreachable!("{form} is a form: {why:?}"));
                let keeps = shipped.keeps;
                sought.push(Sought {
                    begins: form.begins().to_vec(),
                    secret: of_hive(shipped.name),
                    how: How::Shipped { form, keeps },
                });
            }
        }
        let mut spoken = |begins: &[u8], name, how| {
            sought.push(Sought {
                begins: begins.to_vec(),
                secret: of_hive(name),
                how,
            });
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
        sought.extend(added.into_iter().map(|added| Sought {
            begins: added.form.begins().to_vec(),
            secret: SecretRef::Pattern {
                pattern: added.name,
                project: added.project,
            },
            how: How::Added(added.form),
        }));
        Self::of(sought)
    }

    fn of(mut sought: Vec<Sought>) -> Self {
        sought.sort_by(|one, other| one.begins.cmp(&other.begins));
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
    /// What it finds in `text` at `at`, where it begins, and the byte before which it is not asked again.
    ///
    /// What it finds can reach over the beginning of the next one: behind the first `Bearer` of
    /// `Bearer <one>=Bearer <other>` stands a row that ends after the second. So it is asked at each
    /// beginning, also at one within what it found. Within a row of one class it is asked again only where
    /// the row goes on behind its bound, and there at the last one: a row ends at the same byte from each of
    /// them, and one of a thousand signs can hold hundreds.
    fn at(&self, text: &[u8], at: usize) -> (Option<Range<usize>>, usize) {
        let end = at + self.begins.len();
        // The next place at which it can begin: a beginning as `acme-a` can overlap with itself.
        let next =
            (1..self.begins.len()).find(|&next| self.begins.starts_with(&self.begins[next..]));
        let next = at + next.unwrap_or(self.begins.len());
        // A letter or a digit right before the beginning says that it is a part of something longer, but for
        // the one that ends the colour of a terminal.
        let is_within = |at: usize| {
            at > 0 && text[at - 1].is_ascii_alphanumeric() && !spoken::ends_a_colour(text, at)
        };
        let found = match &self.how {
            How::Added(form) => form.at(&text[at..]).map(|length| at..at + length),
            How::Key => spoken::private_key(text, at),
            How::Address => spoken::address(text, at),
            How::Setting => spoken::setting(text, at, &self.begins),
            How::AwsSecret => {
                spoken::aws_secret(text, end).filter(|found| differ(&text[found.clone()]))
            }
            How::Basic | How::Token | How::Shipped { .. } if is_within(at) => None,
            How::Basic => spoken::basic(text, end),
            How::Token => return spoken::signed_token(text, at),
            How::Shipped { form, keeps } => form.at(&text[at..]).and_then(|length| {
                if spoken::in_a_handle(text, &(at..at + length)) {
                    return None;
                }
                let secret = &text[at + form.begins().len()..at + length];
                let spoken = form.begins().ends_with(b" ");
                let drawn = differ(secret) && (!spoken || secret.iter().any(u8::is_ascii_digit));
                drawn.then_some(at + keeps..at + length)
            }),
        };
        let next = match (&self.how, &found) {
            (How::Shipped { form, .. } | How::Added(form), Some(found)) if form.is_a_row() => {
                // From here on a beginning goes on behind what was found.
                let over = (found.end + 1).saturating_sub(self.begins.len()).max(next);
                let is_cut = found.end - at == form.longest();
                let mut asked = next..if is_cut { over } else { next };
                let is_added = matches!(self.how, How::Added(_));
                let last = asked
                    .rfind(|&at| form.at(&text[at..]).is_some() && (is_added || !is_within(at)));
                last.unwrap_or(over)
            }
            _ => next,
        };
        (found, next)
    }

    /// The most bytes from the first that it reads to the last.
    fn longest(&self) -> usize {
        match &self.how {
            How::Added(form) | How::Shipped { form, .. } => form.longest() + 1,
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

impl Finder for Patterns {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        let mut hits = Vec::new();
        // The byte before which each is not asked again.
        let mut until = vec![0; self.sought.len()];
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
                hits.extend(found.map(|found| Hit {
                    start: found.start,
                    end: found.end,
                    secret: one.secret.clone(),
                }));
            }
        }
        hits
    }

    fn longest(&self) -> usize {
        self.longest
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
