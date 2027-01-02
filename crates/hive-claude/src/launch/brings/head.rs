//! The head of a skill, a command or an agent: the lines of YAML between two lines of three dashes.
//!
//! It is read member by member, and each alone, so that none can hide what another one sets: a member begins at
//! the margin with a plain name and a colon, and the lines behind it that do not are its own. One of [`CALM`]
//! that stands on one line is passed over, whatever its words are: a description is often no YAML, and the
//! harness reads it all the same. Any other has to be read by the reader of YAML, whole and alone. A head in
//! another form is not understood ([`Head::Unclear`]), and the print holds the whole file then. So are one whose
//! fences do not stand alone on their lines, and one with a sign that ends a line for some readers alone.

use serde_json::{Map, Value};

use super::is_calm;

/// The members of a head that start nothing and allow nothing.
pub(super) const CALM: &str = "agent argument-hint arguments author autoCompactWindow background category color compatibility context description disable-model-invocation \
    disallowed-tools disallowedTools effort initialPrompt isolation license maxTurns memory metadata model name omitClaudeMd \
    paths shell skills tags tools user-invocable version when_to_use";

/// The line before and after a head.
const FENCE: &str = "---";

/// What the head of a text says.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Head {
    /// The text has no head, or one that brings nothing.
    Nothing,
    /// The head is not understood.
    Unclear,
    /// The text of the head, and as an object its members that are none of [`CALM`].
    Of(String, Value),
}

/// A text with its head, as the lines stand.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Parts<'a> {
    /// The text has no head.
    Bare(&'a str),
    /// The head is not understood.
    Unclear,
    /// The lines of the head, each member of it by its name with its own lines, and the text behind it.
    Whole {
        head: Vec<&'a str>,
        members: Vec<(&'a str, String)>,
        text: &'a str,
    },
}

/// Reads the head of a text.
pub(super) fn read(bytes: &[u8]) -> Head {
    match parts(bytes) {
        Parts::Bare(_) => Head::Nothing,
        Parts::Unclear => Head::Unclear,
        Parts::Whole { head, members, .. } => acting(&head, members),
    }
}

/// Takes the head of a text apart, and reads no value of it.
pub(crate) fn parts(bytes: &[u8]) -> Parts<'_> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Parts::Unclear;
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let blank = |sign: char| sign.is_whitespace() || sign.is_control() || sign == '\u{feff}';
    if !text.trim_start_matches(blank).starts_with(FENCE) {
        return Parts::Bare(text);
    }
    let is_fence = |line: &str| line.trim_end_matches([' ', '\t', '\r']) == FENCE;
    let mut lines = text.split('\n');
    let first = lines.next().unwrap_or_default();
    if !is_fence(first) {
        return Parts::Unclear;
    }
    let mut behind = first.len() + 1;
    let mut head = Vec::new();
    while let Some(line) = lines.next() {
        behind += line.len() + 1;
        if is_fence(line) {
            // A reader that wants a line between the two takes the text up to the next one for the head.
            let is_longer = head.is_empty() && lines.any(is_fence);
            return match members(&head).filter(|_| !is_longer) {
                Some(members) => Parts::Whole {
                    head,
                    members,
                    text: text.get(behind..).unwrap_or_default(),
                },
                None => Parts::Unclear,
            };
        }
        let line = line.strip_suffix('\r').unwrap_or(line);
        let odd = |sign: char| {
            (sign.is_control() && sign != '\t')
                || ['\u{2028}', '\u{2029}', '\u{feff}'].contains(&sign)
        };
        if line.contains(odd) {
            return Parts::Unclear;
        }
        head.push(line);
    }
    Parts::Unclear
}

/// The members of a head of these lines, each with its own, or `None` where a line is that of none.
fn members<'a>(head: &[&'a str]) -> Option<Vec<(&'a str, String)>> {
    let mut texts: Vec<(&str, String)> = Vec::new();
    for line in head {
        let is_of_the_last = line.is_empty() || line.starts_with([' ', '-', '#']);
        match (texts.last_mut(), name_of(line)) {
            (Some((_, text)), _) if is_of_the_last => {
                text.push('\n');
                text.push_str(line);
            }
            (None, _) if line.is_empty() || line.starts_with('#') => {}
            (_, Some(name)) => texts.push((name, (*line).to_owned())),
            (_, None) => return None,
        }
    }
    Some(texts)
}

/// The value of the member `name` with these lines, or `None` where the reader of YAML does not take it.
pub(crate) fn value(name: &str, text: &str) -> Option<Value> {
    let mut options = serde_saphyr::Options::default();
    options.duplicate_keys = serde_saphyr::DuplicateKeyPolicy::Error;
    options.merge_keys = serde_saphyr::MergeKeyPolicy::Error;
    options.reject_unsupported_tags = true;
    let one = serde_saphyr::from_str_with_options::<Map<String, Value>>(text, options);
    one.ok()?.remove(name)
}

/// What a head of these lines and these members sets beside [`CALM`].
fn acting(head: &[&str], texts: Vec<(&str, String)>) -> Head {
    let mut members = Map::new();
    for (name, text) in texts {
        let is_calm = is_calm(CALM, name);
        if is_calm && !text.trim_end().contains('\n') {
            continue;
        }
        let Some(value) = value(name, &text) else {
            return Head::Unclear;
        };
        if !is_calm && members.insert(name.to_owned(), value).is_some() {
            return Head::Unclear;
        }
    }
    if members.is_empty() {
        return Head::Nothing;
    }
    Head::Of(head.join("\n"), Value::Object(members))
}

/// The name of the member that begins with this line.
fn name_of(line: &str) -> Option<&str> {
    let (name, rest) = line.split_once(':')?;
    let is_plain = |sign: char| sign.is_ascii_alphanumeric() || ['-', '_'].contains(&sign);
    let begins = !name.is_empty() && name.chars().all(is_plain);
    (begins && (rest.is_empty() || rest.starts_with([' ', '\t']))).then_some(name)
}

/// The rules of a list of tools, which is a text with commas or blanks between them, or a list of such. `None`
/// where its brackets do not close, so that nobody can say where a rule ends.
pub(crate) fn rules(value: &Value) -> Option<Vec<String>> {
    let Value::Array(items) = value else {
        return rules_of(value.as_str()?);
    };
    let rules = items.iter().map(rules).collect::<Option<Vec<_>>>()?;
    Some(rules.concat())
}

fn rules_of(text: &str) -> Option<Vec<String>> {
    let (mut rules, mut depth) = (vec![String::new()], 0_u32);
    for sign in text.chars() {
        match sign {
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            _ => {}
        }
        if depth == 0 && (sign == ',' || sign.is_whitespace()) {
            rules.push(String::new());
        } else {
            rules.last_mut()?.push(sign);
        }
    }
    rules.retain(|rule| !rule.is_empty());
    (depth == 0).then_some(rules)
}
