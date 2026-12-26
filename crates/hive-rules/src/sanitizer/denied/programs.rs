//! The programs that show what a file holds, in one table: what each is told beside its files, and with
//! which options it shows nothing of them.
//!
//! A program that is missed, or that is refused though it shows nothing, is a row here and a row of the tests.
//! An option that no row names takes no word, and what stands behind its `=` counts as a file.

/// A program that shows what the files among its words hold.
pub(super) struct Shows {
    /// Its names, in small letters. A command of `git` or of `hive` is named with it: `git show`.
    pub(super) names: &'static [&'static str],
    /// How its options are written.
    writes: Writes,
    /// Whether its first word says what it looks for or does, and names no file: `grep .env README.md`.
    told: bool,
    /// The words that can stand before that one: `yq eval .env values.yaml`.
    before: &'static [&'static str],
    /// The options whose word says it in the place of the first word: `grep -e .env README.md`.
    tells: &'static [&'static str],
    /// The options whose word names a file, or files by a sign for any.
    files: &'static [&'static str],
    /// The options that take a word which names no file, or one that is left out.
    takes: &'static [&'static str],
    /// The options that take a name and a word behind it. The word is a file where `files` has the option.
    pairs: &'static [&'static str],
    /// The options with which it shows nothing of a file.
    hides: &'static [&'static str],
    /// The options with which it shows it all the same.
    shows: &'static [&'static str],
    /// Whether it shows nothing without one of those.
    asks: bool,
}

/// How the options of a program are written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Writes {
    /// `-n`, `-nA3`, `--include=x`, `--include x`.
    Letters,
    /// As a command of PowerShell has them: `-Path x`, `-path:x`, `-pat x`.
    Names,
    /// `/n`, `/c:x`.
    Slashes,
}

/// A program each word of which is a file, unless it is an option.
const PLAIN: Shows = Shows {
    names: &[],
    writes: Writes::Letters,
    told: false,
    before: &[],
    tells: &[],
    files: &[],
    takes: &[],
    pairs: &[],
    hides: &[],
    shows: &[],
    asks: false,
};

pub(super) const SHOWS: &[Shows] = &[
    Shows {
        names: &[
            "base32", "base64", "bat", "batcat", "cat", "column", "comm", "cut", "expand", "fmt",
            "fold", "head", "hexdump", "less", "more", "nano", "nl", "nvim", "od", "paste", "pr",
            "rev", "sdiff", "strings", "tac", "tail", "tr", "type", "uniq", "vi", "view", "vim",
            "vimdiff", "wdiff", "xargs", "xxd", "zcat",
        ],
        ..PLAIN
    },
    Shows {
        names: &["sort"],
        takes: &["-S", "-T", "-k", "-o", "-t", "--output"],
        hides: &["-C", "-c", "-o", "--check", "--output"],
        ..PLAIN
    },
    Shows {
        names: &["grep", "egrep", "fgrep", "zgrep"],
        told: true,
        tells: &["-e", "--regexp", "-f", "--file"],
        files: &["-f", "--file", "--include"],
        takes: &[
            "-A",
            "-B",
            "-C",
            "-D",
            "-d",
            "-m",
            "--after-context",
            "--before-context",
            "--binary-files",
            "--context",
            "--devices",
            "--directories",
            "--exclude",
            "--exclude-dir",
            "--exclude-from",
            "--group-separator",
            "--label",
            "--max-count",
        ],
        hides: &[
            "-L",
            "-c",
            "-l",
            "-q",
            "--count",
            "--files-with-matches",
            "--files-without-match",
            "--quiet",
            "--silent",
        ],
        ..PLAIN
    },
    Shows {
        names: &["rg"],
        told: true,
        tells: &["-e", "--regexp", "-f", "--file"],
        files: &["-f", "--file", "-g", "--glob", "--iglob"],
        takes: &[
            "-A",
            "-B",
            "-C",
            "-E",
            "-M",
            "-T",
            "-d",
            "-j",
            "-m",
            "-r",
            "-t",
            "--after-context",
            "--before-context",
            "--color",
            "--colors",
            "--context",
            "--context-separator",
            "--encoding",
            "--engine",
            "--ignore-file",
            "--max-columns",
            "--max-count",
            "--max-depth",
            "--max-filesize",
            "--replace",
            "--sort",
            "--sortr",
            "--threads",
            "--type",
            "--type-add",
            "--type-not",
        ],
        hides: &[
            "-c",
            "-l",
            "-q",
            "--count",
            "--count-matches",
            "--files",
            "--files-with-matches",
            "--files-without-match",
            "--quiet",
        ],
        ..PLAIN
    },
    Shows {
        names: &["ack", "ag"],
        told: true,
        tells: &["--match"],
        takes: &[
            "-A",
            "-B",
            "-C",
            "-m",
            "--after",
            "--before",
            "--context",
            "--depth",
            "--ignore",
            "--ignore-dir",
            "--max-count",
            "--type",
        ],
        hides: &[
            "-L",
            "-c",
            "-g",
            "-l",
            "--count",
            "--files-with-matches",
            "--files-without-matches",
        ],
        ..PLAIN
    },
    Shows {
        names: &["findstr"],
        writes: Writes::Slashes,
        told: true,
        tells: &["/c", "/g"],
        files: &["/g"],
        hides: &["/m"],
        ..PLAIN
    },
    Shows {
        names: &["select-string", "sls"],
        writes: Writes::Names,
        told: true,
        tells: &["-pattern"],
        files: &["-path", "-literalpath", "-include"],
        takes: &[
            "-context",
            "-culture",
            "-encoding",
            "-exclude",
            "-inputobject",
        ],
        hides: &["-quiet"],
        ..PLAIN
    },
    Shows {
        names: &["get-content", "gc", "import-csv", "ipcsv"],
        writes: Writes::Names,
        files: &["-path", "-literalpath", "-include", "-filter"],
        takes: &[
            "-delimiter",
            "-encoding",
            "-exclude",
            "-first",
            "-head",
            "-header",
            "-last",
            "-readcount",
            "-stream",
            "-tail",
            "-totalcount",
        ],
        ..PLAIN
    },
    Shows {
        names: &["sed", "gsed"],
        told: true,
        tells: &["-e", "--expression", "-f", "--file"],
        files: &["-f", "--file"],
        takes: &["-l", "--line-length"],
        hides: &["-i", "--in-place"],
        ..PLAIN
    },
    Shows {
        names: &["awk", "gawk", "mawk", "nawk"],
        told: true,
        tells: &["-e", "--source", "-f", "--file"],
        files: &["-f", "--file"],
        takes: &["-F", "-v", "--assign", "--field-separator"],
        ..PLAIN
    },
    Shows {
        names: &["jq"],
        told: true,
        tells: &["-f", "--from-file"],
        files: &["-f", "--from-file", "--rawfile", "--slurpfile"],
        takes: &["-L", "--indent", "--library-path"],
        pairs: &["--arg", "--argjson", "--rawfile", "--slurpfile"],
        ..PLAIN
    },
    Shows {
        names: &["yq"],
        told: true,
        before: &["e", "ea", "eval", "eval-all"],
        tells: &["--expression", "--from-file"],
        files: &["--from-file", "--rawfile", "--slurpfile"],
        takes: &[
            "-I",
            "-f",
            "-o",
            "-p",
            "--front-matter",
            "--indent",
            "--input-format",
            "--output-format",
        ],
        pairs: &["--arg", "--argjson", "--rawfile", "--slurpfile"],
        hides: &["-i", "--in-place", "--inplace"],
        ..PLAIN
    },
    Shows {
        names: &["diff"],
        takes: &["-I", "-x", "--exclude", "--label"],
        hides: &["-q", "--brief"],
        ..PLAIN
    },
    Shows {
        names: &["cmp"],
        shows: &["-b", "-l", "--print-bytes", "--verbose"],
        asks: true,
        ..PLAIN
    },
    Shows {
        names: &["git annotate", "git blame"],
        ..PLAIN
    },
    Shows {
        names: &["git cat-file"],
        hides: &["-e", "-s", "-t"],
        ..PLAIN
    },
    Shows {
        names: &["git diff", "git show"],
        takes: &["-G", "-O", "-S"],
        hides: &[
            "--dirstat",
            "--name-only",
            "--name-status",
            "--numstat",
            "--quiet",
            "--shortstat",
            "--stat",
            "--summary",
        ],
        shows: &[
            "-U",
            "-p",
            "-u",
            "--patch",
            "--patch-with-stat",
            "--unified",
        ],
        ..PLAIN
    },
    // It masks the values of the vault and the known forms, and no other password.
    Shows {
        names: &["hive sanitize"],
        hides: &["--check"],
        ..PLAIN
    },
    Shows {
        names: &["git log"],
        takes: &[
            "-G",
            "-S",
            "-n",
            "--author",
            "--format",
            "--grep",
            "--max-count",
            "--since",
            "--until",
        ],
        shows: &[
            "-G",
            "-L",
            "-S",
            "-U",
            "-p",
            "-u",
            "--patch",
            "--patch-with-stat",
            "--unified",
        ],
        asks: true,
        ..PLAIN
    },
    Shows {
        names: &["git grep"],
        told: true,
        tells: &["-e", "-f"],
        files: &["-f"],
        takes: &[
            "-A",
            "-B",
            "-C",
            "-m",
            "--after-context",
            "--before-context",
            "--context",
            "--max-count",
            "--max-depth",
            "--threads",
        ],
        hides: &[
            "-L",
            "-c",
            "-l",
            "-q",
            "--count",
            "--files-with-matches",
            "--files-without-match",
            "--name-only",
            "--quiet",
        ],
        ..PLAIN
    },
];

/// The options of `git` before its command that take the next word: `git -C app show main:.env`.
const OF_GIT: [&str; 6] = [
    "-C",
    "-c",
    "--config-env",
    "--git-dir",
    "--namespace",
    "--work-tree",
];

/// What the words of a program are.
#[derive(Default)]
struct Read<'w> {
    /// The words of the options that name a file.
    files: Vec<&'w str>,
    /// The words that are no option, with none of those that an option takes.
    others: Vec<&'w str>,
    /// Whether an option said what the program looks for.
    tells: bool,
    hides: bool,
    shows: bool,
}

/// The words of `program` that name the files which it shows, or `None` where it shows none, also not the
/// one that it is given behind `<`.
pub(super) fn shown<'w>(program: &str, words: &[&'w str]) -> Option<Vec<&'w str>> {
    let row = |name: &str| SHOWS.iter().find(|row| row.names.contains(&name));
    if ["git", "hive"].contains(&program) {
        let (command, words) = command_of(words)?;
        let row = row(&format!("{program} {command}"))?;
        // A file of a commit is shown whole, whatever the options say of the commit: `git show --stat main:.env`.
        let of_a_commit = || {
            let mut words = row.read(words).others;
            words.retain(|word| word.contains(':'));
            (command == "show" && !words.is_empty()).then_some(words)
        };
        return row.shown(words).or_else(of_a_commit);
    }
    row(program)?.shown(words)
}

/// Whether `program` is one that shows what it reads where it is given nothing else.
pub(super) fn shows_what_it_reads(program: &str) -> bool {
    SHOWS.iter().any(|row| row.names.contains(&program))
}

/// The command among the words of `git` or of `hive`, and the words behind it.
fn command_of<'a, 'w>(words: &'a [&'w str]) -> Option<(&'w str, &'a [&'w str])> {
    let mut at = 0;
    while let Some(word) = words.get(at) {
        if !word.starts_with('-') {
            return Some((word, &words[at + 1..]));
        }
        at += 1 + usize::from(OF_GIT.contains(word));
    }
    None
}

impl Shows {
    /// Those of `words` that name a file which is shown, or `None` where nothing of one is.
    fn shown<'w>(&self, words: &[&'w str]) -> Option<Vec<&'w str>> {
        let read = self.read(words);
        if !read.shows && (self.asks || read.hides) {
            return None;
        }
        let mut others = read.others.as_slice();
        if self.told {
            if let [first, _, ..] = others
                && self.before.contains(first)
            {
                others = &others[1..];
            }
            if !read.tells {
                others = others.get(1..).unwrap_or_default();
            }
        }
        let mut files = read.files;
        files.extend(others);
        Some(files)
    }

    fn read<'w>(&self, words: &[&'w str]) -> Read<'w> {
        let mut read = Read::default();
        let mut words = words.iter().copied();
        while let Some(word) = words.next() {
            if word == "--" && self.writes == Writes::Letters {
                read.others.extend(words);
                break;
            }
            match self.writes {
                Writes::Letters if word.starts_with("--") => {
                    let (name, value) = parted(word, '=');
                    self.takes_in(name, value, &mut words, &mut read);
                }
                Writes::Letters if word.len() > 1 && word.starts_with('-') => {
                    self.letters(word, &mut words, &mut read);
                }
                Writes::Names if word.len() > 1 && word.starts_with('-') => {
                    let (name, value) = parted(word, ':');
                    let name = name.to_lowercase();
                    let names = [self.files, self.tells, self.takes, self.hides];
                    let named = names.into_iter().flatten().copied();
                    // Any beginning of the name of an option stands for it.
                    let whole = named.into_iter().find(|whole| whole.starts_with(&name));
                    self.takes_in(whole.unwrap_or(&name), value, &mut words, &mut read);
                }
                Writes::Slashes if is_after_a_slash(word) => {
                    let (name, value) = parted(word.trim_start_matches('/'), ':');
                    // Of several letters the last one takes the word: `/sinc:x`.
                    let name = name.to_lowercase();
                    let last = name.char_indices().next_back().map_or(0, |(at, _)| at);
                    for (at, letter) in name.char_indices() {
                        let value = value.filter(|_| at == last);
                        self.takes_in(
                            &format!("/{letter}"),
                            value,
                            &mut std::iter::empty(),
                            &mut read,
                        );
                    }
                }
                Writes::Letters | Writes::Names | Writes::Slashes => read.others.push(word),
            }
        }
        read
    }

    /// Reads a word of letters, each an option, of which the first that takes a word takes the rest of it.
    fn letters<'w>(
        &self,
        word: &'w str,
        words: &mut dyn Iterator<Item = &'w str>,
        read: &mut Read<'w>,
    ) {
        for (at, letter) in word.char_indices().skip(1) {
            let name = format!("-{letter}");
            let name = name.as_str();
            let rest = &word[at + letter.len_utf8()..];
            let takes = [self.files, self.tells, self.takes];
            if takes.iter().any(|options| options.contains(&name)) {
                return self.takes_in(
                    name,
                    Some(rest).filter(|rest| !rest.is_empty()),
                    words,
                    read,
                );
            }
            self.takes_in(name, None, &mut std::iter::empty(), read);
            if let Some(value) = rest.strip_prefix('=') {
                read.files.push(value);
                return;
            }
        }
    }

    /// Takes in the option `name` with its word, which is `value` or the next of `words`.
    fn takes_in<'w>(
        &self,
        name: &str,
        value: Option<&'w str>,
        words: &mut dyn Iterator<Item = &'w str>,
        read: &mut Read<'w>,
    ) {
        read.hides |= self.hides.contains(&name);
        read.shows |= self.shows.contains(&name);
        let tells = self.tells.contains(&name);
        read.tells |= tells;
        let is_file = self.files.contains(&name);
        if self.pairs.contains(&name) {
            words.next();
            read.files.extend(words.next().filter(|_| is_file));
        } else if is_file {
            read.files.extend(value.or_else(|| words.next()));
        } else if tells || self.takes.contains(&name) {
            if value.is_none() {
                words.next();
            }
        } else {
            read.files.extend(value);
        }
    }
}

/// The name of an option and what stands behind `sign` in its word.
fn parted(word: &str, sign: char) -> (&str, Option<&str>) {
    word.split_once(sign)
        .map_or((word, None), |(name, value)| (name, Some(value)))
}

/// Whether `word` is an option behind a slash, and no path: `/s`, `//s`, `/c:x`.
fn is_after_a_slash(word: &str) -> bool {
    let letters = word.trim_start_matches('/');
    let (name, _) = parted(letters, ':');
    letters.len() < word.len()
        && !name.is_empty()
        && name.chars().all(|letter| letter.is_ascii_alphabetic())
}
