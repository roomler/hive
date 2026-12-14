//! The sketches of definitions in the docs, cut out of the pages so that the docs check loads them.
//!
//! A sketch is a fenced block of `toml`, `yaml` or `markdown` whose first comment names the file it
//! stands for, below `.hive/` or `~/.hive/`: `# .hive/router.toml`, `# ~/.hive/accounts.toml`. In a
//! Markdown sketch the comment is the first line of the front matter. The path is the comment's
//! first word that starts with `.hive/` or `~/.hive/`, and what follows it is a remark.
//!
//! A fenced block of those languages whose first comment names no such path is a sketch only where
//! the nearest line above its fence that is not empty is a mark:
//!
//! - `<!-- sketch: not a definition -->` for a block that shows something else in that language,
//!   such as a handoff or a scenario of a test;
//! - `<!-- sketch: not built yet, B47 -->` for a sketch of a later kind that names no file.
//!
//! A block of those languages that is neither is a finding of the docs check: it is listed, so that
//! no sketch escapes the check by a missing comment. The docs check reads the pages under
//! `docs/concepts/` and `docs/examples/`. The sketches of `docs/plan.md` describe the ticket of a
//! block and are left to B51, whose `.hive/` folder they become.

use crate::file::FilePath;
use crate::file::Scope;

/// The mark before a fence that is no sketch of a definition.
pub const NOT_A_DEFINITION: &str = "<!-- sketch: not a definition -->";

/// The start of the mark before a fence of a later kind that names no file.
pub const NOT_BUILT_YET: &str = "<!-- sketch: not built yet, ";

/// One fenced block of a page.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Sketch {
    /// The page, as its path below the repository.
    pub page: String,
    /// The line of the opening fence, from 1.
    pub line: u32,
    /// The language of the fence: `toml`, `yaml` or `markdown`.
    pub language: String,
    /// The text between the fences.
    pub text: String,
    /// What it is.
    pub marked: Marked,
}

/// What a fenced block is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Marked {
    /// A sketch of a file, by its path.
    File(SketchPath),
    /// Marked as no definition.
    NotADefinition,
    /// Marked as a later kind that names no file, with its block.
    NotBuiltYet(String),
    /// Neither: a finding.
    Unmarked,
}

/// The file a sketch stands for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SketchPath {
    /// The scope of its root: the home for `~/.hive/`, a project for `.hive/` and for a project
    /// kept in the home, `~/.hive/projects/<path>/`.
    pub scope: Scope,
    /// Its path below the root.
    pub path: FilePath,
    /// For a project kept in the home, the project's path in the tree, as `clients/acme`, which
    /// gives the folder of the root that the test places the sketch below.
    pub kept: Option<String>,
    /// The path as the comment writes it.
    pub written: String,
}

/// The languages of a definition.
const LANGUAGES: [&str; 3] = ["toml", "yaml", "markdown"];

/// The fence of a code block.
const FENCE: &str = "```";

/// Every fenced block of `toml`, `yaml` and `markdown` of a page, in its order. A fence may be
/// indented, as in a list, and the indentation of its opening fence is taken off each line of its
/// text. The mark of a block is the nearest line above its fence that is not empty.
pub fn sketches(page: &str, text: &str) -> Vec<Sketch> {
    let lines: Vec<&str> = text.lines().collect();
    let mut found = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim_start();
        let Some(info) = trimmed.strip_prefix(FENCE) else {
            index += 1;
            continue;
        };
        let indent = line.len() - trimmed.len();
        let language = info.trim();
        let close = lines[index + 1..]
            .iter()
            .position(|later| later.trim() == FENCE)
            .map_or(lines.len(), |offset| index + 1 + offset);
        if LANGUAGES.contains(&language) {
            let mut body = String::new();
            for inner in &lines[index + 1..close] {
                let cut = inner
                    .char_indices()
                    .take_while(|(at, letter)| *at < indent && *letter == ' ')
                    .count();
                body.push_str(&inner[cut..]);
                body.push('\n');
            }
            let mark = lines[..index]
                .iter()
                .rev()
                .find(|above| !above.trim().is_empty())
                .map(|above| above.trim());
            let marked = match path_of(language, &body) {
                Some(path) => Marked::File(path),
                None => match mark {
                    Some(NOT_A_DEFINITION) => Marked::NotADefinition,
                    Some(mark) => mark
                        .strip_prefix(NOT_BUILT_YET)
                        .and_then(|rest| rest.strip_suffix("-->"))
                        .map(str::trim)
                        .filter(|block| !block.is_empty())
                        .map_or(Marked::Unmarked, |block| {
                            Marked::NotBuiltYet(block.to_owned())
                        }),
                    None => Marked::Unmarked,
                },
            };
            found.push(Sketch {
                page: page.to_owned(),
                line: u32::try_from(index + 1).unwrap_or(u32::MAX),
                language: language.to_owned(),
                text: body,
                marked,
            });
        }
        index = close + 1;
    }
    found
}

/// The file that the first comment of a block names, where it names one below `.hive/` or
/// `~/.hive/`. In TOML and YAML the comment is the first line that is not empty. In Markdown it
/// is the first line of the front matter, the line after a first line `---`.
pub fn path_of(language: &str, text: &str) -> Option<SketchPath> {
    let mut lines = text.lines();
    let comment = match language {
        "markdown" => {
            if lines.next()?.trim_end() != "---" {
                return None;
            }
            lines.next()?
        }
        "toml" | "yaml" => lines.find(|line| !line.trim().is_empty())?,
        _ => return None,
    };
    let comment = comment.trim_start().strip_prefix('#')?;
    let written = comment
        .split_whitespace()
        .find(|word| word.starts_with(".hive/") || word.starts_with("~/.hive/"))?;
    let (scope, below) = match written.strip_prefix("~/.hive/") {
        Some(below) => (Scope::Installation, below),
        None => (Scope::Project, written.strip_prefix(".hive/")?),
    };
    let (scope, kept, below) = match below.strip_prefix("projects/") {
        Some(kept_path) if scope == Scope::Installation => {
            let (folder, file) = kept_split(kept_path)?;
            FilePath::new(folder)?;
            if !walked(folder) {
                return None;
            }
            (Scope::Project, Some(folder.to_owned()), file.to_owned())
        }
        _ => (scope, None, below.to_owned()),
    };
    Some(SketchPath {
        scope,
        path: FilePath::new(&below)?,
        kept,
        written: written.to_owned(),
    })
}

/// Whether the walk of the kept projects reaches a folder below `~/.hive/projects/`: it enters no
/// folder whose name is the folder of a kind's pattern, as `roles`, so no such folder is a kept
/// project, in a sketch as on disk.
fn walked(folder: &str) -> bool {
    let kinds = crate::kinds::every();
    let folders: std::collections::BTreeSet<&str> = kinds
        .patterns()
        .iter()
        .filter_map(|(_, pattern)| pattern.folder())
        .collect();
    folder.split('/').all(|name| !folders.contains(name))
}

/// The folder of a kept project and the path of its file, of a path below `~/.hive/projects/`.
/// The file is the shortest tail that a pattern of a kind, built or later, fits below the root of a
/// project, so that the folder of every kind is taken off the project's path: `roles/`, `swarms/`,
/// `workflows/` and `templates/`. Where no pattern fits, the file is the last name, and the docs
/// check says that no kind reads it.
fn kept_split(path: &str) -> Option<(&str, &str)> {
    let patterns = crate::kinds::every().patterns();
    let mut splits = path
        .char_indices()
        .filter(|(_, letter)| *letter == '/')
        .map(|(at, _)| (&path[..at], &path[at + 1..]))
        .rev();
    let last = splits.clone().next();
    splits
        .find(|(_, file)| {
            FilePath::new(file).is_some_and(|file| {
                patterns
                    .iter()
                    .any(|(_, pattern)| pattern.fits(Scope::Project, &file))
            })
        })
        .or(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fence_is_cut_with_its_line_its_text_and_its_mark() {
        let page = "# A page\n\n```toml\n# ~/.hive/prices.toml   (a remark)\nas_of = 2026-01-01\n```\n\n<!-- sketch: not a definition -->\n\n```yaml\nscenario: a test\n```\n\n<!-- sketch: not built yet, B47 -->\n```yaml\nloop: {}\n```\n\n```rust\nfn main() {}\n```\n\n1. A list:\n\n   ```markdown\n   ---\n   # .hive/roles/reviewer.md\n   tier: deep\n   ---\n   Body.\n   ```\n\n```yaml\nname: unmarked\n```\n";
        let found = sketches("docs/concepts/page.md", page);
        let summary: Vec<(u32, &str, &Marked)> = found
            .iter()
            .map(|sketch| (sketch.line, sketch.language.as_str(), &sketch.marked))
            .collect();
        let path = |scope, path: &str, written: &str| {
            Marked::File(SketchPath {
                scope,
                path: FilePath::new(path).unwrap_or_else(|| unreachable!()),
                kept: None,
                written: written.to_owned(),
            })
        };
        assert_eq!(
            summary,
            [
                (
                    3,
                    "toml",
                    &path(Scope::Installation, "prices.toml", "~/.hive/prices.toml")
                ),
                (10, "yaml", &Marked::NotADefinition),
                (15, "yaml", &Marked::NotBuiltYet("B47".to_owned())),
                (
                    25,
                    "markdown",
                    &path(
                        Scope::Project,
                        "roles/reviewer.md",
                        ".hive/roles/reviewer.md"
                    )
                ),
                (33, "yaml", &Marked::Unmarked),
            ]
        );
        assert_eq!(
            found[0].text,
            "# ~/.hive/prices.toml   (a remark)\nas_of = 2026-01-01\n"
        );
        assert_eq!(
            found[3].text,
            "---\n# .hive/roles/reviewer.md\ntier: deep\n---\nBody.\n"
        );
        assert!(
            found
                .iter()
                .all(|sketch| sketch.page == "docs/concepts/page.md")
        );
    }

    #[test]
    fn a_kept_sketch_is_read_by_the_patterns_of_the_kinds() {
        for (folder, file, language) in [
            ("roles", "r.md", "markdown"),
            ("swarms", "x.yaml", "yaml"),
            ("workflows", "x.yaml", "yaml"),
            ("templates", "x.yaml", "yaml"),
        ] {
            let comment = format!("# ~/.hive/projects/clients/acme/{folder}/{file}\n");
            let text = if language == "markdown" {
                format!("---\n{comment}---\n")
            } else {
                comment
            };
            let path = path_of(language, &text).unwrap_or_else(|| panic!("a path: {text}"));
            assert_eq!(path.kept.as_deref(), Some("clients/acme"), "{text}");
            assert_eq!(path.path.as_str(), format!("{folder}/{file}"), "{text}");
            assert_eq!(path.scope, Scope::Project);
        }
    }

    #[test]
    fn a_kept_project_gives_its_path_in_the_tree() {
        let kept = |text: &str| {
            path_of("toml", text).map(|path| (path.scope, path.path.as_str().to_owned(), path.kept))
        };
        assert_eq!(
            kept("# ~/.hive/projects/clients/acme/project.toml\n"),
            Some((
                Scope::Project,
                "project.toml".to_owned(),
                Some("clients/acme".to_owned())
            ))
        );
        assert_eq!(
            kept("# ~/.hive/projects/clients/roles/reviewer.md\n"),
            Some((
                Scope::Project,
                "roles/reviewer.md".to_owned(),
                Some("clients".to_owned())
            ))
        );
        assert_eq!(
            kept("# .hive/project.toml\n"),
            Some((Scope::Project, "project.toml".to_owned(), None))
        );
        assert_eq!(
            kept("\n# the router: ~/.hive/router.toml\n"),
            Some((Scope::Installation, "router.toml".to_owned(), None))
        );
        assert_eq!(kept("name = 1\n# .hive/project.toml\n"), None);
        assert_eq!(kept("# .hive/../x.toml\n"), None);
        assert_eq!(kept("# ~/.hive/projects/project.toml\n"), None);
        // A folder named as the folder of a kind is no kept project, as the walk of the kept
        // projects never enters one: the sketch names no file that the registry reads.
        for text in [
            "# ~/.hive/projects/roles/router.toml\n",
            "# ~/.hive/projects/swarms/x.yaml\n",
            "# ~/.hive/projects/a/roles/roles/r.md\n",
            "# ~/.hive/projects/templates/a/project.toml\n",
        ] {
            assert_eq!(kept(text), None, "{text}");
        }
        assert_eq!(path_of("markdown", "# .hive/roles/a.md\n"), None);
    }
}
