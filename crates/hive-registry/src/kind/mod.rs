//! A kind of definition file, and the list of the kinds that a build reads.
//!
//! A kind declares the files it reads ([`Layout`]), the type that serde reads a file into
//! ([`Kind::Fields`], which is also its JSON Schema for editors), the definition it makes of
//! that ([`Kind::make`], with the checks of one file), the files that Hive ships of it, and its
//! checks across files ([`Kind::check`]). The registry does the rest the same way for every kind:
//! it finds the files by the patterns, versions each, reads its fields with the reader of its
//! format (`crate::format`), and gives the definition and every problem with its file and line.
//!
//! A later block adds a kind by implementing [`Kind`] in its own folder of this crate,
//! `crates/hive-registry/src/kinds/<its folder>/`, which the map gives it, and by changing its
//! own line in `kinds/mod.rs` from a [`Later`] to a `.with(...)` of its kind. Until then its
//! [`Later`] line names the block and the patterns, so that the loader says of such a file that
//! its kind is not built yet, and refuses a personal file inside a repository from the start. A
//! kind is never defined in a crate above this one, so that the daemon and `hive check` read one
//! list.
//!
//! What a kind may not do: read a file itself, read a clock, keep state between two loads, or
//! write anything. A definition is made from its one file, and a check across files reads the
//! snapshot it is given.

use core::any::{Any, TypeId};
use core::fmt;
use std::sync::Arc;

use hive_core::plan::DefinitionVersion;
use schemars::JsonSchema;
use serde::de::DeserializeOwned;

use crate::file::{FilePath, Scope};
use crate::format::Format;
use crate::place::{Name, Places};
use crate::problem::{Code, Problem};
use crate::registry::{Near, Origin, Snapshot};

/// A pattern of the files of a kind below a root of a scope. Its names are joined by `/`, and in
/// a name `*` stands for any characters but `/`, none among them: `project.toml`, `roles/*.md`.
/// Names are compared as they are written, on every system.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pattern {
    /// The scope of the roots it applies below.
    pub scope: Scope,
    /// The pattern.
    pub glob: &'static str,
}

impl Pattern {
    /// Whether a path below a root of the scope fits the pattern.
    pub fn fits(&self, scope: Scope, path: &FilePath) -> bool {
        self.scope == scope && self.fits_path(path)
    }

    /// Whether a path fits the pattern, whatever the scope.
    pub(crate) fn fits_path(&self, path: &FilePath) -> bool {
        let globs = self.glob.split('/');
        let names = path.as_str().split('/');
        globs.clone().count() == names.clone().count()
            && globs.zip(names).all(|(glob, name)| name_fits(glob, name))
    }

    /// Whether the pattern names one file, as `project.toml` does, and not every file of a folder.
    pub(crate) fn is_one(&self) -> bool {
        !self.glob.contains('*')
    }

    /// The folder that the pattern names below its root, as `roles` of `roles/*.md`, or `None`
    /// for a file at the top of the root.
    pub(crate) fn folder(&self) -> Option<&'static str> {
        self.glob.rsplit_once('/').map(|(folder, _)| folder)
    }
}

/// Whether a name fits a name of a pattern, where `*` stands for any characters.
fn name_fits(glob: &str, name: &str) -> bool {
    let mut parts = glob.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let middle: Vec<&str> = parts.collect();
    let Some((last, between)) = middle.split_last() else {
        // No `*`: the name is the glob.
        return rest.is_empty();
    };
    for part in between {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

/// The files of a kind: their format and their patterns.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Layout {
    /// The format of every file of the kind.
    pub format: Format,
    /// Where its files stand.
    pub patterns: &'static [Pattern],
}

/// A file that Hive ships of a kind, built into the binary with `include_str!`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shipped {
    /// Its path, as if below a root of the installation.
    pub path: &'static str,
    /// Its text.
    pub text: &'static str,
}

/// A kind of definition file.
pub trait Kind: Send + Sync + 'static {
    /// What serde reads a file into. Its schema is the kind's JSON Schema for editors, so a field
    /// that is read as text and checked in [`Kind::make`] names the type it is checked as with
    /// `#[schemars(with = "...")]`.
    type Fields: DeserializeOwned + JsonSchema;
    /// What the kind makes of a file.
    type Definition: Clone + fmt::Debug + Send + Sync + 'static;
    /// The name of the kind, as `hive check` and the files of the schemas name it: `project`,
    /// `router`, `role`, `prices`.
    const NAME: &'static str;
    /// Whether its files are personal, as the accounts file is: the loader refuses such a file
    /// inside a repository, as it refuses the personal file of a later kind. Not by default.
    const PERSONAL: bool = false;

    /// Where the kind's files stand, and in which format.
    fn layout(&self) -> Layout;

    /// Makes the definition of one file from its fields, with the checks that one file can hold.
    /// A problem names its place through [`FileOf::problem`].
    fn make(
        &self,
        fields: Self::Fields,
        file: &FileOf<'_>,
    ) -> Result<Self::Definition, Vec<Problem>>;

    /// The files that Hive ships of the kind. None by default.
    fn shipped(&self) -> &'static [Shipped] {
        &[]
    }

    /// The checks across files, once every root is loaded. None by default. They run over every root at each
    /// change and at each checkout that is added, and a hook waits for the second, so a check that a root,
    /// its home and what ships answer is one of [`Kind::check_near`].
    fn check(&self, snapshot: &Snapshot, problems: &mut Vec<Problem>) {
        let _ = (snapshot, problems);
    }

    /// The checks across files of every root that go by the files of this kind, those of the home and what ships,
    /// the roots, and what was said of single files and folders. None by default. They run again only where one of
    /// those changed (`crate::registry`, `kept`), so a check whose cost grows with the files is one of these. It
    /// may go by nothing else, as by a file of another kind in a repository.
    fn check_kept(&self, snapshot: &Snapshot, problems: &mut Vec<Problem>) {
        let _ = (snapshot, problems);
    }

    /// The checks of the files of one root against those near it. None by default. They run again for a root
    /// only where a file that they see changed ([`Near`]).
    fn check_near(&self, near: &Near<'_>, problems: &mut Vec<Problem>) {
        let _ = (near, problems);
    }
}

/// What a kind is given of the file that it makes a definition from.
#[derive(Clone, Copy, Debug)]
pub struct FileOf<'a> {
    /// Where the file comes from.
    pub origin: &'a Origin,
    /// Its path below its root.
    pub path: &'a FilePath,
    /// The file as a problem names it.
    pub shown: &'a str,
    /// The places of its values.
    pub places: &'a Places,
    /// The body of a Markdown file.
    pub body: Option<&'a str>,
}

impl FileOf<'_> {
    /// An error at the place of a path of the file (the module doc of `crate::place`). The
    /// message names the path and what was expected there, and never a value of the file (the
    /// module doc of `crate::problem`).
    pub fn problem(&self, path: &str, code: Code, message: impl Into<String>) -> Problem {
        let at = self.places.at(path);
        Problem::error(self.shown, at.line, at.column, code, message)
    }

    /// A warning at the place of a path of the file, with a message of the same rule.
    pub fn warning(&self, path: &str, code: Code, message: impl Into<String>) -> Problem {
        let at = self.places.at(path);
        Problem::warning(self.shown, at.line, at.column, code, message)
    }

    /// The handle that a text at a path of the file is, or a `not_a_handle` problem there. The
    /// problem names the key and what a handle is, `vault:` and names joined by `/`, and never
    /// repeats the text, which may be the secret itself. Every kind reads a handle with this, so
    /// that no kind can echo a value where a handle belongs: B11's project limits, and the
    /// connectors and accounts of later blocks.
    pub fn handle(&self, path: &str, text: &str) -> Result<hive_core::handle::Handle, Problem> {
        hive_core::handle::Handle::try_from(text.to_owned()).map_err(|_| {
            self.problem(
                path,
                Code::NotAHandle,
                "a handle belongs here: `vault:` and names joined by `/`. The value is not shown",
            )
        })
    }
}

/// A definition as a snapshot holds it: where it came from, its version, and the definition.
#[derive(Clone, PartialEq, Debug)]
pub struct Loaded<D> {
    /// Where the file comes from.
    pub origin: Origin,
    /// Its path below its root.
    pub path: FilePath,
    /// The version of the file it was made from.
    pub version: DefinitionVersion,
    /// The definition.
    pub definition: D,
}

/// A kind that a later block builds, before it is built.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Later {
    /// The name the kind will have.
    pub kind: &'static str,
    /// The block that builds it, as `B31`.
    pub block: &'static str,
    /// Where its files will stand.
    pub patterns: &'static [Pattern],
    /// Whether its files are personal: the loader refuses such a file inside a repository.
    pub personal: bool,
}

/// The kinds that a build reads, and the kinds that later blocks build. `kinds::every` makes the
/// list of the build.
#[derive(Clone, Default)]
pub struct Kinds {
    built: Vec<Arc<dyn Erased>>,
    later: Vec<Later>,
}

impl Kinds {
    /// No kinds.
    pub fn new() -> Self {
        Self::default()
    }

    /// The list with a kind added.
    #[must_use]
    pub fn with<K: Kind>(mut self, kind: K) -> Self {
        self.built.push(Arc::new(Wrapped(kind)));
        self
    }

    /// The list with a later kind added.
    #[must_use]
    pub fn later(mut self, later: Later) -> Self {
        self.later.push(later);
        self
    }

    /// The names of the kinds that are built, in the order of the list.
    pub fn names(&self) -> Vec<&'static str> {
        self.built.iter().map(|kind| kind.name()).collect()
    }

    /// The kinds that later blocks build.
    pub fn later_kinds(&self) -> &[Later] {
        &self.later
    }

    /// Every pattern of every kind, built and later, by the name of its kind, in the order of the
    /// list.
    pub fn patterns(&self) -> Vec<(&'static str, Pattern)> {
        let built = self.built.iter().flat_map(|kind| {
            let name = kind.name();
            kind.layout()
                .patterns
                .iter()
                .map(move |pattern| (name, *pattern))
        });
        let later = self.later.iter().flat_map(|later| {
            later
                .patterns
                .iter()
                .map(move |pattern| (later.kind, *pattern))
        });
        built.chain(later).collect()
    }

    pub(crate) fn built(&self) -> &[Arc<dyn Erased>] {
        &self.built
    }
}

impl fmt::Debug for Kinds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Kinds")
            .field("built", &self.names())
            .field("later", &self.later)
            .finish()
    }
}

/// Where a file comes from, before it is read.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Source<'a> {
    /// Where the file comes from.
    pub(crate) origin: &'a Origin,
    /// Its path below its root.
    pub(crate) path: &'a FilePath,
    /// The file as a problem names it.
    pub(crate) shown: &'a str,
}

/// What a kind made of a file: the `Loaded` of its definition, and the places of its values.
pub(crate) struct Made {
    /// A `Loaded<K::Definition>`.
    pub(crate) loaded: Arc<dyn Any + Send + Sync>,
    /// The places of the file's values.
    pub(crate) places: Places,
}

/// The reading of a text by a kind: what it made of it or every problem that kept it out, and how much the
/// text held either way.
pub(crate) struct Tried {
    /// How many entries the reader met (`crate::place`).
    pub(crate) entries: usize,
    /// What the kind made, or its problems.
    pub(crate) made: Result<Made, Vec<Problem>>,
}

/// A kind without its types, as the registry holds it.
pub(crate) trait Erased: Send + Sync {
    /// The name of the kind.
    fn name(&self) -> &'static str;
    /// Its files.
    fn layout(&self) -> Layout;
    /// Whether its files are personal.
    fn personal(&self) -> bool;
    /// The type of what [`Erased::load`] gives: `Loaded<K::Definition>`.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "a test of the loader holds the type")
    )]
    fn loaded_type(&self) -> TypeId;
    /// Reads the fields of a file's text and makes its definition, as a `Loaded`: the one
    /// problem of a text that does not read, or every problem of the kind's checks of one file.
    fn load(&self, text: &str, source: &Source<'_>, version: &DefinitionVersion) -> Tried;
    /// The kind's JSON Schema, for editors (`crate::schema`).
    fn schema(&self) -> schemars::Schema;
    /// The files that Hive ships of it.
    fn shipped(&self) -> &'static [Shipped];
    /// Its checks across files.
    fn check(&self, snapshot: &Snapshot, problems: &mut Vec<Problem>);
    /// Its checks across files that are kept.
    fn check_kept(&self, snapshot: &Snapshot, problems: &mut Vec<Problem>);
    /// Its checks of the files of one root against those near it.
    fn check_near(&self, near: &Near<'_>, problems: &mut Vec<Problem>);
}

struct Wrapped<K>(K);

impl<K: Kind> Erased for Wrapped<K> {
    fn name(&self) -> &'static str {
        K::NAME
    }

    fn layout(&self) -> Layout {
        self.0.layout()
    }

    fn personal(&self) -> bool {
        K::PERSONAL
    }

    fn loaded_type(&self) -> TypeId {
        TypeId::of::<Loaded<K::Definition>>()
    }

    fn load(&self, text: &str, source: &Source<'_>, version: &DefinitionVersion) -> Tried {
        let format = self.layout().format;
        let read = match crate::format::read::<K::Fields>(format, text) {
            Ok(read) => read,
            Err(unread) => {
                let message = if unread.code == Code::UnknownKey {
                    unknown_key::<K>(format, text, unread.at)
                } else {
                    unread.message
                };
                return Tried {
                    entries: unread.entries,
                    made: Err(vec![Problem::error(
                        source.shown,
                        unread.at.line,
                        unread.at.column,
                        unread.code,
                        message,
                    )]),
                };
            }
        };
        let file = FileOf {
            origin: source.origin,
            path: source.path,
            shown: source.shown,
            places: &read.places,
            body: read.body.as_deref(),
        };
        let definition = self.0.make(read.fields, &file);
        Tried {
            entries: read.places.len(),
            made: definition.map(|definition| Made {
                loaded: Arc::new(Loaded {
                    origin: source.origin.clone(),
                    path: source.path.clone(),
                    version: version.clone(),
                    definition,
                }),
                places: read.places,
            }),
        }
    }

    fn schema(&self) -> schemars::Schema {
        crate::schema::of::<K::Fields>()
    }

    fn shipped(&self) -> &'static [Shipped] {
        self.0.shipped()
    }

    fn check(&self, snapshot: &Snapshot, problems: &mut Vec<Problem>) {
        self.0.check(snapshot, problems);
    }

    fn check_kept(&self, snapshot: &Snapshot, problems: &mut Vec<Problem>) {
        self.0.check_kept(snapshot, problems);
    }

    fn check_near(&self, near: &Near<'_>, problems: &mut Vec<Problem>) {
        self.0.check_near(near, problems);
    }
}

/// The message of a key that a kind does not know, at a place of a text that its reader stopped
/// at: the keys that the kind knows where the key stands, from the schema of its fields, and never
/// the key found (decision D20).
fn unknown_key<K: Kind>(format: Format, text: &str, at: crate::place::Place) -> String {
    let above = crate::format::syntax(format, text).ok().and_then(|places| {
        places
            .path_at(at)
            .map(|path| Places::above(path).to_owned())
    });
    let schema = crate::schema::of::<K::Fields>();
    let known = above
        .map(|above| known_keys(schema.as_value(), &above))
        .unwrap_or_default();
    let named: Vec<String> = known.iter().map(|key| format!("`{key}`")).collect();
    let file = format!("{} {} file", article(K::NAME), K::NAME);
    match named.as_slice() {
        [] => format!("{}: {file} knows no key there", crate::format::UNKNOWN_KEY),
        [one] => format!("{}: {file} knows {one} there", crate::format::UNKNOWN_KEY),
        [before @ .., last] => format!(
            "{}: {file} knows {} and {last} there",
            crate::format::UNKNOWN_KEY,
            before.join(", ")
        ),
    }
}

/// The article before the name of a kind: `an` before a vowel, as in an accounts file, and `a`
/// before any other letter, as in a project file.
fn article(name: &str) -> &'static str {
    if name.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    }
}

/// The keys that a schema knows in the object at a path of the places: the names of its
/// properties, through references and alternatives, in the order of their names.
fn known_keys(root: &serde_json::Value, above: &str) -> Vec<String> {
    let mut at = vec![root];
    for name in Places::names(above) {
        at = at
            .into_iter()
            .flat_map(|schema| alternatives(root, schema, 0))
            .flat_map(|schema| below(schema, &name))
            .collect();
    }
    let keys: std::collections::BTreeSet<String> = at
        .into_iter()
        .flat_map(|schema| alternatives(root, schema, 0))
        .filter_map(|schema| schema.get("properties")?.as_object())
        .flat_map(|properties| properties.keys().cloned())
        .collect();
    keys.into_iter().collect()
}

/// A schema with its reference followed, and each of its alternatives (`anyOf`, `oneOf`,
/// `allOf`), to a depth that no schema of a kind reaches.
fn alternatives<'a>(
    root: &'a serde_json::Value,
    schema: &'a serde_json::Value,
    depth: usize,
) -> Vec<&'a serde_json::Value> {
    if depth > 32 {
        return Vec::new();
    }
    let schema = match schema.get("$ref").and_then(serde_json::Value::as_str) {
        Some(reference) => {
            let pointer = reference.strip_prefix('#').unwrap_or(reference);
            match root.pointer(pointer) {
                Some(found) => return alternatives(root, found, depth + 1),
                None => return Vec::new(),
            }
        }
        None => schema,
    };
    let mut all = vec![schema];
    for group in ["anyOf", "oneOf", "allOf"] {
        if let Some(each) = schema.get(group).and_then(serde_json::Value::as_array) {
            all.extend(
                each.iter()
                    .flat_map(|one| alternatives(root, one, depth + 1)),
            );
        }
    }
    all
}

/// The schemas of what stands at a name below a schema: a property, or each schema that a key of
/// a map may have, or the items of a list.
fn below<'a>(schema: &'a serde_json::Value, name: &Name) -> Vec<&'a serde_json::Value> {
    match name {
        Name::Key(key) => {
            if let Some(found) = schema
                .get("properties")
                .and_then(|properties| properties.get(key))
            {
                return vec![found];
            }
            let patterns = schema
                .get("patternProperties")
                .and_then(serde_json::Value::as_object)
                .into_iter()
                .flat_map(serde_json::Map::values);
            let other = schema
                .get("additionalProperties")
                .filter(|other| other.is_object());
            patterns.chain(other).collect()
        }
        Name::Item(_) => match schema.get("items") {
            Some(serde_json::Value::Array(each)) => each.iter().collect(),
            Some(items) => vec![items],
            None => Vec::new(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path below a root.
    fn path(text: &str) -> FilePath {
        FilePath::new(text).unwrap_or_else(|| panic!("{text:?} is a path"))
    }

    #[test]
    fn a_pattern_fits_its_scope_and_its_names() {
        let roles = Pattern {
            scope: Scope::Project,
            glob: "roles/*.md",
        };
        assert!(roles.fits(Scope::Project, &path("roles/reviewer.md")));
        assert!(roles.fits(Scope::Project, &path("roles/.md")));
        assert!(!roles.fits(Scope::Installation, &path("roles/reviewer.md")));
        assert!(!roles.fits(Scope::Project, &path("roles/reviewer.md~")));
        assert!(!roles.fits(Scope::Project, &path("roles/a/reviewer.md")));
        assert!(!roles.fits(Scope::Project, &path("reviewer.md")));
        // Names are compared as they are written, on every system.
        assert!(!roles.fits(Scope::Project, &path("Roles/reviewer.md")));
        assert!(!roles.fits(Scope::Project, &path("roles/reviewer.MD")));
        assert_eq!(roles.folder(), Some("roles"));

        let project = Pattern {
            scope: Scope::Project,
            glob: "project.toml",
        };
        assert!(project.fits(Scope::Project, &path("project.toml")));
        assert!(!project.fits(Scope::Project, &path("project.toml.bak")));
        assert!(!project.fits(Scope::Project, &path("a/project.toml")));
        assert_eq!(project.folder(), None);

        assert!(name_fits("a*b*c", "abc"));
        assert!(name_fits("a*b*c", "a-b-b-c"));
        assert!(!name_fits("a*a", "a"));
        assert!(name_fits("*", ""));
    }

    /// A stand-in kind whose fields hold a list of tables and an optional table.
    struct Plan;

    #[derive(serde::Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    #[expect(dead_code, reason = "read through serde alone")]
    struct PlanFields {
        title: String,
        #[serde(default)]
        step: Vec<Step>,
        limits: Option<Bounds>,
    }

    #[derive(serde::Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    #[expect(dead_code, reason = "read through serde alone")]
    struct Step {
        name: String,
        after: Option<String>,
    }

    #[derive(serde::Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    #[expect(dead_code, reason = "read through serde alone")]
    struct Bounds {
        most: Option<u32>,
    }

    impl Kind for Plan {
        type Fields = PlanFields;
        type Definition = ();
        const NAME: &'static str = "plan";

        fn layout(&self) -> Layout {
            Layout {
                format: Format::Toml,
                patterns: &[],
            }
        }

        fn make(&self, _fields: PlanFields, _file: &FileOf<'_>) -> Result<(), Vec<Problem>> {
            Ok(())
        }
    }

    #[test]
    fn an_unknown_key_is_not_repeated_and_the_keys_known_there_are_named() {
        let origin = Origin::Shipped;
        let path = path("plan.toml");
        let source = Source {
            origin: &origin,
            path: &path,
            shown: "plan.toml",
        };
        let version = crate::version::version_of("");
        let key = "Tq7Vb2Xk9Lm4Np8Rs3Wd6Yf1Hg5Jc0Ze2Ua7Ib4Ox";
        let top =
            "a key that is not known here: a plan file knows `limits`, `step` and `title` there";
        let step = "a key that is not known here: a plan file knows `after` and `name` there";
        let limits = "a key that is not known here: a plan file knows `most` there";
        for (text, line, wanted) in [
            (format!("title = \"a\"\n{key} = 1\n"), 2, top),
            (format!("title = \"a\"\n[{key}]\nx = 1\n"), 2, top),
            (
                format!("title = \"a\"\n\"`a`, expected `{key}`\" = 1\n"),
                2,
                top,
            ),
            (
                format!(
                    "title = \"a\"\n[[step]]\nname = \"b\"\n[[step]]\nname = \"c\"\n{key} = 1\n"
                ),
                6,
                step,
            ),
            (
                format!("title = \"a\"\nlimits = {{ most = 1, {key} = 2 }}\n"),
                2,
                limits,
            ),
        ] {
            let problems = Wrapped(Plan)
                .load(&text, &source, &version)
                .made
                .err()
                .unwrap_or_default();
            let said: Vec<(u32, Code, &str)> = problems
                .iter()
                .map(|problem| (problem.line, problem.code, problem.message.as_str()))
                .collect();
            assert_eq!(said, [(line, Code::UnknownKey, wanted)], "{text}");
        }
    }
}
