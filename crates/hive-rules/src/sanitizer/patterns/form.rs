//! The form of a secret: a beginning that is written out, and then signs of a class, each so many
//! times (`docs/concepts/sanitizer.md`, how a secret is recognised).
//!
//! A form is written as a small part of what a regular expression writes: `itk_[A-Za-z0-9]{32}`. It
//! holds signs that stand for themselves, classes of signs in square brackets, and behind either of
//! them how often it stands, `{32}` or `{20,64}`. A sign that has a meaning here stands for itself
//! behind a backslash. Nothing else is read, and what is left out is left out on purpose:
//!
//! - **A form has an end.** A `*` and a `+` have none, and the masking has to know how far a text can
//!   reach that it finds ([`Finder::longest`](super::super::Finder::longest)).
//! - **A form begins with signs that stand for themselves**, [`BEGINS`] at the least, so that a text is
//!   passed over quickly, and so that the form of a secret is not the form of any word.
//! - **A form is not short**: what it finds is [`LEAST`] bytes at the least, as many as a value of the
//!   vault is that is looked for by its bytes.
//!
//! What it takes to look for one is bounded by the form, whatever the text is ([`Form::cost`]).

use core::fmt;
use std::str::FromStr;

#[cfg(test)]
use super::super::steps;

/// The fewest signs that a form begins with, each standing for itself and exactly once.
pub const BEGINS: usize = 3;

/// The fewest bytes that a form finds.
pub const LEAST: usize = 12;

/// The most bytes that a form finds.
pub const MOST: usize = 1024;

/// The most parts of a form.
const PARTS: usize = 64;

/// A form of a secret.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Form {
    /// As it is written, for whoever hands it to another process.
    text: String,
    begins: Vec<u8>,
    parts: Vec<Part>,
}

/// Signs of one class, one after the other.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Part {
    signs: Signs,
    least: usize,
    most: usize,
}

/// A set of signs of ASCII.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
struct Signs(u128);

impl Signs {
    fn with(self, sign: u8) -> Self {
        Self(self.0 | 1 << (sign & 0x7f))
    }

    fn holds(self, byte: u8) -> bool {
        byte.is_ascii() && self.0 >> byte & 1 == 1
    }
}

/// Why a text is not a form, and at which of its bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FormError {
    /// The byte of the text at which it stops being one.
    pub at: usize,
    /// Why.
    pub why: NoForm,
}

/// Why a text is not a form.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum NoForm {
    /// It begins with fewer than [`BEGINS`] signs that stand for themselves.
    Begins,
    /// It can be shorter than [`LEAST`] bytes.
    Short,
    /// It can be longer than [`MOST`] bytes, or has too many parts.
    Long,
    /// It holds a sign that has no meaning here, or a letter past ASCII.
    Sign,
    /// A class of signs is not closed, is empty, or holds a range that goes backwards.
    Class,
    /// The count of a part does not read.
    Count,
}

impl fmt::Display for FormError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.why {
            NoForm::Begins => write!(
                f,
                "a form begins with {BEGINS} signs or more that stand for themselves, as `itk_[A-Za-z0-9]{{32}}` does"
            ),
            NoForm::Short => write!(f, "a form is {LEAST} characters long or longer"),
            NoForm::Long => write!(f, "a form is {MOST} characters long at the most"),
            NoForm::Sign => write!(
                f,
                "character {}: a form holds signs of ASCII, classes as `[A-Za-z0-9]` and counts as `{{32}}` or `{{20,64}}`, and a backslash before any other sign that has a meaning in a regular expression",
                self.at + 1
            ),
            NoForm::Class => write!(
                f,
                "character {}: a class of signs is written as `[A-Za-z0-9_-]`",
                self.at + 1
            ),
            NoForm::Count => write!(
                f,
                "character {}: a count is written as `{{32}}` or `{{20,64}}`",
                self.at + 1
            ),
        }
    }
}

impl std::error::Error for FormError {}

impl FromStr for Form {
    type Err = FormError;

    fn from_str(text: &str) -> Result<Self, FormError> {
        let mut read = Read {
            text: text.as_bytes(),
            at: 0,
        };
        let mut begins = Vec::new();
        let mut parts: Vec<Part> = Vec::new();
        while read.at < read.text.len() {
            let (signs, one) = read.signs()?;
            let (least, most) = read.count()?;
            match one {
                Some(sign) if parts.is_empty() && (least, most) == (1, 1) => begins.push(sign),
                _ => parts.push(Part { signs, least, most }),
            }
        }
        let all = |why| FormError { at: 0, why };
        let form = Self {
            text: text.to_owned(),
            begins,
            parts,
        };
        if form.begins.len() < BEGINS {
            return Err(all(NoForm::Begins));
        }
        if form.length(|part| part.least) < LEAST {
            return Err(all(NoForm::Short));
        }
        if form.longest() > MOST || form.parts.len() > PARTS {
            return Err(all(NoForm::Long));
        }
        Ok(form)
    }
}

/// How far behind one of these beginnings the next one can stand.
pub(super) fn apart(begins: &[u8]) -> usize {
    let again = (1..begins.len()).find(|&next| begins.starts_with(&begins[next..]));
    again.unwrap_or(begins.len())
}

/// A row of one class, which is all that stands behind the signs that a form begins with.
#[derive(Clone, Copy)]
pub(super) struct Row<'f>(&'f Part);

impl Row<'_> {
    /// The fewest and the most signs of it that the form finds.
    pub(super) fn bounds(self) -> (usize, usize) {
        (self.0.least, self.0.most)
    }

    /// How many signs of the class `text` begins with, of which no more than `most` are counted.
    pub(super) fn signs(self, text: &[u8], most: usize) -> usize {
        let signs = text.iter().take(most);
        let signs = signs.take_while(|&&byte| self.0.signs.holds(byte)).count();
        #[cfg(test)]
        steps::count(signs);
        signs
    }
}

// What a search takes, in quarters of a nanosecond, as it was measured on a usual machine over the texts that make each
// form take longest.

/// To be asked at a place at which the text holds what the form begins with.
const ASKED: usize = 80;

/// To find something there and to keep it.
const FOUND: usize = 112;

/// To go over a row that is found, for each of its bytes.
const ROW: usize = 18;

/// To look at one byte for one of many parts.
const STEP: usize = 9;

/// To go on to the next of many parts.
const PART: usize = 22;

impl Form {
    /// The form as it is written, which reads as the same one.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The signs that it begins with.
    pub(super) fn begins(&self) -> &[u8] {
        &self.begins
    }

    /// The most that a search for it takes for each byte of a text, in quarters of a nanosecond on a usual machine. It
    /// is asked once in as many bytes as lie between two of its beginnings. A row of one class is read in one go, and
    /// behind one that was found it is asked again where that ends.
    pub fn cost(&self) -> usize {
        let apart = apart(&self.begins);
        // A comparison takes sixteen bytes at once, and a beginning is compared by each who looks at it.
        let compared = self.begins.len() / 16;
        if let Some(row) = self.row() {
            let (least, _) = row.bounds();
            let asked = (ASKED + 2 * compared).div_ceil(apart);
            let found = (FOUND + 6 * compared).div_ceil(apart.max(least)) + ROW;
            return asked.max(found);
        }
        let parts = STEP * self.within() + PART * self.parts.len();
        (ASKED + FOUND + 4 * compared + parts).div_ceil(apart)
    }

    /// The most steps that a search for it takes for each byte of a text, a step being one look at one byte. They
    /// are many where the counts of its parts are far apart and it can begin again soon, since at each beginning
    /// every length is looked at that its parts can have. A test counts them.
    #[cfg(test)]
    pub(super) fn steps(&self) -> usize {
        // A comparison takes many bytes at once.
        let compared = 3 + self.begins.len() / 16;
        if self.row().is_some() {
            return 3 * compared + 8;
        }
        compared + self.within().div_ceil(apart(&self.begins))
    }

    /// The share of the places in a text of signs drawn from `alphabet`, each as often as the others, at which the form
    /// is found. It is a little more than that where a part before the last has several lengths, since it counts each.
    #[cfg(test)]
    pub(super) fn chance(&self, alphabet: &[u8]) -> f64 {
        let number = |many: usize| f64::from(u32::try_from(many).unwrap_or(u32::MAX));
        let share = |signs: Signs| {
            let held = alphabet.iter().filter(|&&sign| signs.holds(sign));
            number(held.count()) / number(alphabet.len())
        };
        let begins = self.begins.iter();
        let begins = begins.map(|&sign| share(Signs::default().with(sign)));
        let last = self.parts.len().saturating_sub(1);
        let parts = self.parts.iter().enumerate().map(|(nth, part)| {
            let least = i32::try_from(part.least).unwrap_or(i32::MAX);
            let lengths = if nth == last {
                0
            } else {
                part.most - part.least
            };
            share(part.signs).powi(least) * number(1 + lengths)
        });
        begins.chain(parts).product()
    }

    /// The most looks at one byte that its parts take from one beginning. From each byte at which the parts until then
    /// can end, a part is as long as it can be.
    fn within(&self) -> usize {
        let mut ends = 1;
        let mut within = 0;
        for part in &self.parts {
            within += ends + part.most;
            ends += part.most - part.least;
        }
        within
    }

    /// The most bytes that it finds.
    pub(super) fn longest(&self) -> usize {
        self.length(|part| part.most)
    }

    /// The one class that stands behind the signs that it begins with, where it is one alone, as in most forms.
    /// Such a form finds a row of the class to its end.
    pub(super) fn row(&self) -> Option<Row<'_>> {
        match self.parts.as_slice() {
            [part] => Some(Row(part)),
            _ => None,
        }
    }

    fn length(&self, of: impl Fn(&Part) -> usize) -> usize {
        self.parts
            .iter()
            .map(of)
            .fold(self.begins.len(), usize::saturating_add)
    }

    /// The length of the longest text of this form with which `text` begins, or `None` where it begins
    /// with none.
    ///
    /// It goes through the parts one by one and keeps every length that the parts until then can have.
    /// So it finds the longest one also where a class holds the sign that the next part begins with, and
    /// takes a time that its length bounds.
    pub(super) fn at(&self, text: &[u8]) -> Option<usize> {
        let rest = text.strip_prefix(self.begins.as_slice())?;
        if let Some(row) = self.row() {
            let (least, most) = row.bounds();
            let signs = row.signs(rest, most);
            return (signs >= least).then_some(self.begins.len() + signs);
        }
        // Whether the parts until now can end before each byte of the rest, from the first at which they can. The
        // two lists change places at each part, so that no part asks for memory.
        let room = (self.longest() - self.begins.len()).min(rest.len()) + 1;
        let (mut ends, mut next) = (Vec::with_capacity(room), Vec::with_capacity(room));
        ends.push(true);
        let (mut rest, mut length) = (rest, self.begins.len());
        for part in &self.parts {
            next.clear();
            // The first byte of the signs of the class that stand without a gap before `at`, and how many
            // of the ends from there on are as far back as the part is long.
            let mut from = 0;
            let mut within = 0_usize;
            let far = (ends.len() + part.most).min(rest.len() + 1);
            for at in 0..far {
                if at > 0 && !part.signs.holds(rest[at - 1]) {
                    if at >= ends.len() {
                        break;
                    }
                    from = at;
                    within = 0;
                }
                // The end that comes into reach now, and the one that goes out of it.
                if let Some(near) = at.checked_sub(part.least)
                    && near >= from
                    && ends.get(near) == Some(&true)
                {
                    within += 1;
                }
                if let Some(gone) = at.checked_sub(part.most + 1)
                    && gone >= from
                    && ends.get(gone) == Some(&true)
                {
                    within -= 1;
                }
                next.push(within > 0);
            }
            #[cfg(test)]
            steps::count(next.len());
            let first = next.iter().position(|&end| end)?;
            next.drain(..first);
            (rest, length) = (&rest[first..], length + first);
            std::mem::swap(&mut ends, &mut next);
        }
        let last = ends.iter().rposition(|&end| end)?;
        Some(length + last)
    }
}

/// The reading of a form.
struct Read<'a> {
    text: &'a [u8],
    at: usize,
}

impl Read<'_> {
    /// The next sign or class, and the sign where it is one that stands for itself.
    fn signs(&mut self) -> Result<(Signs, Option<u8>), FormError> {
        let start = self.at;
        if self.text[start] == b'[' {
            self.at += 1;
            return self.class(start).map(|signs| (signs, None));
        }
        let sign = self.sign(b"[](){}|*+?.^$")?;
        Ok((Signs::default().with(sign), Some(sign)))
    }

    /// The rest of the class that begins at `start`.
    fn class(&mut self, start: usize) -> Result<Signs, FormError> {
        let error = |at| FormError {
            at,
            why: NoForm::Class,
        };
        let mut signs = Signs::default();
        loop {
            match self.text.get(self.at) {
                None => return Err(error(start)),
                Some(b']') => break,
                Some(_) => {}
            }
            let at = self.at;
            let first = self.sign(b"[^")?;
            let ranges = self.text.get(self.at) == Some(&b'-')
                && self.text.get(self.at + 1).is_some_and(|&end| end != b']');
            let last = if ranges {
                self.at += 1;
                self.sign(b"[^")?
            } else {
                first
            };
            if last < first {
                return Err(error(at));
            }
            signs = (first..=last).fold(signs, Signs::with);
        }
        self.at += 1;
        if signs == Signs::default() {
            return Err(error(start));
        }
        Ok(signs)
    }

    /// The next sign that stands for itself: a printable one of ASCII that is none of `meant`, or any
    /// that is no letter and no digit behind a backslash.
    fn sign(&mut self, meant: &[u8]) -> Result<u8, FormError> {
        let error = FormError {
            at: self.at,
            why: NoForm::Sign,
        };
        let behind = self.text[self.at] == b'\\';
        let sign = *self.text.get(self.at + usize::from(behind)).ok_or(error)?;
        let itself = if behind {
            sign.is_ascii_punctuation() || sign == b' '
        } else {
            (sign.is_ascii_graphic() || sign == b' ') && !meant.contains(&sign)
        };
        if !itself {
            return Err(error);
        }
        self.at += 1 + usize::from(behind);
        Ok(sign)
    }

    /// How often the sign or the class before it stands: once where nothing says it.
    fn count(&mut self) -> Result<(usize, usize), FormError> {
        let start = self.at;
        if self.text.get(start) != Some(&b'{') {
            return Ok((1, 1));
        }
        let error = FormError {
            at: start,
            why: NoForm::Count,
        };
        let rest = &self.text[start + 1..];
        let end = rest.iter().position(|&byte| byte == b'}').ok_or(error)?;
        let number = |digits: &[u8]| {
            let digits = std::str::from_utf8(digits).ok()?;
            let plain = digits.bytes().all(|byte| byte.is_ascii_digit());
            digits.parse::<usize>().ok().filter(|_| plain)
        };
        let mut ends = rest[..end].splitn(2, |&byte| byte == b',');
        let least = ends.next().and_then(number).ok_or(error)?;
        let most = ends.next().map_or(Some(least), number).ok_or(error)?;
        if most == 0 || most < least {
            return Err(error);
        }
        self.at = start + 1 + end + 1;
        Ok((least, most))
    }
}

#[cfg(test)]
mod tests {
    use hive_core::strategy::config;
    use proptest::prelude::*;

    use super::*;

    fn form(text: &str) -> Form {
        text.parse()
            .unwrap_or_else(|why| panic!("{text} is a form: {why:?}"))
    }

    fn found(form: &str, text: &str) -> Option<usize> {
        self::form(form).at(text.as_bytes())
    }

    #[test]
    fn a_form_finds_the_longest_text_that_begins_with_it() {
        for (is, text, length) in [
            ("itk_[a-z]{8}", "itk_abcdefgh", Some(12)),
            ("itk_[a-z]{8}", "itk_abcdefghij", Some(12)),
            ("itk_[a-z]{8}", "itk_abcdefg", None),
            ("itk_[a-z]{8}", "itk_abcdefG!", None),
            ("itk_[a-z]{8}", "Itk_abcdefgh", None),
            ("itk_[a-z]{8,10}", "itk_abcdefghijkl", Some(14)),
            ("itk_[a-z]{8,10}", "itk_abcdefghi-", Some(13)),
        ] {
            assert_eq!(found(is, text), length, "{is} in {text}");
        }
        // A class that holds the sign of the part behind it gives it back.
        assert_eq!(
            found("itk_[a-z]{4,20}x[0-9]{3}", "itk_axaxaxx123"),
            Some(14)
        );
        assert_eq!(found("itk_[a-z]{4,20}x[0-9]{3}", "itk_axaxaxx12"), None);
        assert_eq!(found("itk_[a-z]{0,20}[a-z]{8}", "itk_abcdefgh"), Some(12));
        assert_eq!(found("itk_a{2,3}[ab]{6}b", "itk_aaaabababb"), Some(14));
    }

    #[test]
    fn a_text_that_is_no_form_says_where_and_why() {
        for (text, at, why) in [
            ("[a-z]{32}", 0, NoForm::Begins),
            ("it[a-z]{32}", 0, NoForm::Begins),
            ("itk{3}[a-z]{32}", 0, NoForm::Begins),
            ("itk_[a-z]{7}", 0, NoForm::Short),
            ("itk_[a-z]{0,30}", 0, NoForm::Short),
            ("itk_[a-z]{1021}", 0, NoForm::Long),
            ("itk_[a-z]{99999999999999999999999}", 9, NoForm::Count),
            ("itk_[a-z]+", 9, NoForm::Sign),
            ("itk_.{32}", 4, NoForm::Sign),
            ("itk_(a|b){32}", 4, NoForm::Sign),
            ("itk_\\d{32}", 4, NoForm::Sign),
            ("itk_ä{32}", 4, NoForm::Sign),
            ("itk_[a-z{32}", 4, NoForm::Class),
            ("itk_[]{32}", 4, NoForm::Class),
            ("itk_[z-a]{32}", 5, NoForm::Class),
            ("itk_[^a]{32}", 5, NoForm::Sign),
            ("itk_[a-z]{32", 9, NoForm::Count),
            ("itk_[a-z]{,32}", 9, NoForm::Count),
            ("itk_[a-z]{32,}", 9, NoForm::Count),
            ("itk_[a-z]{+32}", 9, NoForm::Count),
            ("itk_[a-z]{32,20}", 9, NoForm::Count),
            ("itk_[a-z]{0}", 9, NoForm::Count),
        ] {
            assert_eq!(text.parse::<Form>(), Err(FormError { at, why }), "{text}");
        }
        let said = |at, why| FormError { at, why }.to_string();
        assert!(said(0, NoForm::Begins).contains("`itk_[A-Za-z0-9]{32}`"));
        assert!(said(4, NoForm::Sign).starts_with("character 5: "));
    }

    #[test]
    fn a_form_is_as_long_as_its_bounds_allow_and_no_longer() {
        assert_eq!(form("itk_[a-z]{1020}").longest(), MOST);
        assert_eq!(form("itk_[a-z]{8}").longest(), LEAST);
        assert_eq!(form("itk_[a-z]{8}").begins(), b"itk_");
        // A sign with a meaning stands for itself behind a backslash, in a class as beside one.
        assert_eq!(found(r"a\.\[b[\]\\x-]{8}", r"a.[b]\-x]\-x"), Some(12));
        assert_eq!(found("a-b/c[+/=-]{8}", "a-b/c+/=-+/=-"), Some(13));
        assert!(
            format!("itk_{}", "[a-z]".repeat(PARTS))
                .parse::<Form>()
                .is_ok()
        );
        assert!(
            format!("itk_{}", "[a-z]".repeat(PARTS + 1))
                .parse::<Form>()
                .is_err()
        );
    }

    /// The longest text of the parts with which `text` begins, looked for part by part in every way.
    fn slowly(parts: &[(Vec<u8>, usize, usize)], text: &[u8]) -> Option<usize> {
        let Some(((signs, least, most), rest)) = parts.split_first() else {
            return Some(0);
        };
        let run = text.iter().take_while(|byte| signs.contains(byte)).count();
        (*least..=run.min(*most))
            .filter_map(|length| Some(length + slowly(rest, &text[length..])?))
            .max()
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn a_form_finds_what_a_search_in_every_way_finds(
            parts in proptest::collection::vec(
                (proptest::collection::vec(b'a'..=b'c', 1..3), 0_usize..4, 0_usize..4),
                1..5,
            ),
            text in proptest::collection::vec(b'a'..=b'd', 0..14),
        ) {
            let mut parts: Vec<(Vec<u8>, usize, usize)> = parts
                .into_iter()
                .map(|(signs, least, more)| (signs, least, (least + more).max(1)))
                .collect();
            // What makes the form long enough stands before the parts that are drawn.
            parts.insert(0, (b"z".to_vec(), LEAST, LEAST));
            let written: String = parts
                .iter()
                .map(|(signs, least, most)| {
                    format!("[{}]{{{least},{most}}}", String::from_utf8_lossy(signs))
                })
                .collect();
            let form: Form = format!("itk{written}").parse().expect("a form");
            let text = [b"itk".to_vec(), vec![b'z'; LEAST], text].concat();
            let slow = slowly(&parts, &text[3..]).map(|length| length + 3);
            prop_assert_eq!(form.at(&text), slow);
        }

        #[test]
        fn any_text_is_a_form_or_says_why(text in ".{0,40}") {
            if let Ok(form) = text.parse::<Form>() {
                prop_assert!(form.longest() <= MOST);
                prop_assert!(form.begins().len() >= BEGINS);
            }
        }
    }
}
