//! The role file: `roles/<name>.md` in a project's folder and in the home, Markdown with front
//! matter.
//!
//! ```markdown
//! ---
//! # .hive/roles/reviewer.md
//! name: reviewer
//! description: Reviews a change from its diff and its ticket.
//! tier: deep
//! tools: [read, execute]
//! skills: [code-review]
//! hosting: own-session
//! ---
//! You review a change you did not write. ...
//! ```
//!
//! # Rules of one file
//!
//! - The file's stem is the role's name, by the rule of every name. `name` may be left out, and
//!   where it is written it equals the stem, or the file is `name_differs`.
//! - `tier` is a tier, `unknown_tier` otherwise.
//! - `tools` are tool classes: `read`, `write`, `execute`, `network`, `browser`, `delegate`, or
//!   `connector:<name>`. Each once. `tools` left out narrows nothing: the role may use what its
//!   agent's harness and the limits above it allow. `tools: []` gives it no class of tool at all.
//! - `skills` are names, each once.
//! - `hosting` is `in-session` or `own-session`, the spelling of a file. The record of an agent
//!   stores `in_session` and `own_session`, and a file with that spelling is refused with the word
//!   to write.
//! - The body is the role's instructions, as written.
//!
//! A role of a project replaces the role of one name of the installation, and a role of the
//! installation replaces one that Hive ships. B11 ships no role: a block that ships one adds its
//! file to `shipped` of this kind.

use std::collections::BTreeSet;

use hive_core::event::tool::ToolClass;
use hive_core::name::RoleName;
use hive_core::placement::Tier;
use hive_core::spine::Hosting;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::file::Scope;
use crate::format::Format;
use crate::kind::{FileOf, Kind, Layout, Pattern};
use crate::kinds::router::{TIERS, tier_of};
use crate::place::Places;
use crate::problem::{Code, Problem};
use crate::value::PlainName;

/// The kind of the role file.
#[derive(Clone, Copy, Debug, Default)]
pub struct RoleKind;

/// The patterns of the role file.
const PATTERNS: &[Pattern] = &[
    Pattern {
        scope: Scope::Installation,
        glob: "roles/*.md",
    },
    Pattern {
        scope: Scope::Project,
        glob: "roles/*.md",
    },
];

impl Kind for RoleKind {
    type Fields = RoleFile;
    type Definition = RoleDefinition;
    const NAME: &'static str = "role";

    fn layout(&self) -> Layout {
        Layout {
            format: Format::Markdown,
            patterns: PATTERNS,
        }
    }

    fn make(&self, fields: RoleFile, file: &FileOf<'_>) -> Result<RoleDefinition, Vec<Problem>> {
        let mut problems = Vec::new();
        let stem = file.path.as_str().rsplit('/').next().unwrap_or_default();
        let stem = stem.strip_suffix(".md").unwrap_or(stem);
        let name = match stem.parse::<RoleName>() {
            Ok(name) => {
                if fields.name.as_ref().is_some_and(|written| *written != name) {
                    problems.push(file.problem(
                        "name",
                        Code::NameDiffers,
                        "`name` differs from the name of the file, which is the role's name: write that name, or leave `name` out",
                    ));
                }
                Some(name)
            }
            Err(_) => {
                problems.push(file.problem(
                    "",
                    Code::WrongValue,
                    "the name of the file without `.md` is the role's name, and it is no name: 1 to 64 of a to z, 0 to 9, `-` and `_`, a letter or a digit first",
                ));
                None
            }
        };
        let tier = fields.tier.as_deref().and_then(|text| {
            let tier = tier_of(text);
            if tier.is_none() {
                problems.push(file.problem("tier", Code::UnknownTier, TIERS));
            }
            tier
        });
        let mut tools = Vec::new();
        let mut known = BTreeSet::new();
        for (index, text) in fields.tools.iter().flatten().enumerate() {
            let at = Places::item("tools", index);
            match ToolClass::try_from(text.clone()) {
                Ok(class) if !known.insert(class.clone()) => problems.push(file.problem(
                    &at,
                    Code::DuplicateName,
                    "each tool class of `tools` is written once",
                )),
                Ok(class) => tools.push(class),
                Err(_) => problems.push(file.problem(
                    &at,
                    Code::WrongValue,
                    "a tool class is read, write, execute, network, browser, delegate or connector:<name>",
                )),
            }
        }
        let mut known = BTreeSet::new();
        for (index, skill) in fields.skills.iter().enumerate() {
            if !known.insert(skill) {
                problems.push(file.problem(
                    &Places::item("skills", index),
                    Code::DuplicateName,
                    "each skill of `skills` is written once",
                ));
            }
        }
        match name {
            Some(name) if problems.is_empty() => Ok(RoleDefinition {
                name,
                description: fields.description,
                tier,
                tools: fields.tools.map(|_| tools),
                skills: fields.skills,
                hosting: fields.hosting.map(Hosting::from),
                body: file.body.unwrap_or_default().to_owned(),
            }),
            _ => Err(problems),
        }
    }
}

/// The front matter of a role file as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoleFile {
    /// The role's name, which equals the file's stem.
    pub name: Option<RoleName>,
    /// One line on what the role does.
    pub description: Option<String>,
    /// The tier of its work. Read as text, so that a tier that is none is `unknown_tier`.
    #[schemars(with = "Option<Tier>")]
    pub tier: Option<String>,
    /// The classes of tool it may use, or none written, which narrows nothing: what its agent's
    /// harness and the limits above it allow. An empty list gives it no class of tool. Read as
    /// text, so that the message lists the classes.
    #[schemars(with = "Option<Vec<ToolClass>>")]
    pub tools: Option<Vec<String>>,
    /// The skills it is given.
    #[serde(default)]
    pub skills: Vec<PlainName>,
    /// How its worker is hosted.
    pub hosting: Option<HostingWord>,
}

/// How a role's worker is hosted, as a file spells it. The spelling of the record of an agent,
/// `in_session` or `own_session`, is refused with the word to write.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum HostingWord {
    /// `in-session`.
    InSession,
    /// `own-session`.
    OwnSession,
}

impl<'de> Deserialize<'de> for HostingWord {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(HostingVisitor)
    }
}

/// The visitor of a [`HostingWord`].
struct HostingVisitor;

impl serde::de::Visitor<'_> for HostingVisitor {
    type Value = HostingWord;

    fn expecting(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("`in-session` or `own-session`")
    }

    fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<HostingWord, E> {
        let found = serde::de::Unexpected::Str(text);
        match text {
            "in-session" => Ok(HostingWord::InSession),
            "own-session" => Ok(HostingWord::OwnSession),
            "in_session" => Err(E::invalid_value(
                found,
                &"`in-session`, with a hyphen: a file spells it so",
            )),
            "own_session" => Err(E::invalid_value(
                found,
                &"`own-session`, with a hyphen: a file spells it so",
            )),
            _ => Err(E::invalid_value(found, &self)),
        }
    }
}

impl From<HostingWord> for Hosting {
    fn from(word: HostingWord) -> Self {
        match word {
            HostingWord::InSession => Self::InSession,
            HostingWord::OwnSession => Self::OwnSession,
        }
    }
}

/// A role as the registry loaded it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RoleDefinition {
    /// Its name.
    pub name: RoleName,
    /// One line on what it does.
    pub description: Option<String>,
    /// The tier of its work.
    pub tier: Option<Tier>,
    /// The classes of tool it may use: `None` where the file writes no `tools`, which narrows
    /// nothing, and an empty list where it writes `tools: []`, which allows no class of tool.
    pub tools: Option<Vec<ToolClass>>,
    /// The skills it is given.
    pub skills: Vec<PlainName>,
    /// How its worker is hosted.
    pub hosting: Option<Hosting>,
    /// Its instructions.
    pub body: String,
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::file::{FilePath, Memory, Root};
    use crate::kind::Kinds;
    use crate::registry::{Origin, Snapshot, load};

    /// The snapshot of one role file in a home.
    fn loaded(file: &str, text: &str) -> Snapshot {
        let memory = Memory::new();
        memory.write(&Path::new("home").join("roles").join(file), text.as_bytes());
        load(
            &Kinds::new().with(RoleKind),
            &[Root::Home(Path::new("home").to_owned())],
            &memory,
        )
    }

    /// The line, the column and the code of each problem.
    fn said(snapshot: &Snapshot) -> Vec<(u32, u32, Code)> {
        snapshot
            .problems()
            .iter()
            .map(|problem| (problem.line, problem.column, problem.code))
            .collect()
    }

    /// The role of a file of the home.
    fn role(snapshot: &Snapshot, file: &str) -> RoleDefinition {
        let origin = Origin::Root(Root::Home(Path::new("home").to_owned()));
        let path = FilePath::new(&format!("roles/{file}")).unwrap_or_else(|| panic!("a path"));
        match snapshot.find::<RoleKind>(&origin, &path) {
            Some(loaded) => loaded.definition.clone(),
            None => panic!("the role did not load: {:?}", snapshot.problems()),
        }
    }

    #[test]
    fn a_role_loads_with_its_name_its_fields_and_its_body() {
        let snapshot = loaded(
            "reviewer.md",
            "---\n# .hive/roles/reviewer.md\ndescription: Reviews a change.\ntier: deep\ntools: [read, execute, \"connector:tracker\"]\nskills: [code-review]\nhosting: own-session\n---\nYou review a change.\n\nLine two.\n",
        );
        assert_eq!(snapshot.problems(), &[]);
        let role = role(&snapshot, "reviewer.md");
        assert_eq!(role.name.as_str(), "reviewer");
        assert_eq!(role.description.as_deref(), Some("Reviews a change."));
        assert_eq!(role.tier, Some(Tier::Deep));
        assert_eq!(
            role.tools
                .iter()
                .flatten()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            ["read", "execute", "connector:tracker"]
        );
        assert_eq!(
            role.skills
                .iter()
                .map(PlainName::as_str)
                .collect::<Vec<_>>(),
            ["code-review"]
        );
        assert_eq!(role.hosting, Some(Hosting::OwnSession));
        assert_eq!(role.body, "You review a change.\n\nLine two.\n");
    }

    #[test]
    fn the_name_may_be_left_out_and_where_written_equals_the_stem() {
        let snapshot = loaded("writer.md", "---\nname: writer\n---\n");
        assert_eq!(role(&snapshot, "writer.md").name.as_str(), "writer");
        let snapshot = loaded("writer.md", "---\ntier: fast\n---\n");
        assert_eq!(role(&snapshot, "writer.md").name.as_str(), "writer");
        let snapshot = loaded("writer.md", "---\ntier: fast\nname: tester\n---\n");
        assert_eq!(said(&snapshot), [(3, 1, Code::NameDiffers)]);
        assert!(!snapshot.problems()[0].message.contains("tester"));
    }

    #[test]
    fn a_file_whose_name_is_no_name_is_refused() {
        for file in ["Reviewer.md", "a.b.md", ".md", "con.md"] {
            let snapshot = loaded(file, "---\ntier: fast\n---\n");
            assert_eq!(said(&snapshot), [(1, 1, Code::WrongValue)], "{file}");
        }
    }

    #[test]
    fn a_tier_that_is_none_is_unknown_tier() {
        let snapshot = loaded("reviewer.md", "---\ntier: huge\n---\n");
        assert_eq!(said(&snapshot), [(2, 1, Code::UnknownTier)]);
        assert!(!snapshot.problems()[0].message.contains("huge"));
    }

    #[test]
    fn tools_left_out_narrow_nothing_and_an_empty_list_allows_none() {
        let snapshot = loaded("writer.md", "---\ntier: fast\n---\n");
        assert_eq!(role(&snapshot, "writer.md").tools, None);
        let snapshot = loaded("writer.md", "---\ntools: []\n---\n");
        assert_eq!(role(&snapshot, "writer.md").tools, Some(Vec::new()));
        let snapshot = loaded("writer.md", "---\ntools: [read]\n---\n");
        assert_eq!(
            role(&snapshot, "writer.md").tools,
            Some(vec![
                ToolClass::try_from("read".to_owned()).unwrap_or_else(|_| panic!("a class"))
            ])
        );
    }

    #[test]
    fn tools_are_tool_classes_each_once() {
        let snapshot = loaded(
            "reviewer.md",
            "---\ntools: [read, shell, read, \"connector:\"]\nskills: [a, b, a]\n---\n",
        );
        assert_eq!(
            said(&snapshot),
            [
                (2, 15, Code::WrongValue),
                (2, 22, Code::DuplicateName),
                (2, 28, Code::WrongValue),
                (3, 16, Code::DuplicateName),
            ]
        );
        assert!(!snapshot.problems()[0].message.contains("shell"));
    }

    #[test]
    fn own_session_is_refused_with_the_word_to_write() {
        for (word, write) in [
            ("own_session", "`own-session`"),
            ("in_session", "`in-session`"),
        ] {
            let snapshot = loaded("writer.md", &format!("---\nhosting: {word}\n---\n"));
            assert_eq!(said(&snapshot), [(2, 1, Code::WrongValue)], "{word}");
            let message = &snapshot.problems()[0].message;
            assert!(
                message.starts_with(&format!("expected {write}")),
                "{message}"
            );
            assert!(!message.contains(word), "{message}");
        }
        let snapshot = loaded("writer.md", "---\nhosting: elsewhere\n---\n");
        assert_eq!(said(&snapshot), [(2, 1, Code::WrongValue)]);
        assert_eq!(
            snapshot.problems()[0].message,
            "expected `in-session` or `own-session`"
        );
        let snapshot = loaded("writer.md", "---\nhosting: in-session\n---\n");
        assert_eq!(
            role(&snapshot, "writer.md").hosting,
            Some(Hosting::InSession)
        );
    }

    #[test]
    fn hive_ships_no_role() {
        assert!(RoleKind.shipped().is_empty());
    }
}
