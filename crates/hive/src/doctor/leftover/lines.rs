//! On which line of a settings file a value stands, so that the person finds the one entry that is
//! meant. The JSON reader of the build keeps no places, so the text is walked once more, and once for
//! all its values.

use std::collections::BTreeMap;

/// A step from a value of JSON to one that it holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step<'a> {
    /// The member of an object. Of several with one name the last counts, as for the reader.
    Key(&'a str),
    /// The item of a list, from 0 on.
    At(usize),
}

/// The steps to a handler, which stands deeper than all else that is looked for.
const DEEPEST: usize = 5;

/// The line, from 1 on, on which a value begins, with those of the values that it holds.
pub struct Lines {
    line: usize,
    keys: BTreeMap<String, Lines>,
    items: Vec<Lines>,
}

impl Lines {
    /// The lines of `text`, which is JSON that was read.
    pub fn of(text: &str) -> Option<Self> {
        let mut walk = Walk {
            text,
            at: 0,
            line: 1,
            counted: 0,
        };
        walk.reads(DEEPEST)
    }

    /// The line of the value at `path`. `None` where nothing stands there.
    pub fn at(&self, path: &[Step<'_>]) -> Option<usize> {
        let end = path.iter().try_fold(self, |lines, step| match step {
            Step::Key(key) => lines.keys.get(*key),
            Step::At(at) => lines.items.get(*at),
        });
        end.map(|lines| lines.line)
    }
}

/// A place in a text of JSON.
struct Walk<'a> {
    text: &'a str,
    at: usize,
    /// The line of the byte `counted`.
    line: usize,
    counted: usize,
}

impl Walk<'_> {
    /// The byte at the next sign that is no space.
    fn next(&mut self) -> Option<u8> {
        let rest = self.text.get(self.at..)?;
        self.at += rest.len() - rest.trim_start_matches([' ', '\t', '\r', '\n']).len();
        self.text.as_bytes().get(self.at).copied()
    }

    /// Reads the lines of the value that begins here, and of what it holds, `deep` steps down.
    fn reads(&mut self, deep: usize) -> Option<Lines> {
        let open = self.next()?;
        self.line += self.text.get(self.counted..self.at)?.matches('\n').count();
        self.counted = self.at;
        let mut lines = Lines {
            line: self.line,
            keys: BTreeMap::new(),
            items: Vec::new(),
        };
        if deep == 0 || !matches!(open, b'{' | b'[') {
            self.passes()?;
            return Some(lines);
        }
        self.at += 1;
        loop {
            match self.next()? {
                b'}' | b']' => {
                    self.at += 1;
                    return Some(lines);
                }
                b',' => self.at += 1,
                _ if open == b'{' => {
                    let from = self.at;
                    self.passes()?;
                    let key = serde_json::from_str(self.text.get(from..self.at)?).ok()?;
                    (self.next()? == b':').then(|| self.at += 1)?;
                    let held = self.reads(deep - 1)?;
                    lines.keys.insert(key, held);
                }
                _ => lines.items.push(self.reads(deep - 1)?),
            }
        }
    }

    /// Passes over the value that begins here.
    fn passes(&mut self) -> Option<()> {
        self.next()?;
        let bytes = self.text.as_bytes();
        let mut depth = 0_usize;
        loop {
            match *bytes.get(self.at)? {
                b'"' => {
                    self.at += 1;
                    while *bytes.get(self.at)? != b'"' {
                        self.at += if bytes[self.at] == b'\\' { 2 } else { 1 };
                    }
                    self.at += 1;
                }
                b'{' | b'[' => {
                    depth += 1;
                    self.at += 1;
                }
                b'}' | b']' => {
                    depth = depth.checked_sub(1)?;
                    self.at += 1;
                }
                _ if depth > 0 => self.at += 1,
                _ => {
                    while bytes
                        .get(self.at)
                        .is_some_and(|byte| byte.is_ascii_alphanumeric() || b"+-.".contains(byte))
                    {
                        self.at += 1;
                    }
                }
            }
            if depth == 0 {
                return Some(());
            }
        }
    }
}
