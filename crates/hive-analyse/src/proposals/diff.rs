//! A change of one file as a diff in the form of git, which a person reads and which applies to one
//! text alone.
//!
//! [`Diff`] is the diff as a value, its [`Display`](fmt::Display) the text that is shown, kept in
//! the log and read again by [`Diff::parse`]. It names the branch for which it was made and the
//! objects of git before and after it, so that whoever accepts it later can tell whether the file is
//! still the one that was shown. A hunk applies at its line and nowhere else: nothing is searched
//! for and no line may differ, so a diff gives exactly what it shows or gives nothing.
//!
//! [`Diff::reversed`] is the way back: applied to what the diff gave, it gives the file byte for
//! byte, the ends of its lines and a missing last one with it.

use std::fmt::{self, Write as _};

/// The lines that stay around a change, for whoever reads it.
const AROUND: usize = 3;

/// What stands below a line that has no end.
const NO_END: &str = "\\ No newline at end of file";

/// The line before the diff that names the branch.
const BRANCH: &str = "Branch: ";

/// The line before the diff that names the file before and after it, where no git does.
const HASHES: &str = "SHA-256: ";

/// What a line of a hunk does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sign {
    /// It stays.
    Stays,
    /// It goes.
    Goes,
    /// It comes.
    Comes,
}

impl Sign {
    fn sign(self) -> char {
        match self {
            Self::Stays => ' ',
            Self::Goes => '-',
            Self::Comes => '+',
        }
    }

    fn reversed(self) -> Self {
        match self {
            Self::Stays => Self::Stays,
            Self::Goes => Self::Comes,
            Self::Comes => Self::Goes,
        }
    }
}

/// Lines that change, with those around them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Hunk {
    /// The place of its first line in the old text, from 0.
    pub old: usize,
    /// The place of its first line in the new text, from 0.
    pub new: usize,
    /// Its lines, each with its end.
    pub lines: Vec<(Sign, String)>,
}

impl Hunk {
    /// How many of its lines have another sign than `without`.
    fn len(&self, without: Sign) -> usize {
        let lines = self.lines.iter();
        lines.filter(|(sign, _)| *sign != without).count()
    }
}

/// The objects of git before and after a change, by their full ids, and the mode of the file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Objects {
    /// The branch, as `refs/heads/main`.
    pub branch: String,
    /// The object of the file before.
    pub was: String,
    /// The object of the file after.
    pub is: String,
    /// The mode of the file, as `100644`.
    pub mode: String,
}

/// The SHA-256 of a whole file before and after a change, as hexadecimal digits.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Hashes {
    /// Of the file before.
    pub was: String,
    /// Of the file after.
    pub is: String,
}

/// A change of one file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Diff {
    /// The path of the file below the root of its repository.
    pub path: String,
    /// The objects of git, `None` for a file that lies in no repository.
    pub objects: Option<Objects>,
    /// The hashes of the file, `None` for one that git holds.
    pub hashes: Option<Hashes>,
    /// The hunks, in their order.
    pub hunks: Vec<Hunk>,
}

/// One change of a file: the lines that go and those that come for them, wherever they stand by now and
/// whatever stands around them.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Swap {
    /// The lines that go, each with its end.
    pub goes: Vec<String>,
    /// The lines that come.
    pub comes: Vec<String>,
}

/// Why a diff does not apply to a text: the line of the text, from 0, that is not the one that the
/// diff shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Misfit {
    /// The line.
    pub line: usize,
}

/// A replacement of some lines: those from `start` to `end`, from 0, give way to `with`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Replaced<'a> {
    /// The first line.
    pub start: usize,
    /// The line after the last.
    pub end: usize,
    /// What stands there afterwards, each line with its end.
    pub with: Vec<&'a str>,
}

impl Diff {
    /// The diff of a text whose lines are replaced. The replacements are ascending, and none
    /// touches another.
    pub fn of(path: &str, text: &str, replaced: &[Replaced<'_>]) -> Self {
        let old: Vec<&str> = text.split_inclusive('\n').collect();
        let mut all: Vec<(Sign, &str)> = Vec::new();
        let mut at = 0;
        for one in replaced {
            // What stands at both ends of the lines that go and of those that come has not changed.
            let goes = &old[one.start..one.end];
            let same = |pair: &(&&str, &&str)| pair.0 == pair.1;
            let head = goes.iter().zip(&one.with).take_while(same).count();
            let (goes, comes) = (&goes[head..], &one.with[head..]);
            let tail = goes.iter().rev().zip(comes.iter().rev());
            let tail = tail.take_while(same).count();
            let (goes, comes) = (&goes[..goes.len() - tail], &comes[..comes.len() - tail]);
            let start = one.start + head;
            all.extend(old[at..start].iter().map(|line| (Sign::Stays, *line)));
            all.extend(goes.iter().map(|line| (Sign::Goes, *line)));
            all.extend(comes.iter().map(|line| (Sign::Comes, *line)));
            at = start + goes.len();
        }
        all.extend(old[at..].iter().map(|line| (Sign::Stays, *line)));

        let mut near = vec![false; all.len()];
        for (at, (sign, _)) in all.iter().enumerate() {
            if *sign != Sign::Stays {
                let end = (at + AROUND + 1).min(all.len());
                near[at.saturating_sub(AROUND)..end].fill(true);
            }
        }
        let mut hunks: Vec<Hunk> = Vec::new();
        let (mut old, mut new) = (0, 0);
        for (at, (sign, line)) in all.iter().enumerate() {
            if near[at] {
                if at == 0 || !near[at - 1] {
                    hunks.push(Hunk {
                        old,
                        new,
                        lines: Vec::new(),
                    });
                }
                if let Some(hunk) = hunks.last_mut() {
                    hunk.lines.push((*sign, (*line).to_owned()));
                }
            }
            old += usize::from(*sign != Sign::Comes);
            new += usize::from(*sign != Sign::Goes);
        }
        Self {
            path: path.to_owned(),
            objects: None,
            hashes: None,
            hunks,
        }
    }

    /// The text that the diff makes of `text`, where every line that it shows stands at its place.
    pub fn apply(&self, text: &str) -> Result<String, Misfit> {
        let old: Vec<&str> = text.split_inclusive('\n').collect();
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        for hunk in &self.hunks {
            if hunk.old < at || hunk.old > old.len() {
                return Err(Misfit { line: hunk.old });
            }
            out.extend(old[at..hunk.old].iter().copied());
            at = hunk.old;
            for (sign, line) in &hunk.lines {
                if *sign != Sign::Comes {
                    if old.get(at) != Some(&line.as_str()) {
                        return Err(Misfit { line: at });
                    }
                    at += 1;
                }
                if *sign != Sign::Goes {
                    // A line behind one without an end would be a part of it.
                    if !out.is_empty() && !out.ends_with('\n') {
                        return Err(Misfit { line: at });
                    }
                    out.push_str(line);
                }
            }
        }
        if at < old.len() && !out.is_empty() && !out.ends_with('\n') {
            return Err(Misfit { line: at });
        }
        out.extend(old[at..].iter().copied());
        Ok(out)
    }

    /// The diff that takes this one back.
    #[must_use]
    pub fn reversed(&self) -> Self {
        let hunks = self.hunks.iter().map(|hunk| {
            let mut lines: Vec<(Sign, String)> = Vec::with_capacity(hunk.lines.len());
            // The lines that go stand before those that come, on the way back too.
            for part in hunk
                .lines
                .chunk_by(|one, two| (one.0 == Sign::Stays) == (two.0 == Sign::Stays))
            {
                for sign in [Sign::Stays, Sign::Comes, Sign::Goes] {
                    let of_sign = part.iter().filter(|(one, _)| *one == sign);
                    lines.extend(of_sign.map(|(_, line)| (sign.reversed(), line.clone())));
                }
            }
            Hunk {
                old: hunk.new,
                new: hunk.old,
                lines,
            }
        });
        Self {
            path: self.path.clone(),
            objects: self.objects.clone().map(|objects| Objects {
                was: objects.is,
                is: objects.was,
                ..objects
            }),
            hashes: self.hashes.clone().map(|hashes| Hashes {
                was: hashes.is,
                is: hashes.was,
            }),
            hunks: hunks.collect(),
        }
    }

    /// Whether the diff changes nothing.
    pub fn is_empty(&self) -> bool {
        self.hunks.is_empty()
    }

    /// The bytes that the file has more or less afterwards.
    pub fn grows(&self) -> i64 {
        let lines = self.hunks.iter().flat_map(|hunk| &hunk.lines);
        let bytes = lines.map(|(sign, line)| match sign {
            Sign::Stays => 0,
            Sign::Goes => -(line.len() as i64),
            Sign::Comes => line.len() as i64,
        });
        bytes.sum()
    }

    /// How many lines go and how many come.
    pub fn counts(&self) -> (usize, usize) {
        let signs = self.hunks.iter().flat_map(|hunk| &hunk.lines);
        let of = |sign: Sign| signs.clone().filter(|(one, _)| *one == sign).count();
        (of(Sign::Goes), of(Sign::Comes))
    }

    /// Its changes, each by itself.
    pub fn swaps(&self) -> Vec<Swap> {
        let hunks = self.hunks.iter();
        let runs = hunks.flat_map(|hunk| {
            let is_one = |one: &(Sign, String)| one.0 == Sign::Stays;
            hunk.lines
                .chunk_by(move |one, two| is_one(one) == is_one(two))
        });
        let of = |run: &[(Sign, String)], sign: Sign| -> Vec<String> {
            let lines = run.iter().filter(|(one, _)| *one == sign);
            lines.map(|(_, line)| line.clone()).collect()
        };
        runs.filter(|run| run[0].0 != Sign::Stays)
            .map(|run| Swap {
                goes: of(run, Sign::Goes),
                comes: of(run, Sign::Comes),
            })
            .collect()
    }

    /// The version of the file that it changes, by the object of git or the hash that it names.
    pub fn version(&self) -> Option<&str> {
        let object = self.objects.as_ref().map(|objects| &*objects.was);
        object.or(self.hashes.as_ref().map(|hashes| &*hashes.was))
    }

    /// The version of the file that it makes, named in the same way.
    pub fn makes(&self) -> Option<&str> {
        let object = self.objects.as_ref().map(|objects| &*objects.is);
        object.or(self.hashes.as_ref().map(|hashes| &*hashes.is))
    }

    /// The branch for which it was shown, as `HEAD` names it, and `None` for a file in no repository.
    pub fn branch(&self) -> Option<&str> {
        self.objects.as_ref().map(|objects| &*objects.branch)
    }

    /// The mode of the file for which it was shown, as `100644`, and `None` for a file in no repository.
    pub fn mode(&self) -> Option<&str> {
        self.objects.as_ref().map(|objects| &*objects.mode)
    }

    /// Reads a diff as its [`Display`](fmt::Display) writes it, and nothing else: `None` for any
    /// other text, a diff of git with more in it included, for a hunk that changes nothing or is not in
    /// its place, and for a path that is not plain ([`is_plain`]).
    pub fn parse(text: &str) -> Option<Self> {
        let mut lines = text.split_inclusive('\n').peekable();
        let branch = match lines.peek()?.strip_prefix(BRANCH) {
            Some(branch) => {
                lines.next();
                Some(branch.strip_suffix('\n')?.to_owned())
            }
            None => None,
        };
        let hashes = match lines.peek()?.strip_prefix(HASHES) {
            Some(hashes) => {
                lines.next();
                let (was, is) = hashes.strip_suffix('\n')?.split_once("..")?;
                Some(Hashes {
                    was: was.to_owned(),
                    is: is.to_owned(),
                })
            }
            None => None,
        };
        let first = lines.next()?.strip_suffix('\n')?;
        // `diff --git a/<path> b/<path>`: the two are alike.
        let paths = first.strip_prefix("diff --git a/")?;
        let path = paths.get(..paths.len().checked_sub(3)? / 2)?.to_owned();
        let objects = match branch {
            Some(branch) => {
                let index = lines.next()?.strip_suffix('\n')?.strip_prefix("index ")?;
                let (ids, mode) = index.split_once(' ')?;
                let (was, is) = ids.split_once("..")?;
                Some(Objects {
                    branch,
                    was: was.to_owned(),
                    is: is.to_owned(),
                    mode: mode.to_owned(),
                })
            }
            None => None,
        };
        lines.next()?;
        lines.next()?;
        let mut hunks = Vec::new();
        while let Some(head) = lines.next() {
            let head = head.strip_prefix("@@ -")?.strip_suffix(" @@\n")?;
            let (old, new) = head.split_once(" +")?;
            let range = |text: &str| -> Option<(usize, usize)> {
                let (start, count) = text.split_once(',')?;
                let (start, count): (usize, usize) = (start.parse().ok()?, count.parse().ok()?);
                // A side without a line is named by the line before it.
                Some((
                    if count == 0 {
                        start
                    } else {
                        start.checked_sub(1)?
                    },
                    count,
                ))
            };
            let ((old, mut goes), (new, mut comes)) = (range(old)?, range(new)?);
            let mut hunk = Hunk {
                old,
                new,
                lines: Vec::new(),
            };
            while goes > 0 || comes > 0 {
                let line = lines.next()?;
                let sign = match line.as_bytes().first()? {
                    b' ' => Sign::Stays,
                    b'-' => Sign::Goes,
                    b'+' => Sign::Comes,
                    _ => return None,
                };
                goes = goes.checked_sub(usize::from(sign != Sign::Comes))?;
                comes = comes.checked_sub(usize::from(sign != Sign::Goes))?;
                let mut line = line[1..].to_owned();
                if lines.next_if(|next| next.trim_end() == NO_END).is_some() {
                    line.pop();
                }
                hunk.lines.push((sign, line));
            }
            hunks.push(hunk);
        }
        let read = Self {
            path,
            objects,
            hashes,
            hunks,
        };
        (read.is_sound() && read.to_string() == text).then_some(read)
    }

    /// Whether the path is plain, and each hunk stands behind the one before it, changes something and
    /// has its new place where the hunks before it lead.
    fn is_sound(&self) -> bool {
        let (mut end, mut more, mut less) = (0, 0, 0);
        let hunks = self.hunks.iter().all(|hunk| {
            let (goes, comes) = (hunk.len(Sign::Comes), hunk.len(Sign::Goes));
            let changes = hunk.lines.iter().any(|(sign, _)| *sign != Sign::Stays);
            let sound = changes && hunk.old >= end && hunk.new + less == hunk.old + more;
            end = hunk.old + goes;
            more += comes;
            less += goes;
            sound
        });
        hunks && is_plain(&self.path)
    }
}

/// Whether a path is one below the root of a repository, as git writes it: relative, with `/` between
/// its names, none of them `.` or `..` or the folder of git, and without a sign that a diff or a
/// drive of Windows gives a meaning.
pub fn is_plain(path: &str) -> bool {
    let odd = |sign: char| sign.is_control() || matches!(sign, '"' | '\\' | ':');
    let mut names = path.split('/');
    let plain = |name: &str| !matches!(name, "" | "." | "..") && !name.eq_ignore_ascii_case(".git");
    names.all(plain) && !path.contains(odd)
}

impl fmt::Display for Diff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = &self.path;
        if let Some(objects) = &self.objects {
            writeln!(f, "{BRANCH}{}", objects.branch)?;
        }
        if let Some(hashes) = &self.hashes {
            writeln!(f, "{HASHES}{}..{}", hashes.was, hashes.is)?;
        }
        writeln!(f, "diff --git a/{path} b/{path}")?;
        if let Some(objects) = &self.objects {
            writeln!(f, "index {}..{} {}", objects.was, objects.is, objects.mode)?;
        }
        // As git writes it, so that a blank in the path does not end it.
        let end = if path.contains(' ') { "\t" } else { "" };
        writeln!(f, "--- a/{path}{end}\n+++ b/{path}{end}")?;
        for hunk in &self.hunks {
            let (goes, comes) = (hunk.len(Sign::Comes), hunk.len(Sign::Goes));
            let first = |at: usize, count: usize| if count == 0 { at } else { at + 1 };
            writeln!(
                f,
                "@@ -{},{goes} +{},{comes} @@",
                first(hunk.old, goes),
                first(hunk.new, comes)
            )?;
            for (sign, line) in &hunk.lines {
                f.write_char(sign.sign())?;
                f.write_str(line)?;
                if !line.ends_with('\n') {
                    writeln!(f, "\n{NO_END}")?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use hive_core::strategy::config;
    use proptest::prelude::*;

    use super::*;

    fn numbered(lines: usize) -> String {
        (1..=lines).map(|line| format!("{line}\n")).collect()
    }

    fn replaced<'a>(start: usize, end: usize, with: &'a str) -> Replaced<'a> {
        Replaced {
            start,
            end,
            with: with.split_inclusive('\n').collect(),
        }
    }

    /// A change is known by what goes and by what comes, so a path that was rejected does not stand for
    /// another path in the same line.
    #[test]
    fn a_swap_holds_the_lines_that_go_and_those_that_come() {
        let swaps =
            |with: &str| Diff::of("AGENTS.md", &numbered(20), &[replaced(8, 9, with)]).swaps();
        let one = Swap {
            goes: vec!["9\n".to_owned()],
            comes: vec!["nine\n".to_owned()],
        };
        assert_eq!(swaps("nine\n"), [one]);
        assert_ne!(swaps("nine\n"), swaps("neun\n"));
    }

    #[test]
    fn a_diff_reads_as_git_writes_it() {
        let text = numbered(20);
        let changes = [
            replaced(1, 2, ""),
            replaced(8, 9, "nine\nand\n"),
            replaced(18, 20, "19\ntwenty"),
        ];
        let mut diff = Diff::of("a b/AGENTS.md", &text, &changes);
        assert_eq!(
            diff.to_string(),
            "diff --git a/a b/AGENTS.md b/a b/AGENTS.md\n\
             --- a/a b/AGENTS.md\t\n+++ b/a b/AGENTS.md\t\n\
             @@ -1,12 +1,12 @@\n 1\n-2\n 3\n 4\n 5\n 6\n 7\n 8\n-9\n+nine\n+and\n 10\n 11\n 12\n\
             @@ -17,4 +17,4 @@\n 17\n 18\n 19\n-20\n+twenty\n\\ No newline at end of file\n"
        );
        assert_eq!(diff.grows(), -2 - 2 + 9 - 3 + 6);
        diff.objects = Some(Objects {
            branch: "refs/heads/main".into(),
            was: "1".repeat(40),
            is: "2".repeat(40),
            mode: "100644".into(),
        });
        let shown = diff.to_string();
        assert!(shown.starts_with("Branch: refs/heads/main\ndiff --git "));
        assert_eq!(Diff::parse(&shown).as_ref(), Some(&diff));
        let back = diff.reversed().objects.expect("the objects");
        assert_eq!((back.was, back.is), ("2".repeat(40), "1".repeat(40)));
    }

    #[test]
    fn a_hunk_out_of_place_or_a_path_that_leads_out_is_not_read() {
        let shown = |path: &str, hunks: &str| {
            let text = format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n{hunks}");
            Diff::parse(&text).is_some()
        };
        let hunk = "@@ -1,2 +1,1 @@\n a\n-b\n";
        assert!(shown("web/AGENTS.md", hunk));
        for path in [
            "../a.md",
            "/a.md",
            "C:/a.md",
            "a//b.md",
            ".git/config",
            "a/./b.md",
        ] {
            assert!(!shown(path, hunk), "{path}");
        }
        assert!(shown("a.md", &format!("{hunk}@@ -9,1 +8,2 @@\n c\n+d\n")));
        for other in [
            "@@ -1,2 +5,1 @@\n a\n-b\n",
            "@@ -1,1 +1,1 @@\n a\n",
            &format!("{hunk}@@ -9,1 +9,2 @@\n c\n+d\n"),
            &format!("{hunk}@@ -2,1 +1,2 @@\n b\n+d\n"),
        ] {
            assert!(!shown("a.md", other), "{other}");
        }
    }

    #[test]
    fn a_text_that_is_not_the_one_shown_is_refused() {
        let text = numbered(20);
        let diff = Diff::of("AGENTS.md", &text, &[replaced(9, 10, "ten\n")]);
        assert_eq!(diff.apply(&text), Ok(text.replace("10\n", "ten\n")));
        for (other, line) in [
            (text.replace("9\n10", "9 \n10"), 8),
            (text.replace("12\n", "12\r\n"), 11),
            (format!("0\n{text}"), 6),
            (numbered(9), 9),
            (numbered(3), 6),
            (String::new(), 6),
        ] {
            assert_eq!(diff.apply(&other), Err(Misfit { line }), "{other:?}");
        }
        assert!(
            diff.apply(&text.replace("20\n", "20\nmore\n")).is_ok(),
            "a line far from the hunk is not seen here: the ids of the objects hold it"
        );
        let joined = Diff::of("AGENTS.md", "a", &[replaced(1, 1, "b\n")]);
        assert_eq!(joined.apply("a"), Err(Misfit { line: 1 }));
    }

    #[test]
    fn another_text_is_no_diff() {
        let diff = Diff::of("AGENTS.md", "a\nb\n", &[replaced(0, 1, "")]);
        let shown = diff.to_string();
        assert_eq!(Diff::parse(&shown), Some(diff));
        for text in [
            String::new(),
            format!("{shown}more\n"),
            shown.replace("-1,2", "-1,3"),
            shown.replace("-1,2", "-0,2"),
            shown.replace("b/AGENTS.md", "b/CLAUDE.md"),
            shown.replace("@@ -", "@@ "),
            shown.trim_end().to_owned(),
        ] {
            assert_eq!(Diff::parse(&text), None, "{text:?}");
        }
    }

    /// A text of lines with either end, the last with or without one, and replacements in it.
    fn changed() -> impl Strategy<Value = (String, Vec<(usize, usize, String)>)> {
        let line = || prop_oneof!["[ab-]{0,2}\n", "[ab+]{0,2}\r\n", Just("\\ x\n".to_owned())];
        let text = (proptest::collection::vec(line(), 0..24), any::<bool>());
        let text = text.prop_map(|(lines, whole)| {
            let mut text = lines.concat();
            if !whole {
                text.truncate(text.trim_end_matches(['\r', '\n']).len());
            }
            text
        });
        let change = (
            0usize..5,
            0usize..4,
            proptest::collection::vec(line(), 0..4),
        );
        (text, proptest::collection::vec(change, 0..5)).prop_map(|(text, changes)| {
            let lines = text.split_inclusive('\n').count();
            let ended = text.is_empty() || text.ends_with('\n');
            let mut at = 0;
            let mut out = Vec::new();
            for (skip, goes, comes) in changes {
                let (start, end) = (at + skip, at + skip + goes);
                // Behind a line without an end nothing can come.
                if end > lines || (start == lines && !ended) {
                    break;
                }
                out.push((start, end, comes.concat()));
                at = end + 1;
            }
            (text, out)
        })
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn a_diff_and_its_way_back_give_the_file_back_byte_for_byte((text, changes) in changed()) {
            let changes: Vec<Replaced<'_>> =
                changes.iter().map(|(start, end, with)| replaced(*start, *end, with)).collect();
            let mut expected = String::new();
            let lines: Vec<&str> = text.split_inclusive('\n').collect();
            let mut at = 0;
            for one in &changes {
                expected.extend(lines[at..one.start].iter().copied());
                expected.extend(one.with.iter().copied());
                at = one.end;
            }
            expected.extend(lines[at..].iter().copied());

            let diff = Diff::of("AGENTS.md", &text, &changes);
            let after = diff.apply(&text).expect("the diff applies to its text");
            prop_assert_eq!(&after, &expected);
            prop_assert_eq!(diff.grows(), after.len() as i64 - text.len() as i64);
            prop_assert_eq!(diff.reversed().apply(&after).expect("the way back applies"), text);
            prop_assert_eq!(diff.reversed().reversed(), diff.clone());
            prop_assert_eq!(Diff::parse(&diff.to_string()), Some(diff));
        }
    }
}
