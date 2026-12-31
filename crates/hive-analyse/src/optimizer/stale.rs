//! A reference to something that is gone: a path, a command, a flag or a function that an
//! instruction file names and its repository holds no more.
//!
//! What a file names is read from its spans of code, from the targets of its links and, for
//! commands, from its blocks of code. The repository answers through a seam ([`Repository`]), and it
//! has to show that the thing is gone, not only that it is missing:
//!
//! | Reference | Is gone where |
//! |---|---|
//! | a path | the history of the repository held it, and nothing of that name stands now |
//! | a command, as `just lint` or `npm run lint` | the history of the one file that lists such commands listed it, and the file does not now |
//! | a function, as `load_all()` | the history held the word, and no file but the instruction files holds it now |
//!
//! A flag of a script is not looked at: what reads it often stands in another file, or it is meant for
//! another program that the script starts.
//!
//! An item that forbids something, by a word of [`FORBIDS`], is no stale reference either: such a line
//! often records why the thing went. Nor is a path in an item that has something written there
//! ([`MAKES`]).
//!
//! A sentence that says itself that a thing is gone, by a word of [`SAYS_SO`], is history and no
//! stale reference. Where a file was renamed and
//! still stands under a new name, the evidence names it.
//!
//! No path that a file names is asked of the file system here, and none that leaves the repository
//! is asked for at all: a path that is absolute, holds a `..`, a `:` or a sign of a pattern is no
//! reference.

use std::collections::BTreeSet;

use hive_core::id::ExternalId;

use super::text::{Item, Sort};
use super::{Evidence, Fault, Kind, Layer, Opening, Owner, Place};

/// A file that was renamed, by one unbroken chain of renames.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Renamed {
    /// Its whole path, below the root, before.
    pub from: String,
    /// The path that it has now.
    pub to: String,
}

/// Whether a repository holds a thing.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Stands {
    /// It holds it.
    Here,
    /// It held it, and holds it no more.
    Gone {
        /// The commit that took it away.
        commit: String,
        /// Where the file is now, where it was renamed.
        renamed: Option<Renamed>,
    },
    /// Nothing shows that it ever held it, it lies elsewhere, or it could not be asked.
    Unknown,
}

/// What lists the commands of a repository.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Runner {
    /// A `justfile`: its recipes.
    Just,
    /// A `Makefile`: its targets.
    Make,
    /// A `package.json`: its scripts.
    Npm,
}

/// What a repository holds: the seam to git.
pub trait Repository {
    /// Whether a file or a folder of this path stands, below the root, below `folder`, or at the
    /// end of a longer path. `path` is relative, with `/` between its names.
    fn path(&self, folder: &str, path: &str) -> Stands;

    /// Whether the file of a runner lists a command. Where the repository has two files of a runner, or
    /// the file takes in others, the name may stand elsewhere, so nothing is known of it.
    fn command(&self, runner: Runner, name: &str) -> Stands;

    /// Whether a word stands in a file that is no instruction file.
    fn word(&self, word: &str) -> Stands;

    /// Its first commit, by which it is told from the other repositories of its project, `None` where
    /// nobody can say ([`super::git::Git::first_commit`]).
    fn first_commit(&self) -> Option<ExternalId>;
}

/// What an instruction file names.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Reference {
    /// A path.
    Path(String),
    /// A command of a runner.
    Command(Runner, String),
    /// A function.
    Function(String),
}

/// A reference to something that is gone, and what shows it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Gone {
    /// What the file names.
    pub reference: Reference,
    /// The commit that took it away.
    pub commit: String,
    /// Where the file is now, where it was renamed.
    pub renamed: Option<Renamed>,
}

/// The words by which a sentence says itself that a thing is gone.
pub const SAYS_SO: &[&str] = &[
    "deleted",
    "dropped",
    "former",
    "formerly",
    "gone",
    "previously",
    "removed",
    "renamed",
    "replaced",
    "retired",
];

/// The words by which an item forbids something.
pub const FORBIDS: &[&str] = &[
    "avoid", "cannot", "can't", "don't", "except", "instead", "never", "no", "none", "not",
    "nothing", "unless", "without",
];

/// The words by which an item has something written, so that a path in it may well not stand yet.
pub const MAKES: &[&str] = &[
    "build",
    "builds",
    "built",
    "create",
    "creates",
    "generate",
    "generated",
    "generates",
    "output",
    "save",
    "saves",
    "write",
    "writes",
    "written",
];

/// The endings by which a name without a folder is the name of a file.
const FILES: &[&str] = &[
    "bash", "c", "cjs", "cpp", "cs", "css", "csv", "go", "h", "html", "java", "js", "json",
    "jsonl", "kt", "lock", "md", "mjs", "php", "proto", "ps1", "py", "rb", "rs", "sh", "sql",
    "swift", "toml", "ts", "tsx", "txt", "vue", "xml", "yaml", "yml",
];

/// The references of the projects' layers to things that are gone.
pub(super) fn find(opening: &Opening<'_>) -> Vec<Fault> {
    let mut found = Vec::new();
    for (at, layer) in opening.layers.iter().enumerate() {
        let Owner::Project(project) = layer.owner else {
            continue;
        };
        let of = (project, layer.repository.clone());
        let Some(repository) = opening.repositories.get(&of) else {
            continue;
        };
        for (lines, reference) in references(layer) {
            if let Some(gone) = gone(layer, *repository, reference) {
                found.push(Fault {
                    kind: Kind::Stale,
                    owner: layer.owner,
                    place: Some(Place::new(at, lines)),
                    evidence: Evidence::Gone(gone),
                });
            }
        }
    }
    found
}

/// What the repository says of a reference, `None` where it stands or nothing shows that it is gone.
fn gone(layer: &Layer, repository: &dyn Repository, reference: Reference) -> Option<Gone> {
    let folder = layer.path.rsplit_once('/').map_or("", |(folder, _)| folder);
    let stands = match &reference {
        Reference::Path(path) => repository.path(folder, path),
        Reference::Command(runner, name) => repository.command(*runner, name),
        Reference::Function(name) => repository.word(name),
    };
    match stands {
        Stands::Gone { commit, renamed } => Some(Gone {
            reference,
            commit,
            renamed,
        }),
        Stands::Here | Stands::Unknown => None,
    }
}

/// Every reference of a layer with the lines of the item or of the block of code in which it stands,
/// each once for its lines.
fn references(layer: &Layer) -> Vec<(std::ops::Range<usize>, Reference)> {
    let mut found = Vec::new();
    for item in layer.text.items() {
        let words = layer.text.words(item);
        // A name in code is no word of the sentence: `src/never.rs` forbids nothing.
        let prose: Vec<&str> = words.split('`').step_by(2).collect();
        let prose = prose.join(" ");
        if says_so(&prose) {
            continue;
        }
        let mut here = names(layer, item);
        if has_one(&prose, MAKES) {
            here.retain(|one| !matches!(one, Reference::Path(_)));
        }
        found.extend(here.into_iter().map(|one| (item.lines.clone(), one)));
    }
    for (at, line) in layer.text.lines().iter().enumerate() {
        let shown = layer.text.line(at).trim();
        if line.sort != Sort::Code || shown.starts_with(['`', '~', '#']) {
            continue;
        }
        let mut here = BTreeSet::new();
        command(shown.strip_prefix("$ ").unwrap_or(shown), &mut here);
        // A path in a block of code may be made by the lines around it.
        here.retain(|one| !matches!(one, Reference::Path(_)));
        found.extend(here.into_iter().map(|one| (at..at + 1, one)));
    }
    found
}

/// What an item names, whether it stands or not.
pub fn names(layer: &Layer, item: &Item) -> BTreeSet<Reference> {
    let words = layer.text.words(item);
    let mut found = BTreeSet::new();
    for span in spans(&words) {
        read(span, &mut found);
    }
    found.extend(targets(&words).filter_map(path));
    found
}

/// Whether an item says itself that what it names is gone, or forbids it.
fn says_so(words: &str) -> bool {
    let lower = words.to_lowercase();
    lower.contains("no longer")
        || lower.contains("used to ")
        || has_one(words, SAYS_SO)
        || has_one(words, FORBIDS)
}

/// Whether a text holds one of some words, whatever the case of its letters.
pub(crate) fn has_one(words: &str, known: &[&str]) -> bool {
    let lower = words.replace('\u{2019}', "'").to_lowercase();
    let mut single = lower.split(|sign: char| !sign.is_alphanumeric() && sign != '\'');
    single.any(|word| known.contains(&word))
}

/// The spans of code of a text in one line.
fn spans(words: &str) -> impl Iterator<Item = &str> {
    // A text with an odd number of signs has one that opens nothing, so its last part is no span.
    let parts = words.split('`').count();
    let parts = words.split('`').take(parts - 1).skip(1).step_by(2);
    parts.map(str::trim).filter(|span| !span.is_empty())
}

/// The targets of the links of a text.
fn targets(words: &str) -> impl Iterator<Item = &str> {
    words.split("](").skip(1).filter_map(|rest| {
        let target = rest.split_once(')')?.0;
        target.split_whitespace().next()
    })
}

/// Reads one span of code.
fn read(span: &str, found: &mut BTreeSet<Reference>) {
    if span.contains(char::is_whitespace) {
        command(span, found);
    } else if let Some(name) = function(span) {
        found.insert(Reference::Function(name));
    } else {
        found.extend(path(span));
    }
}

/// The name of the function that a span calls, as `store::load_all()` calls `load_all`. A short name
/// stands in too many places.
fn function(span: &str) -> Option<String> {
    let (name, _) = span.strip_suffix(')')?.split_once('(')?;
    let name = name.rsplit([':', '.', '#']).next()?;
    let first = name.chars().next()?;
    let is_name = !first.is_ascii_digit()
        && name.len() >= 5
        && name
            .chars()
            .all(|sign| sign.is_ascii_alphanumeric() || sign == '_');
    is_name.then(|| name.to_owned())
}

/// A path that a word names, below the repository.
fn path(word: &str) -> Option<Reference> {
    let word = word.split('#').next()?;
    // The line behind the name of a file, as in `src/cart.rs:120`.
    let word = match word.rsplit_once(':') {
        Some((path, line)) if line.bytes().all(|byte| byte.is_ascii_digit()) => path,
        _ => word,
    };
    let word = word.trim_start_matches("./").trim_end_matches('/');
    let plain = |name: &str| {
        !name.is_empty()
            && name.bytes().any(|byte| byte != b'.')
            && name
                .chars()
                .all(|sign| sign.is_alphanumeric() || matches!(sign, '.' | '-' | '_' | '+' | '@'))
    };
    if word.starts_with('@') || !word.split('/').all(plain) {
        return None;
    }
    let is_file = word.rsplit_once('.').is_some_and(|(name, ending)| {
        !name.is_empty() && FILES.contains(&ending.to_ascii_lowercase().as_str())
    });
    (is_file || word.contains('/')).then(|| Reference::Path(word.to_owned()))
}

/// Reads a command: the name that it gives a runner, or the script that it starts.
fn command(line: &str, found: &mut BTreeSet<Reference>) {
    // Only the first of several: the others may stand in a pipe or behind a condition.
    let line = line.split([';', '|', '&', '>', '#']).next().unwrap_or(line);
    let words: Vec<&str> = line.split_whitespace().collect();
    let name = |word: &&&str| -> bool {
        let mut signs = word.chars();
        signs.next().is_some_and(char::is_alphanumeric)
            && signs.all(|sign| sign.is_alphanumeric() || matches!(sign, '-' | '_' | ':'))
    };
    // The name stands right behind the runner. Behind a flag it may be the value of the flag.
    let known = match words.as_slice() {
        ["just", rest @ ..] => rest.first().filter(name).map(|name| (Runner::Just, name)),
        ["make", rest @ ..] => rest.first().filter(name).map(|name| (Runner::Make, name)),
        ["npm" | "pnpm", "run", rest @ ..] => {
            rest.first().filter(name).map(|name| (Runner::Npm, name))
        }
        _ => None,
    };
    if let Some((runner, name)) = known {
        found.insert(Reference::Command(runner, (*name).to_owned()));
        return;
    }
    // The script itself, or what runs one with it.
    let at = match words.first() {
        Some(&("bash" | "deno" | "node" | "pwsh" | "python" | "python3" | "ruby" | "sh")) => 1,
        _ => 0,
    };
    found.extend(words.get(at).and_then(|word| path(word)));
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::super::LayerSort;
    use super::super::tests::{id, layer};
    use super::*;

    /// A repository that a test makes up: what it lost, each with its new path, and the rest is
    /// unknown.
    #[derive(Default)]
    struct Made(BTreeMap<&'static str, Option<&'static str>>);

    impl Made {
        fn stands(&self, name: &str) -> Stands {
            let gone = |now: &Option<&str>| Stands::Gone {
                commit: "3f9a0c1".into(),
                renamed: now.map(|now| Renamed {
                    from: name.into(),
                    to: now.into(),
                }),
            };
            self.0.get(name).map_or(Stands::Unknown, gone)
        }
    }

    impl Repository for Made {
        fn path(&self, _: &str, path: &str) -> Stands {
            self.stands(path)
        }
        fn command(&self, _: Runner, name: &str) -> Stands {
            self.stands(name)
        }
        fn word(&self, word: &str) -> Stands {
            self.stands(word)
        }
        fn first_commit(&self) -> Option<ExternalId> {
            None
        }
    }

    fn found(repository: &Made, text: &str) -> Vec<(usize, Gone)> {
        let layers = [layer(Owner::Project(id(1)), text)];
        let repository: &dyn Repository = repository;
        let found = find(&Opening {
            layers: &layers,
            repositories: BTreeMap::from([((id(1), None), repository)]),
            ..Opening::default()
        });
        let read = found.into_iter().map(|fault| {
            let Evidence::Gone(gone) = fault.evidence else {
                panic!("{:?}", fault.evidence);
            };
            (fault.place.expect("a place").first, gone)
        });
        read.collect()
    }

    fn names(text: &str) -> Vec<Reference> {
        let layer = layer(Owner::Project(id(1)), text);
        references(&layer).into_iter().map(|(_, one)| one).collect()
    }

    fn a_path(path: &str) -> Reference {
        Reference::Path(path.into())
    }

    #[test]
    fn what_a_line_names_is_read_from_its_code_and_its_links() {
        assert_eq!(
            names(
                "See `src/cart.rs:120`, `./docs/`, [the page](docs/cart.md#top \"Cart\") and `cart.rs`."
            ),
            [
                a_path("cart.rs"),
                a_path("docs/cart.md"),
                a_path("src/cart.rs"),
            ],
            "a name with no folder and no ending of a file may be any word"
        );
        let command = |runner, name: &str| Reference::Command(runner, name.into());
        assert_eq!(
            names("Run `just lint` first."),
            [command(Runner::Just, "lint")]
        );
        assert_eq!(names("Run `make all`."), [command(Runner::Make, "all")]);
        assert_eq!(
            names("Run `pnpm run test:unit -- --watch`."),
            [command(Runner::Npm, "test:unit")]
        );
        assert_eq!(
            names("Run `node tools/pack.mjs --dry-run --out=x -v | tee log`."),
            [a_path("tools/pack.mjs")]
        );
        assert_eq!(
            names("Call `store::load_all()` and `Cart.refresh(now)`."),
            [
                Reference::Function("load_all".into()),
                Reference::Function("refresh".into())
            ]
        );
        assert_eq!(
            names("Then:\n\n```sh\n$ just lint\n# just old\nsrc/gone.sh\n```\n"),
            [command(Runner::Just, "lint")]
        );
    }

    #[test]
    fn what_may_lie_elsewhere_or_is_a_pattern_is_no_reference() {
        for text in [
            "Read `/etc/hosts` and `../other/file.rs` and `C:/x/y.rs`.",
            "Read `//share/x/y.rs` and `~/notes.md` and `$HOME/x.md`.",
            "Any `src/*.rs`, `src/<name>.rs`, `src/{a,b}.rs`.",
            "See [it](https://example.com/a.md) and `https://example.com/a.md`.",
            "Say `and` or `v1.2` or `@scope/name` or `run()`.",
            "Run `just` or `just --list` or `just <name>` or `make -j 4`.",
            "Run `npm test` or `cargo test --all` or `yarn run eslint`.",
            "One sign ` and src/cart.rs behind it.",
        ] {
            assert_eq!(names(text), [], "{text}");
        }
    }

    #[test]
    fn a_reference_is_stale_where_the_repository_shows_that_it_is_gone() {
        let made = Made(BTreeMap::from([
            ("src/old.rs", Some("src/new.rs")),
            ("fmt", None),
            ("load_all", None),
        ]));
        let gone = |reference, now: Option<&str>| Gone {
            reference,
            commit: "3f9a0c1".into(),
            renamed: now.map(|now| Renamed {
                from: "src/old.rs".into(),
                to: now.into(),
            }),
        };
        let text = "- `src/old.rs` and `src/never.rs`\n- `just fmt` after `just lint`\n\
                    - `load_all()` and `never_seen()`\n";
        assert_eq!(
            found(&made, text),
            [
                (0, gone(a_path("src/old.rs"), Some("src/new.rs"))),
                (
                    1,
                    gone(Reference::Command(Runner::Just, "fmt".into()), None)
                ),
                (2, gone(Reference::Function("load_all".into()), None)),
            ]
        );
    }

    #[test]
    fn a_sentence_that_says_so_itself_or_forbids_the_thing_is_no_stale_reference() {
        let made = Made(BTreeMap::from([("src/old.rs", None), ("load_all", None)]));
        for text in [
            "`src/old.rs` was removed.",
            "Hive no longer reads `src/old.rs`.",
            "We used to keep it in `src/old.rs`.",
            "Renamed: `src/old.rs`",
            "Never commit `src/old.rs`.",
            "Don’t read `src/old.rs`.",
            "Do not call `load_all()`.",
            "Write what you will do into `src/old.rs` first.",
        ] {
            assert_eq!(found(&made, text), [], "{text}");
        }
        assert_eq!(found(&made, "Read `src/old.rs`.").len(), 1);
        assert_eq!(found(&made, "Write it with `load_all()`.").len(), 1);
    }

    #[test]
    fn only_a_project_with_a_repository_is_asked() {
        let made = Made(BTreeMap::from([("src/old.rs", None)]));
        let mut layers = [
            layer(Owner::Person, "Read `src/old.rs`."),
            layer(Owner::Project(id(2)), "Read `src/old.rs`."),
        ];
        layers[1].sort = LayerSort::Memory;
        let repository: &dyn Repository = &made;
        let found = find(&Opening {
            layers: &layers,
            repositories: BTreeMap::from([((id(1), None), repository)]),
            ..Opening::default()
        });
        assert_eq!(found, []);
    }
}
