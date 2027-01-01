//! What code proposes for the faults that the optimizer found, which is little.
//!
//! A fault is told with its lines, what shows it and what to look at. A change of the file is another
//! matter: a line that looks needless may be the exception that somebody wrote down after an incident,
//! and no code can tell. So a change is proposed in two cases alone, in which nothing is lost whatever
//! the line means:
//!
//! | Fault | Proposed |
//! |---|---|
//! | a path to a file that git says was renamed | the new path, in the form in which the old one stood |
//! | an item that stands twice in a row in one list of one file | the second goes |
//!
//! - **A path** has to be the whole old path of the file, below the root of the repository or below the
//!   folder of the instruction file. One that is only the end of it may have meant another file. The
//!   new one is written in the same way, so a link still leads to the file from where it stands. The item
//!   has to be plainly an instruction, with this one path in it: one short sentence that
//!   begins with a word such as *read* or *see*, right behind which the path stands, and behind the path
//!   stands nothing, *first*, what the file is for, or what somebody does before or when it is due, as
//!   *before you change* or *when adding*. Anything else may
//!   tell of the rename, or of an old state in which the old path is right, in words that no list holds,
//!   so it is told and left to the person.
//! - **An item** has to stand right below its twin in the same list, with blank lines between the two at
//!   the most. One that stands between them may be the label of what follows, or a step after which the
//!   first is due again, and no code can tell. Behind the copy the list goes on or ends, so that nothing
//!   hangs on it. In a numbered list the order says something, so a step that comes back is no copy. And it
//!   has to be sure that the two are no lines of code, so nothing goes in a file that is not plain.
//!
//! Nothing else is proposed: no line goes for a date, a counter, a path or a command that is gone, or a
//! rule that another file has.
//!
//! One proposal changes one file, with a few changes. What is left waits for the next pass, so that an
//! effect can be seen in between. Two changes that touch or overlap are not in one proposal, so that the
//! person can judge each by itself.

use std::collections::BTreeMap;

use super::draft::{Draft, Edit};
use super::kept::Known;
use super::rails::CHANGES_MOST;
use crate::optimizer::stale::{Reference, Renamed, has_one};
use crate::optimizer::text::{Item, Sort, Text};
use crate::optimizer::{Evidence, Fault, Opening, Owner, Place};

/// The words with which an instruction begins that points at a file.
const POINTS: &[&str] = &[
    "add", "change", "check", "consult", "edit", "extend", "follow", "keep", "load", "look",
    "open", "put", "read", "see", "start", "study", "update", "use", "write",
];

/// The words by which such an instruction may be about another state of the file.
const OF_ANOTHER_TIME: &[&str] = &[
    "branch",
    "branches",
    "commit",
    "commits",
    "former",
    "histories",
    "history",
    "legacy",
    "moved",
    "old",
    "rather",
    "release",
    "releases",
    "repo",
    "repos",
    "repositories",
    "repository",
    "since",
    "stood",
    "tag",
    "tags",
    "until",
    "version",
    "versions",
    "was",
    "were",
];

/// What may stand between the first word of such an instruction and its path.
const TOWARDS: &[&str] = &["at", "file", "in", "into", "the", "through", "to"];

/// The words that do not stand behind the path, where the sentence goes on: they may say where or when
/// the old path is right. Three of them end as a word for something that one does, and are none.
const NOT_BEHIND: &[&str] = &[
    "archive", "archives", "before", "being", "evening", "fork", "forks", "in", "main", "morning",
    "on", "previous", "project", "projects", "shim", "split", "spring",
];

/// The first words of an instruction that is about the file itself and not about what stands in it, so
/// that what it is for may be a reason to have the old path as well.
const HAS_IT: &[&str] = &["add", "keep"];

/// A draft with the faults behind it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Planned {
    /// The layer that it changes, by its place among those of the opening block.
    pub layer: usize,
    /// The change.
    pub draft: Draft,
    /// The faults that it mends, by their places in the list that was given.
    pub faults: Vec<usize>,
}

/// The proposals for the faults of an opening block, one for each file at the most, in the order of
/// its layers.
pub fn plan(opening: &Opening<'_>, faults: &[Fault]) -> Vec<Planned> {
    plan_without(opening, faults, &Known::default())
}

/// The same without the changes that are known, in whose place the next ones come.
pub fn plan_without(opening: &Opening<'_>, faults: &[Fault], known: &Known) -> Vec<Planned> {
    // For each layer its changes, each with the faults that ask for it.
    let mut wanted: BTreeMap<usize, BTreeMap<Edit, Vec<usize>>> = BTreeMap::new();
    for (at, fault) in faults.iter().enumerate() {
        if let Some((layer, edit)) = remedy(opening, fault) {
            let edits = wanted.entry(layer).or_default();
            edits.entry(edit).or_default().push(at);
        }
    }
    let mut planned = Vec::new();
    for (at, edits) in wanted {
        let layer = &opening.layers[at];
        let project = match layer.owner {
            Owner::Project(project) => Some(project),
            Owner::Person | Owner::Node(_) => None,
        };
        // The person's own file is one, so no other repository can have it.
        let repository = project.and_then(|project| {
            let of = (project, layer.repository.clone());
            opening.repositories.get(&of)?.first_commit()
        });
        let is_known = |edit: &Edit| {
            let alone = Draft::new(layer, std::slice::from_ref(edit));
            alone.is_ok_and(|draft| known.has(project, repository.as_ref(), draft.diff()))
        };
        let mut taken: Vec<Edit> = Vec::new();
        let mut behind: Vec<usize> = Vec::new();
        let mut best = None;
        for (edit, faults) in edits {
            if taken.len() == CHANGES_MOST {
                break;
            }
            if is_known(&edit) {
                continue;
            }
            // One that a rail refuses, as where it touches the one before it, is left out alone.
            taken.push(edit);
            if let Ok(draft) = Draft::new(layer, &taken) {
                behind.extend(faults);
                best = Some(draft);
            } else {
                taken.pop();
            }
        }
        if let Some(draft) = best {
            behind.sort_unstable();
            planned.push(Planned {
                layer: at,
                draft,
                faults: behind,
            });
        }
    }
    planned
}

/// The change that mends a fault, with the layer that it changes.
fn remedy(opening: &Opening<'_>, fault: &Fault) -> Option<(usize, Edit)> {
    let place = fault.place.as_ref()?;
    let layer = &opening.layers[place.layer];
    let edit = match &fault.evidence {
        Evidence::Gone(gone) => {
            let (Reference::Path(path), Some(renamed)) = (&gone.reference, &gone.renamed) else {
                return None;
            };
            let folder = layer.path.rsplit_once('/').map_or("", |(folder, _)| folder);
            let item = item_at(&layer.text, place.first)?;
            let was = layer.text.slice(place.lines());
            // A person writes down in a comment why the line is as it is.
            if was.contains("<!--") || !only_points(&layer.text.words(item), path) {
                return None;
            }
            let with = anew(was, path, folder, renamed);
            (with != was).then(|| Edit {
                start: place.lines().start,
                end: place.lines().end,
                with,
            })?
        }
        Evidence::Same { other } => {
            let same_file = other.layer == place.layer;
            let is_copy = same_file && is_second(&layer.text, other, place);
            is_copy.then(|| Edit::removes(place.lines()))?
        }
        _ => return None,
    };
    Some((place.layer, edit))
}

/// The item whose first line this is.
fn item_at(text: &Text, line: usize) -> Option<&Item> {
    text.items().iter().find(|item| item.lines.start == line)
}

/// Whether an item is plainly an instruction that points at one file, so that it means the same with
/// the new path. It begins with one of [`POINTS`], names the path once in code and once as the target of a
/// link at the most, by itself or with a line of the file, and is words and nothing else beside that: with
/// no other sign in it, it is one sentence with no other path, no aside and no list. The path stands right
/// behind the first word, and behind it nothing or what [`goes_on`] takes. No number is beside it, which may
/// be a commit, a version or a year.
fn only_points(words: &str, path: &str) -> bool {
    let is_the_path = |said: &str| {
        let behind = said.trim_start_matches("./").strip_prefix(path);
        behind.is_some_and(|behind| behind.is_empty() || behind.starts_with([':', '#']))
    };
    // The same words with a zero sign for each place of the path, without the words of a link.
    let mut around = String::new();
    let (mut prose, mut in_code, mut linked) = (String::new(), 0, 0);
    for (at, part) in words.split('`').enumerate() {
        if at % 2 == 1 {
            if !is_the_path(part) {
                return false;
            }
            in_code += 1;
            prose.push(' ');
            around.push('\0');
            continue;
        }
        let mut rest = part;
        while let Some((before, behind)) = rest.split_once("](") {
            let Some((target, behind)) = behind.split_once(')') else {
                return false;
            };
            if !is_the_path(target) {
                return false;
            }
            linked += 1;
            prose.push_str(before);
            around.push_str(before);
            let Some(open) = around.rfind('[') else {
                return false;
            };
            around.truncate(open);
            around.push('\0');
            rest = behind;
        }
        prose.push_str(rest);
        around.push_str(rest);
    }
    // A sign of code that opens nothing leaves an even number of parts.
    let is_open = words.split('`').count().is_multiple_of(2);
    if is_open || in_code > 1 || linked > 1 || in_code + linked == 0 {
        return false;
    }
    let prose = prose.trim().trim_end_matches(['.', '!']);
    let is_plain =
        |sign: char| sign.is_alphanumeric() || matches!(sign, ' ' | '\'' | '-' | '*' | '_' | '[');
    let around = around
        .trim()
        .trim_end_matches(['.', '!'])
        .to_ascii_lowercase();
    let around = around.split('\0').map(|words| {
        let words = words.split_whitespace();
        let words = words.map(|word| word.trim_matches(['*', '_']));
        words.filter(|word| !word.is_empty()).collect()
    });
    let around: Vec<Vec<&str>> = around.collect();
    let [head, between @ .., behind] = around.as_slice() else {
        return false;
    };
    let points = head.split_first().is_some_and(|(first, towards)| {
        POINTS.contains(first) && towards.iter().all(|word| TOWARDS.contains(word))
    });
    let is_one = between.iter().all(|words| matches!(words[..], [] | ["or"]));
    let behind = behind.strip_prefix(&["first"]).unwrap_or(behind);
    let has_it = head.first().is_some_and(|first| HAS_IT.contains(first));
    points
        && is_one
        && (behind.is_empty() || !has_it && goes_on(behind))
        && prose.chars().all(is_plain)
        && !prose.contains(" - ")
        && !prose.contains(char::is_numeric)
        && !has_one(prose, OF_ANOTHER_TIME)
}

/// Whether a sentence may go on so behind the path: with what the file is for, or with what somebody does
/// when it is due. Anything else may say where or when the old path is right, in words that no list holds.
fn goes_on(behind: &[&str]) -> bool {
    let (begins, rest) = match behind {
        ["for", rest @ ..] => (true, rest),
        ["before" | "when", does, rest @ ..] if *does == "you" => (true, rest),
        ["before" | "when", rest @ ..] => {
            let does = rest.first();
            (does.is_some_and(|does| does.ends_with("ing")), rest)
        }
        _ => (false, behind),
    };
    begins && !rest.iter().any(|word| NOT_BEHIND.contains(word))
}

/// Whether an item is the copy of an earlier one in the same list, so that no word is lost and none
/// changes its meaning where it goes.
fn is_second(text: &Text, first: &Place, second: &Place) -> bool {
    let (Some(one), Some(two)) = (item_at(text, first.first), item_at(text, second.first)) else {
        return false;
    };
    let lines = text.lines();
    let bullet = |item: &Item| match lines[item.lines.start].sort {
        Sort::Listed(deep) => {
            let line = text.line(item.lines.start).trim_start();
            (!line.starts_with(|sign: char| sign.is_ascii_digit())).then_some(deep)
        }
        _ => None,
    };
    let (Some(deep), Some(other_deep)) = (bullet(one), bullet(two)) else {
        return false;
    };
    let has_comment = |item: &Item| text.slice(item.lines.clone()).contains("<!--");
    if deep != other_deep || one.leads || two.leads || has_comment(one) || has_comment(two) {
        return false;
    }
    if one.lines.end > two.lines.start {
        return false;
    }
    // What holds for the second holds for the first right above it.
    if !text.is_plain() || !is_listed(text, two) {
        return false;
    }
    // Behind the second the list goes on or ends. Anything else there would hang on another item.
    let next = (two.lines.end..lines.len()).find(|at| lines[*at].sort != Sort::Blank);
    let is_free = next.is_none_or(|at| match lines[at].sort {
        Sort::Heading(_) => true,
        Sort::Listed(at_deep) => at_deep <= deep,
        _ => false,
    });
    is_free && (one.lines.end..two.lines.start).all(|at| lines[at].sort == Sort::Blank)
}

/// Whether an item is one of a list, and no line of a block of code that is told by its blanks alone:
/// fewer than four stand before it, or the item above it, with nothing in between, is one of a list and
/// not much further out.
fn is_listed(text: &Text, item: &Item) -> bool {
    let mut at = item.lines.start;
    loop {
        let Sort::Listed(deep) = text.lines()[at].sort else {
            return false;
        };
        if deep < 4 {
            return true;
        }
        let above = text.items().iter().rfind(|one| one.lines.start < at);
        let Some(above) = above else {
            return false;
        };
        let Sort::Listed(above_deep) = text.lines()[above.lines.start].sort else {
            return false;
        };
        let mut between = text.lines()[above.lines.end..at].iter();
        // Its own text begins two blanks behind its mark at the least, and code four behind that.
        if deep >= above_deep + 6 || !between.all(|line| line.sort == Sort::Blank) {
            return false;
        }
        at = above.lines.start;
    }
}

/// A text with the new path of a file in the place of the old one, wherever that stands whole and
/// names this file, below the root or below `folder`.
fn anew(text: &str, path: &str, folder: &str, renamed: &Renamed) -> String {
    let in_path =
        |sign: char| sign.is_alphanumeric() || matches!(sign, '/' | '.' | '-' | '_' | '+' | '@');
    if !renamed.to.chars().all(in_path) {
        return text.to_owned();
    }
    let relative = (below(folder, path) == renamed.from).then(|| from_folder(folder, &renamed.to));
    let absolute = (path == renamed.from).then(|| renamed.to.clone());
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    while let Some(at) = text[from..].find(path).map(|at| from + at) {
        let end = at + path.len();
        let before = text[..at].trim_end_matches("./");
        let mut behind = text[end..].chars();
        // The full stop of a sentence is no part of a path.
        let goes_on = match behind.next() {
            Some('.') => behind.next().is_some_and(in_path),
            next => next.is_some_and(in_path),
        };
        let whole = !before.ends_with(in_path) && !goes_on;
        // A link, and a path with a dot in front, begin at the folder of the file.
        let is_dotted = before.len() < at;
        let now = if is_dotted || before.ends_with("](") {
            relative.as_ref()
        } else {
            absolute.as_ref().or(relative.as_ref())
        };
        out.push_str(&text[from..at]);
        match now.filter(|_| whole) {
            Some(now) => {
                if is_dotted && now.starts_with("../") {
                    out.truncate(out.trim_end_matches("./").len());
                }
                out.push_str(now);
            }
            None => out.push_str(path),
        }
        from = end;
    }
    out.push_str(&text[from..]);
    out
}

/// A path below a folder.
fn below(folder: &str, path: &str) -> String {
    if folder.is_empty() {
        path.to_owned()
    } else {
        format!("{folder}/{path}")
    }
}

/// The way from a folder to a file.
fn from_folder(folder: &str, to: &str) -> String {
    let mut up: Vec<&str> = folder.split('/').filter(|name| !name.is_empty()).collect();
    let mut down: Vec<&str> = to.split('/').collect();
    while down.len() > 1 && up.first() == down.first() {
        up.remove(0);
        down.remove(0);
    }
    "../".repeat(up.len()) + &down.join("/")
}

#[cfg(test)]
mod tests {
    use hive_core::id::ExternalId;
    use hive_core::spine::Project;

    use super::*;
    use crate::optimizer::stale::{Repository, Runner, Stands};
    use crate::optimizer::tests::{id, layer, project};
    use crate::optimizer::{Layer, Owner, find};

    /// A repository that renamed one file and lost what begins with `old`.
    struct Lost(&'static str, &'static str);

    impl Repository for Lost {
        fn first_commit(&self) -> Option<ExternalId> {
            None
        }
        fn path(&self, folder: &str, path: &str) -> Stands {
            let gone = |renamed| Stands::Gone {
                commit: "3f9a0c1".into(),
                renamed,
            };
            if self.0 == path
                || self.0 == below(folder, path)
                || self.0.ends_with(&format!("/{path}"))
            {
                return gone(Some(Renamed {
                    from: self.0.into(),
                    to: self.1.into(),
                }));
            }
            if path.contains("old") {
                gone(None)
            } else {
                Stands::Here
            }
        }
        fn command(&self, _: Runner, name: &str) -> Stands {
            self.path("", name)
        }
        fn word(&self, word: &str) -> Stands {
            self.path("", word)
        }
    }

    /// Each file that a proposal changes, by its owner, with its text afterwards, and how many faults
    /// were found in all.
    fn proposed(
        layers: &[Layer],
        projects: &[Project],
        lost: Lost,
    ) -> (Vec<(Owner, String)>, usize) {
        let lost: &dyn Repository = &lost;
        let opening = Opening {
            layers,
            projects,
            repositories: projects.iter().map(|one| ((one.id, None), lost)).collect(),
            ..Opening::default()
        };
        let faults = find(&opening);
        let planned = plan(&opening, &faults).into_iter();
        let planned = planned.map(|one| {
            assert!(!one.faults.is_empty() && one.faults.is_sorted());
            let (layer, diff) = (&layers[one.layer], one.draft.diff());
            assert_eq!((layer.owner, &layer.path), (one.draft.owner(), &diff.path));
            (one.draft.owner(), one.draft.after().to_owned())
        });
        (planned.collect(), faults.len())
    }

    /// The instruction file of one project at a path after its proposal, `None` where there is none.
    fn at(path: &str, text: &str, lost: Lost) -> Option<String> {
        let mut layers = [layer(Owner::Project(id(1)), text)];
        layers[0].path = path.into();
        let (mut found, faults) = proposed(&layers, &[project(1, None, false)], lost);
        assert!(found.len() < 2 && faults > 0, "{text}");
        found.pop().map(|(_, text)| text)
    }

    fn after(text: &str) -> Option<String> {
        at("AGENTS.md", text, Lost("src/moved.rs", "src/new.rs"))
    }

    #[test]
    fn a_file_that_was_renamed_is_named_anew() {
        assert_eq!(
            after("Read `src/moved.rs:12` or [it](./src/moved.rs).\r\n"),
            Some("Read `src/new.rs:12` or [it](./src/new.rs).\r\n".into())
        );
        assert_eq!(after("Read `moved.rs`.\n"), None, "only the end of a path");
        let blank = Lost("src/moved.rs", "src/new file.rs");
        assert_eq!(at("AGENTS.md", "Read `src/moved.rs`.\n", blank), None);
    }

    /// Such an item says what is right with the old path alone.
    #[test]
    fn an_item_that_tells_of_the_rename_or_of_an_old_state_is_told_alone() {
        for text in [
            "The cart moved from `src/moved.rs` to `src/new.rs`.",
            "The cart moved out of `src/moved.rs`.",
            "Read `src/moved.rs`, or `new.rs` on the main branch.",
            "`src/moved.rs` is the old name of the cart.",
            "Up to release 2 the totals came from `src/moved.rs`.",
            "What was `src/moved.rs` is the cart.",
            "Read `src/moved.rs` by `git log --follow -- src/moved.rs`.",
            "Read [it](src/moved.rs) by `git log --follow -- src/moved.rs`.",
            "Read `src/moved.rs` and `v1:src/moved.rs`.",
            "Read `src/moved.rs` and v1:src/moved.rs.",
            "Read `src/moved.rs` and [a](src/moved.rs) and [b](src/moved.rs).",
            "Read `src/moved.rs`. <!-- it stood in src/moved.rs until May, now in src/new.rs -->",
            "Read `src/moved.rs` until May.",
            "Read `src/moved.rs` of the branch v1.",
            "Read `src/moved.rs`, which went to the shop.",
            "Read `src/moved.rs` (now of the shop).",
            "Read `src/moved.rs`. It holds the cart.",
            "Read `src/moved.rs` and see it in `src/new.rs`.",
            "Read `src/moved.rs` and new.rs.",
            "Read `src/moved.rs` - it holds the cart.",
            "See [`src/moved.rs`](src/new.rs).",
            "The totals come from `src/moved.rs`.",
            "`src/moved.rs` hieß das Lager.",
            "The cart went from `src/moved.rs` to the shop.",
            "The branch `v1` keeps the cart in `src/moved.rs`.",
            "Tag v1.2 has the cart in `src/moved.rs`.",
            "Read `src/moved.rs` and `src/moved.rs:12`.",
            "Read [it](src/moved.rs) or `src/moved.rs",
            "Look at `src/moved.rs` in the commit 3f9a0c1.",
            "Look at `src/moved.rs` in the last commit.",
            "Look in v1 for `src/moved.rs`.",
            "Look at `src/moved.rs` as it stood in spring.",
            "Look at `src/moved.rs` before May 2025.",
            "Look at the cart of the shop in `src/moved.rs`.",
            "Look at `src/moved.rs` for the legacy cart.",
            "Keep a shim at `src/moved.rs` for the shop.",
            "Use the cart crate rather than `src/moved.rs`.",
            "Use `src/moved.rs` rather than the cart crate.",
            "See the moved `src/moved.rs`.",
            "See `src/moved.rs` for what moved.",
            "See `src/moved.rs` in the shop repository.",
            "See `src/moved.rs` in the shop repo.",
            "See `src/moved.rs` in the shop project.",
            "See `src/moved.rs` in the upstream fork.",
            "See `src/moved.rs` for the shop repo.",
            "Look at `src/moved.rs` in earlier commits.",
            "Look at `src/moved.rs` for earlier commits.",
            "Look at `src/moved.rs` for both branches.",
            "Look at `src/moved.rs` for earlier versions.",
            "Look at `src/moved.rs` for past releases.",
            "Look at `src/moved.rs` for both tags.",
            "Look at `src/moved.rs` for all histories.",
            "Look at `src/moved.rs` for other repos.",
            "Look at `src/moved.rs` for other repositories.",
            "Look at `src/moved.rs` in the archive.",
            "Look at `src/moved.rs` before the rename.",
            "Look at `src/moved.rs` when the shop opens.",
            "Look at `src/moved.rs` as of last spring.",
            "Look at `src/moved.rs` on main.",
            "Look at `src/moved.rs` first on main.",
            "Look at `src/moved.rs` in the fork or [it](src/moved.rs).",
            "Look at `src/moved.rs` and [it](src/moved.rs) on main.",
            "Keep `src/moved.rs` as a shim for the shop.",
            "Add `src/moved.rs` again when the shop opens.",
            "Update `src/moved.rs` to its new path in the docs.",
            "Delete `src/moved.rs`.",
            "See `src/moved.rs` for the layout before the rename.",
            "See `src/moved.rs` for the totals on main.",
            "See `src/moved.rs` for the shop project.",
            "See `src/moved.rs` for the archive.",
            "See `src/moved.rs` for the previous totals.",
            "Read `src/moved.rs` when you are on main.",
            "Read `src/moved.rs` when you work in the fork.",
            "Read `src/moved.rs` before you check out the split.",
            "Read `src/moved.rs` before changing the main cart.",
            "Read `src/moved.rs` before spring.",
            "Read `src/moved.rs` when the shop opens.",
            "Keep `src/moved.rs` for compatibility.",
            "Add `src/moved.rs` for the shim.",
            "Add `src/moved.rs` when you open the shop.",
        ] {
            assert_eq!(after(&format!("- {text}\n")), None, "{text}");
        }
        // What such an instruction may hold beside its path.
        for text in [
            "**Read** `src/moved.rs` before you change the door's rules",
            "See [the cart](src/moved.rs#totals).",
            "Look at [`src/moved.rs`](src/moved.rs) first!",
            "Read `src/moved.rs` first for the totals.",
            "Read `src/moved.rs` before changing the rules.",
            "Follow `src/moved.rs` when adding a door.",
            "Keep `src/moved.rs`.",
            "Follow `src/moved.rs` **when you** add a door.",
        ] {
            let now = Some(format!("- {}\n", text.replace("moved", "new")));
            assert_eq!(after(&format!("- {text}\n")), now, "{text}");
        }
        // The new path may be the end of the old one.
        let up = Lost("src/a.rs", "a.rs");
        let after = at("AGENTS.md", "- See `src/a.rs`.\n", up);
        assert_eq!(after.as_deref(), Some("- See `a.rs`.\n"));
    }

    /// A reader follows a link from the file in which it stands.
    #[test]
    fn a_path_keeps_the_form_in_which_it_stood() {
        for (from, to, was, is) in [
            ("web/a.rs", "web/b.rs", "`a.rs`", "`b.rs`"),
            ("web/a.rs", "web/b.rs", "`web/a.rs`", "`web/b.rs`"),
            ("web/a.rs", "web/x/b.rs", "[a](a.rs)", "[a](x/b.rs)"),
            ("web/a.rs", "api/b.rs", "[a](./a.rs)", "[a](../api/b.rs)"),
            ("web/a.rs", "b.rs", "`./a.rs`", "`../b.rs`"),
            ("web/a.rs", "webs/b.rs", "`a.rs`", "`../webs/b.rs`"),
        ] {
            let text = |shown: &str| format!("See {shown}.\n");
            let after = at("web/AGENTS.md", &text(was), Lost(from, to));
            assert_eq!(after, Some(text(is)), "{from} {to}");
        }
        for was in ["[a](web/a.rs)", "`./web/a.rs`", "`x/a.rs`"] {
            let from = if was.contains('x') {
                "y/x/a.rs"
            } else {
                "web/a.rs"
            };
            let text = format!("See {was}.\n");
            assert_eq!(
                at("web/AGENTS.md", &text, Lost(from, "b.rs")),
                None,
                "{was}"
            );
        }
    }

    const RULE: &str = "- Run every test before a push to the main branch.\n";

    #[test]
    fn the_second_of_two_items_of_one_list_goes() {
        assert_eq!(
            after(&format!("# A\n\n{RULE}\n{RULE}- Three.\n")),
            Some(format!("# A\n\n{RULE}\n- Three.\n"))
        );
        assert_eq!(
            after(&RULE.repeat(3)),
            Some(RULE.repeat(2)),
            "one at a time"
        );
        let read = "- Read `src/moved.rs`.\n";
        assert_eq!(
            after(&format!("{RULE}{RULE}{read}")),
            Some(format!("{RULE}{read}")),
            "of two that touch the second waits"
        );
        let deep = format!("- One\n  {RULE}  {RULE}  - Two.\n");
        assert_eq!(after(&deep), Some(format!("- One\n  {RULE}  - Two.\n")));
        let deeper = format!("- One\n  - Two\n    {RULE}    {RULE}\n# B\n");
        assert_eq!(
            after(&deeper),
            Some(format!("- One\n  - Two\n    {RULE}\n# B\n"))
        );
        // It goes, and is not written anew as well.
        let moved = "- Read the file `src/moved.rs` before you push it.\n";
        assert_eq!(
            after(&format!("{moved}\n{moved}- One.\n")).as_deref(),
            Some("- Read the file `src/new.rs` before you push it.\n\n- One.\n")
        );
    }

    #[test]
    fn an_item_that_comes_back_in_another_place_is_told_alone() {
        let step = RULE.replace("- ", "1. ");
        let words = &RULE[2..];
        for text in [
            format!("# A\n{RULE}# B\n{RULE}"),
            format!("- On Linux\n  {RULE}- On Windows\n  {RULE}"),
            format!("- On Linux:\n{RULE}- On Windows:\n{RULE}"),
            format!("Linux.\n\n{RULE}\nWindows.\n\n{RULE}"),
            format!("{RULE}\n```sh\nrun\n```\n{RULE}"),
            format!("{RULE}<!-- of Windows -->\n{RULE}"),
            format!("{RULE}- One\n  {RULE}"),
            // What stands between may say when the second applies, or be a step before it.
            format!("- On Linux.\n{RULE}- On Windows.\n{RULE}"),
            format!("{RULE}- Copy the store of the shop to its new place.\n{RULE}- Go on.\n"),
            format!("{step}2. Fetch.\n{step}"),
            format!("{step}{step}"),
            format!("{words}\nOther.\n\n{words}"),
            format!("{RULE}- <!-- since May --> {words}"),
            format!("# A\n{RULE}{RULE}- a <!-- hive:pin -->\n"),
            // The first of the two would lead what hangs on the second.
            format!("{RULE}{RULE}\nThis last look is the one that counts.\n"),
            format!("{RULE}{RULE}\n```sh\nrun\n```\n"),
            // A label without a colon.
            format!("- **Linux**\n{RULE}- **Windows**\n{RULE}"),
            format!("- Linux\n{RULE}- Windows\n{RULE}"),
            // Lines of code.
            format!("Steps:\n\n    {RULE}    - One.\n    {RULE}"),
            format!("- Steps:\n\n          {RULE}          {RULE}"),
            format!("- ```yaml\n  {RULE}  - One.\n  {RULE}  ```\n"),
            format!("<pre>\n{RULE}{RULE}\n</pre>\n"),
            format!("<pre>\n{RULE}{RULE}- Three.\n</pre>\n"),
            format!("- One.\n\n# B\n\n    {RULE}    {RULE}"),
        ] {
            assert_eq!(after(&text), None, "{text}");
        }
    }

    /// The finder tells of none that leads others, and none would go if it did.
    #[test]
    fn an_item_that_leads_others_does_not_go() {
        let goes = |text: String| {
            let text = Text::new(text);
            is_second(&text, &Place::new(0, 0..1), &Place::new(0, 1..2))
        };
        assert!(goes(format!("{RULE}{RULE}- Two.\n")));
        assert!(!goes(format!("{RULE}{RULE}  - Two.\n")));
    }

    /// Whatever else is found is told, and stays as it is.
    #[test]
    fn nothing_else_is_proposed() {
        for text in [
            "- Read `src/old.rs`.\n",
            "- Run `just old`.\n",
            "- Call `load_old()`.\n",
            "Last updated: 2030-01-07\n",
            "- Build number: 12\n",
        ] {
            assert_eq!(after(text), None, "{text}");
        }
        let projects = [
            project(1, None, false),
            project(2, Some(1), false),
            project(3, Some(1), false),
            project(4, Some(1), false),
        ];
        let of = |n: usize| layer(Owner::Project(id(n)), RULE);
        let lost = || Lost("a", "b");
        let own = layer(Owner::Person, RULE);
        assert_eq!(proposed(&[own, of(1)], &projects, lost()), (vec![], 1));
        assert_eq!(proposed(&[of(1), of(2)], &projects, lost()), (vec![], 1));
        // The other place is one of another file, and a line of that number stands here too.
        let below = layer(Owner::Project(id(2)), &format!("- One.\n{RULE}"));
        assert_eq!(proposed(&[of(1), below], &projects, lost()), (vec![], 1));
        let shared = proposed(&[of(2), of(3), of(4)], &projects, lost());
        assert!(shared.0.is_empty() && shared.1 > 0, "{shared:?}");
    }

    #[test]
    fn one_proposal_has_a_few_changes_and_the_rest_waits() {
        let line = |sign: char| format!("- Read `src/moved.rs` for {sign}.\n- Keep {sign}.\n");
        let text: String = ('a'..='h').map(line).collect();
        let first = after(&text).expect("a proposal");
        assert_eq!(first.matches("moved").count(), 8 - CHANGES_MOST);
        let second = after(&first).expect("a proposal");
        assert_eq!(second.matches("moved").count(), 0);
        assert_eq!(second.matches("new.rs").count(), 8);
    }
}
