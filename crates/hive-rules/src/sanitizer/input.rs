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
//! ([`Input::withheld`]) and gives the line without them as well ([`Input::absent`]).

use std::ops::Range;

use hive_core::handle::SecretRef;

use super::mask::{Finder, Held, Masked, Rewritten, Share, WORK, WORK_LEAST, Why};
use super::mask::{mask, mask_within, words_of};
use super::strings::{by_strings, whole};

/// The most secrets that the words in the place of a held text name.
const NAMED: usize = 8;

/// A line as it is passed on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Input {
    text: Vec<u8>,
    withheld: Vec<Withheld>,
}

/// A string that was withheld.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Withheld {
    /// The bytes of the words that stand for it, with their quotation marks.
    pub at: Range<usize>,
    /// The secrets that were found in it, each once.
    pub secrets: Vec<SecretRef>,
    /// Whether it can be left out: it is neither the name of a member nor the whole line.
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

    /// What was withheld, in the order of the text.
    pub fn withheld(&self) -> &[Withheld] {
        &self.withheld
    }

    /// The line with `null` in the place of each string that was withheld, as where the field was
    /// never there, or `None` where the line cannot do without one of them: it is the name of a
    /// member, or the whole line.
    pub fn absent(&self) -> Option<Vec<u8>> {
        let mut text = Vec::with_capacity(self.text.len());
        let mut copied = 0;
        for withheld in &self.withheld {
            if !withheld.leaves {
                return None;
            }
            text.extend(&self.text[copied..withheld.at.start]);
            text.extend(b"null");
            copied = withheld.at.end;
        }
        text.extend(&self.text[copied..]);
        Some(text)
    }
}

/// The line with each value that `finder` finds masked, or `None` where it is clean and stands as it
/// came.
pub fn input(line: &[u8], finder: &dyn Finder) -> Option<Input> {
    let held = match mask(line, finder) {
        Masked::Clean => return None,
        Masked::Rewritten(rewritten) => {
            return Some(Input {
                text: rewritten.text,
                withheld: Vec::new(),
            });
        }
        Masked::Held(held) => held,
    };
    let read = string_by_string(line, finder);
    Some(read.unwrap_or_else(|| {
        let mut text = quoted(&withheld(&held, finder)).into_bytes();
        let withheld = Withheld {
            at: 0..text.len(),
            secrets: held.found().to_vec(),
            leaves: false,
        };
        text.extend(&line[line.trim_ascii_end().len()..]);
        Input {
            text,
            withheld: vec![withheld],
        }
    }))
}

/// The line with each string and each scalar masked by itself, or `None` where it is no JSON or a
/// value stays in it. All of them together take half the work of one text of the length of the line,
/// so that what comes out can be searched as a whole.
fn string_by_string(line: &[u8], finder: &dyn Finder) -> Option<Input> {
    let most = (WORK / 2).saturating_mul(line.len().max(WORK_LEAST));
    let mut input = Input {
        text: Vec::with_capacity(line.len()),
        withheld: Vec::new(),
    };
    let mut copied = 0;
    for (token, masked) in by_strings(line, finder, most)? {
        let was = whole(line, &token);
        input.text.extend(&line[copied..was.start]);
        copied = was.end;
        let start = input.text.len();
        match masked {
            Masked::Clean => input.text.extend(&line[was]),
            Masked::Rewritten(part) => input.text.extend(part.text),
            Masked::Held(held) => {
                let words = quoted(&withheld(&held, finder));
                input.text.extend(words.as_bytes());
                let next = line[was.end..].trim_ascii_start().first();
                input.withheld.push(Withheld {
                    at: start..input.text.len(),
                    secrets: held.found().to_vec(),
                    leaves: token.scalar || next != Some(&b':'),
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
        left: &mut usize::MAX.clone(),
    };
    match mask_within(&input.text, finder, share) {
        Masked::Clean => Some(input),
        Masked::Rewritten(rewritten) => moved(input, rewritten),
        // Each string was read to its end by itself. Only the orders of the escapes of all of them
        // are too many, and what can be left is a value that takes the marks of JSON between two.
        Masked::Held(held) => {
            let read = held.why() == Why::Layers && finder.find(&input.text).is_empty();
            read.then_some(input)
        }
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
    Some(Input {
        text: rewritten.text,
        withheld,
    })
}

/// What stands for a text that is held: why, and the secrets that were found in it, unless their
/// names would hold a value themselves. It holds nothing else of the text, and no character that
/// JSON escapes.
fn withheld(held: &Held, finder: &dyn Finder) -> String {
    let why = match held.why() {
        Why::Layers => "withheld: too many layers of escapes to search it for secrets",
        Why::Size => "withheld: too large to search it for secrets",
        Why::Stays => "withheld: a secret stays in it",
    };
    let found: Vec<String> = held.found().iter().take(NAMED).map(words_of).collect();
    let named = format!("[{why}, and it holds {}]", found.join(" and "));
    if found.is_empty() || mask(named.as_bytes(), finder) != Masked::Clean {
        return format!("[{why}]");
    }
    named
}

/// The words as a string of JSON.
fn quoted(words: &str) -> String {
    format!("\"{words}\"")
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::mask::{LAYERS, Masked, WORK, mask};
    use super::super::tests::{Planted, handle};
    use super::{Input, input};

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
    fn absent(line: &str, finder: &Planted) -> Option<Value> {
        let text = given(line, finder).absent()?;
        Some(read(
            &String::from_utf8(text).unwrap_or_else(|why| panic!("{why}")),
        ))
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

    /// What was withheld is told by its place, and the line can be read as one that never held it.
    #[test]
    fn what_was_withheld_is_told_and_can_count_as_absent() {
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
            absent(&came.to_string(), &finder),
            Some(json!({ "cwd": null, "session_id": HANDLE, "message": [null, "a word"] }))
        );
        // One without a string that was withheld is what it is.
        let clean = json!({ "cwd": VALUE });
        assert!(given(&clean.to_string(), &finder).withheld().is_empty());
        assert_eq!(
            absent(&clean.to_string(), &finder),
            Some(json!({ "cwd": HANDLE }))
        );
        // Nothing can be left out of the name of a member, or of a line that gave way whole.
        let named = json!({ deep(): "a word" }).to_string();
        assert_eq!(absent(&named, &finder), None);
        assert_eq!(absent(&format!("a {} b", deep()), &finder), None);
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
}
