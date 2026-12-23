//! The types of workers that a session can call, by the files that define them ([`of`]): the model of
//! a worker whose call names none stands there (`hive_claude::versions::definition`).
//!
//! The files are read where a budget holds the work, once for one spawn and in the order of the
//! harness, which the module doc of the adapter gives with its sources:
//!
//! 1. the folder of agents of an organisation, beside its managed settings;
//! 2. the folder of agents of the folder that the session runs in, and of each folder above it up to
//!    the top of its checkout, the nearest first. A place in no checkout has its own alone. Where the
//!    folder does not lie below the checkout as the two are written, as behind a link or by a short name of
//!    Windows, each is taken by the path that the system resolves it to (`placing/files.rs`). Where it does
//!    not lie below it then either, nobody looks into those above it, and they are a place that was not read;
//! 3. the main checkout, where the top of a worktree has none of its own, and the folders that the local
//!    settings of the project add. Nobody looks into these, so where one stands, or may stand, it is a
//!    place that was not read;
//! 4. the folder of agents of the person, in the configuration folder that the session runs with.
//!
//! What a repository holds is read without following a link, since a link of it may name any place, as
//! a share of the network, which nothing here asks about. A folder that its settings add is not asked
//! for the same reason. The folder of the person is the person's own, and the one of an organisation its
//! administrator's, so their links are followed.
//!
//! **What does not read is not known**, and never passed over: a link of a repository, a file that the
//! system does not give, one that is longer than the registry reads, one that the adapter does not
//! understand, a folder that cannot be listed or that lies too deep, and what stands past the most files,
//! the most entries of any kind or the most text of a place ([`MOST_FILES`], [`MOST_ENTRIES`],
//! [`MOST_TEXT`]). So is every place of a project where nobody knows where the session runs, and the one
//! of the person where nobody knows its configuration folder. Nobody knows then which model a type has
//! that no nearer place defines, whatever the name of that type, and the caller is told how many there
//! are ([`Types::unread`]).
//!
//! **What this leaves out.**
//!
//! - A definition on the command line of the session, and a folder that its command line or the person adds
//!   while it runs. No launch of Hive gives either today.
//! - What stands above a link by which the session names its folder. The folders above are those of the path
//!   that the link leads to.
//! - What the harness loaded before a file was changed. The files are read as they stand at the call, and a
//!   session that runs may know an older text of them, by which its worker starts on another model.
//! - The variables of the environment by which the harness starts its workers on one model, such as
//!   `CLAUDE_CODE_SUBAGENT_MODEL` (`hive_claude::versions::definition`). A launch of Hive passes none, and the settings of a project may
//!   hold them.
//!
//! In each of these one worker may start on a dearer model than it was weighed by. What it spends counts by
//! the model that each of its requests names, so the worker after it is weighed by that.

use std::path::{Path, PathBuf};

use hive_claude::versions::definition::{
    self, FOLDER, Model, OF_THE_PERSON, Reading, model_of, read,
};
use hive_registry::file::{Files, Item, MOST_BYTES, MOST_DEPTH, Standing};
use hive_store::projections::tree::places::Place;
use serde_json::Value;

use super::files::resolved;

/// The local settings of a project, below a folder of it. They may name more folders that the harness
/// loads the agents of.
const LOCAL_SETTINGS: [&str; 2] = [".claude", "settings.local.json"];

/// The most files of one place that are read.
const MOST_FILES: usize = 512;

/// The most entries of one place, the folders and the files of any kind in all of its folders. The
/// reading of the place ends at the folder that has more.
const MOST_ENTRIES: usize = 4_096;

/// The bytes of the files of one place past which no other file of it is read.
const MOST_TEXT: u64 = 8 * 1024 * 1024;

/// The types that a session can call (the module doc).
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Types {
    /// What each place defines, in the order of the harness.
    places: Vec<definition::Place>,
    /// How many files, folders and places do not read.
    unread: usize,
}

impl Types {
    /// The model that a worker of a type starts on where its call names none, or `None` where each place
    /// is known, none defines the type and the harness brings none of that name.
    pub fn model(&self, kind: &str) -> Option<Model> {
        model_of(kind, &self.places)
    }

    /// How many files, folders and places of definitions do not read.
    pub fn unread(&self) -> usize {
        self.unread
    }

    /// Reads one place: the folder `at`, and the folders below it.
    fn place(&mut self, files: &dyn Files, at: PathBuf, own: bool) {
        let mut found = Vec::new();
        let (mut asked, mut entries, mut bytes) = (0, 0, 0);
        let mut folders = vec![(at, 0)];
        while let Some((folder, level)) = folders.pop() {
            let listed = if own {
                files.items(&folder)
            } else {
                files.entries(&folder)
            };
            let Ok(items) = listed else {
                self.unread += 1;
                found.push(Reading::NotKnown);
                continue;
            };
            entries += items.len();
            if entries > MOST_ENTRIES || bytes > MOST_TEXT {
                self.unread += 1;
                found.push(Reading::NotKnown);
                break;
            }
            for item in items {
                let path = folder.join(&item.name);
                if item.folder && level < MOST_DEPTH && !item.lossy {
                    folders.push((path, level + 1));
                } else if item.folder || item.link || is_markdown(&item) {
                    asked += 1;
                    let is_read = !item.folder && !item.link && !item.lossy;
                    let text = (is_read && asked <= MOST_FILES && bytes <= MOST_TEXT)
                        .then(|| text(files, &path, own))
                        .flatten();
                    bytes += text.as_ref().map_or(0, |text| text.len() as u64);
                    let reading = text.map_or(Reading::NotKnown, |text| read(&text));
                    self.unread += usize::from(reading == Reading::NotKnown);
                    found.push(reading);
                }
            }
        }
        self.places.push(definition::Place::Read(found));
    }

    /// Notes a place that stands, or may stand, and that nobody looks into.
    fn not_read(&mut self) {
        self.unread += 1;
        self.places.push(definition::Place::NotRead);
    }
}

/// Whether a file is one of Markdown, by its name.
fn is_markdown(item: &Item) -> bool {
    let ending = Path::new(&item.name).extension();
    ending.is_some_and(|ending| ending.eq_ignore_ascii_case("md"))
}

/// The text of a file, or `None` where it does not read. What is no UTF-8 in it is replaced, as it
/// stands in the text below the lines that count as a rule.
fn text(files: &dyn Files, file: &Path, own: bool) -> Option<String> {
    let bytes = if own {
        files.read(file)
    } else {
        files.read_here(file)
    };
    let bytes = bytes.ok()?;
    let whole = u64::try_from(bytes.len()).is_ok_and(|len| len <= MOST_BYTES);
    whole.then(|| String::from_utf8_lossy(&bytes).into_owned())
}

/// What stands at the path `steps` below a folder, without following a link at any step of it: where one
/// is no folder, that is what stands there.
fn below(
    files: &dyn Files,
    folder: &Path,
    steps: [&str; 2],
) -> (PathBuf, std::io::Result<Standing>) {
    let mut at = folder.to_owned();
    let mut here = Ok(Standing::Folder);
    for step in steps {
        at.push(step);
        if matches!(here, Ok(Standing::Folder)) {
            here = files.standing(&at);
        }
    }
    (at, here)
}

/// What stands at the folder of agents of a folder.
fn agents_of(files: &dyn Files, folder: &Path) -> (PathBuf, std::io::Result<Standing>) {
    below(files, folder, FOLDER)
}

/// Whether something that may hold definitions stands there, or nobody knows it.
fn may_stand(here: &std::io::Result<Standing>) -> bool {
    match here {
        Ok(Standing::Folder | Standing::Link(_)) => true,
        Ok(Standing::File(_)) => false,
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    }
}

/// Whether the local settings of a folder add a folder, or may add one.
fn adds_folders(files: &dyn Files, folder: &Path) -> bool {
    let (at, here) = below(files, folder, LOCAL_SETTINGS);
    let is_file = matches!(here, Ok(Standing::File(_)));
    if !is_file {
        return may_stand(&here);
    }
    let text = files.read_here(&at).ok();
    let settings = text.and_then(|text| serde_json::from_slice::<Value>(&text).ok());
    settings.is_none_or(|settings| {
        let added = settings.pointer("/permissions/additionalDirectories");
        added.is_some_and(|added| added.as_array().is_none_or(|added| !added.is_empty()))
    })
}

/// The main checkout of the repository of a place in a worktree whose top is `top`, or `None` where the
/// place is in the main checkout itself, or the repository has none.
fn behind<'a>(place: &'a Place, top: &Path) -> Option<&'a Path> {
    let common = Path::new(place.repository.as_ref()?.as_str());
    let main = common.parent().filter(|_| common.ends_with(".git"))?;
    (main != top).then_some(main)
}

/// The types that a session in `place` can call, whose configuration folder is `config`, each `None`
/// where nobody knows it. `managed` are the folders in which an organisation keeps its settings here.
pub fn of(
    files: &dyn Files,
    place: Option<&Place>,
    config: Option<&Path>,
    managed: &[PathBuf],
) -> Types {
    let mut types = Types::default();
    for folder in managed {
        let mut at = folder.clone();
        at.extend(FOLDER);
        types.place(files, at, true);
    }
    if let Some(place) = place {
        let mut folder = PathBuf::from(place.folder.as_str());
        let top = place.checkout.as_ref();
        let mut top = top.map_or_else(|| folder.clone(), |top| PathBuf::from(top.as_str()));
        if !folder.starts_with(&top) {
            (folder, top) = (resolved(files, &folder), resolved(files, &top));
        }
        let is_below = folder.starts_with(&top);
        let folder = folder.as_path();
        let top = if is_below { top.as_path() } else { folder };
        let main = behind(place, top);
        let mut is_at_top = false;
        for above in (folder.ancestors()).take_while(|above| above.starts_with(top)) {
            let (at, here) = agents_of(files, above);
            is_at_top = may_stand(&here);
            match here {
                Ok(Standing::Folder) => types.place(files, at, false),
                _ if is_at_top => types.not_read(),
                _ => {}
            }
        }
        let behind = main.is_some_and(|main| !is_at_top && may_stand(&agents_of(files, main).1));
        if behind || !is_below {
            types.not_read();
        }
        if ([folder, top].into_iter().chain(main)).any(|one| adds_folders(files, one)) {
            types.not_read();
        }
    } else {
        types.not_read();
    }
    match config {
        Some(config) => types.place(files, config.join(OF_THE_PERSON), true),
        None => types.not_read(),
    }
    types
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use hive_core::id::{NodeId, RANDOM_BYTES};
    use hive_core::place::Folder;
    use hive_core::placement::DialSetting;
    use hive_core::time::Timestamp;
    use hive_registry::file::{Disk, Memory, Stamp};
    use hive_testkit::runner::home::Home;
    use proptest::prelude::*;

    use super::*;

    /// Where the rules are stated.
    const RULES: &str = "the module doc of crates/hive/src/daemon/placing/types.rs";

    fn named(text: &str) -> Option<Model> {
        let model = DialSetting::from_reported(text).expect("a model of a test");
        Some(Model::Named(model))
    }

    /// The folders of a test.
    struct Folders(Home);

    impl Folders {
        fn new(name: &str) -> Self {
            Self(Home::new(name).expect("a home of the test"))
        }

        fn at(&self, path: &str) -> PathBuf {
            self.0.folder().join(path)
        }

        fn writes(&self, path: &str, text: &str) {
            let file = self.at(path);
            let above = file.parent().expect("a file stands in a folder");
            std::fs::create_dir_all(above).expect("the folders of a file of a test");
            std::fs::write(&file, text).expect("a file of a test");
        }

        /// Writes a definition of the type `name` that names `model` to `path`.
        fn defines(&self, path: &str, name: &str, model: &str) {
            let text = format!("---\nname: {name}\ndescription: Of a test.\nmodel: {model}\n---\n");
            self.writes(path, &text);
        }

        /// The place of a session in the folder `folder` of the checkout `checkout`.
        fn place(&self, folder: &str, checkout: Option<&str>) -> Place {
            let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
            let node = NodeId::new(at, [0x11; RANDOM_BYTES]);
            let of = |path: &str| {
                let at = self.at(path);
                std::fs::create_dir_all(&at).expect("a folder of a test");
                Folder::new(at.display().to_string()).expect("a folder")
            };
            let folder = of(folder);
            Place {
                node,
                key: folder.as_str().to_owned(),
                workspace: folder.workspace(node),
                folder,
                resolved: true,
                checkout: checkout.map(of),
                repository: None,
            }
        }

        fn types(&self, place: Option<&Place>) -> Types {
            of(
                &Disk,
                place,
                Some(&self.at("config")),
                &[self.at("managed")],
            )
        }
    }

    #[test]
    fn the_folder_nearest_to_the_session_counts_first_and_the_one_of_the_person_last() {
        let folders = Folders::new("types-order");
        folders.defines("config/agents/a.md", "reviewer", "opus");
        folders.defines("config/agents/b.md", "tester", "opus");
        folders.defines("config/agents/deep/below/c.md", "writer", "opus");
        folders.defines("config/agents/explore.md", "Explore", "opus");
        folders.defines("config/agents/no.txt", "other", "opus");
        folders.defines("shop/.claude/agents/any-name.md", "reviewer", "sonnet");
        folders.defines("shop/.claude/agents/of/tester.MD", "tester", "sonnet");
        folders.defines("shop/web/.claude/agents/reviewer.md", "reviewer", "haiku");
        folders.defines("shop/web/src/keep.md", "nobody", "opus");
        // What stands above the checkout or beside the way to it is none of the session's.
        folders.defines(".claude/agents/above.md", "above", "opus");
        folders.defines("shop/api/.claude/agents/beside.md", "beside", "opus");
        let deep = folders.place("shop/web/src", Some("shop"));
        let top = folders.place("shop", Some("shop"));
        let alone = folders.place("shop/web", None);
        for (place, kind, wanted) in [
            (Some(&deep), "reviewer", named("haiku")),
            (Some(&deep), "tester", named("sonnet")),
            (Some(&deep), "writer", named("opus")),
            (Some(&deep), "Explore", named("opus")),
            (Some(&deep), "Plan", Some(Model::OfTheAgent)),
            (Some(&deep), "other", None),
            (Some(&deep), "nobody", None),
            (Some(&deep), "above", None),
            (Some(&deep), "beside", None),
            (Some(&top), "reviewer", named("sonnet")),
            // A place in no checkout has its own folder alone.
            (Some(&alone), "reviewer", named("haiku")),
            (Some(&alone), "tester", named("opus")),
        ] {
            let types = folders.types(place);
            assert_eq!(types.model(kind), wanted, "{place:?} {kind}: {RULES}");
            assert_eq!(types.unread(), 0, "{place:?}: {RULES}");
        }
        let config = folders.at("config");
        for (case, place, config) in [
            ("the place", None, Some(config.as_path())),
            ("the configuration folder", Some(&top), None),
        ] {
            let types = of(&Disk, place, config, &[]);
            assert_eq!(
                types.model("Plan"),
                Some(Model::Unclear),
                "nobody knows {case}: {RULES}"
            );
            assert_eq!(types.unread(), 1, "nobody knows {case}: {RULES}");
        }
        // One of the organisation stands over every other.
        folders.defines("managed/.claude/agents/a.md", "reviewer", "opus");
        assert_eq!(
            folders.types(Some(&deep)).model("reviewer"),
            named("opus"),
            "{RULES}"
        );
    }

    /// In each case the person has the type on a cheaper model, which may be another's than the one that
    /// the harness starts.
    #[test]
    fn a_file_that_does_not_read_is_counted_and_no_place_after_it_answers_for_it() {
        let folders = Folders::new("types-unread");
        let long = usize::try_from(MOST_BYTES).expect("a length") + 1;
        let long = format!(
            "---\nname: tester\ndescription: Long.\n---\n{}",
            "a".repeat(long)
        );
        for name in ["reviewer", "writer"] {
            folders.defines(&format!("config/agents/{name}.md"), name, "haiku");
        }
        let known = named("haiku");
        let head = "name: reviewer\ndescription: Of a test.\nmodel: haiku";
        for (checkout, text) in [
            ("long", long),
            ("form", format!("---\n{head}\ntools: [Read\n---\n")),
        ] {
            folders.writes(&format!("{checkout}/.claude/agents/one.md"), &text);
            let types = folders.types(Some(&folders.place(checkout, Some(checkout))));
            for kind in ["reviewer", "writer", "Plan", "nobody"] {
                let model = types.model(kind);
                assert_eq!(model, Some(Model::Unclear), "{checkout} {kind}: {RULES}");
            }
            assert_eq!(types.unread(), 1, "{checkout}: {RULES}");
        }
        // The harness takes this one for no definition, so nothing is said of it.
        folders.writes("shop/.claude/agents/readme.md", "# The agents\n");
        let types = folders.types(Some(&folders.place("shop", Some("shop"))));
        assert_eq!(
            (types.model("reviewer"), types.unread()),
            (known, 0),
            "{RULES}"
        );
    }

    #[test]
    fn the_main_checkout_and_the_folders_that_the_settings_add_are_places_that_nobody_read() {
        let folders = Folders::new("types-other");
        folders.defines("config/agents/a.md", "reviewer", "haiku");
        folders.defines("tree/web/.claude/agents/a.md", "tester", "haiku");
        folders.writes("main/.git/HEAD", "ref: refs/heads/main\n");
        let worktree = || {
            let git = folders.at("main/.git").display().to_string();
            Place {
                repository: Some(Folder::new(git).expect("a folder")),
                ..folders.place("tree/web", Some("tree"))
            }
        };
        let is_read = |place: &Place, wanted: bool, case: &str| {
            let types = folders.types(Some(place));
            let reviewer = if wanted {
                named("haiku")
            } else {
                Some(Model::Unclear)
            };
            assert_eq!(types.model("reviewer"), reviewer, "{case}: {RULES}");
            assert_eq!(types.unread(), usize::from(!wanted), "{case}: {RULES}");
            // What a nearer place defines is known all the same.
            assert_eq!(types.model("tester"), named("haiku"), "{case}: {RULES}");
        };
        is_read(&worktree(), true, "the main checkout has none");
        folders.defines("main/.claude/agents/a.md", "reviewer", "opus");
        is_read(&worktree(), false, "the main checkout has one");
        folders.defines("tree/.claude/agents/b.md", "writer", "opus");
        is_read(&worktree(), true, "the worktree has its own");
        for (settings, wanted) in [
            (
                r#"{"permissions":{"allow":["Read"],"additionalDirectories":[]}}"#,
                true,
            ),
            (
                r#"{"permissions":{"additionalDirectories":["../other"]}}"#,
                false,
            ),
            (r#"{"permissions":"#, false),
        ] {
            for folder in ["tree/web", "tree", "main"] {
                let file = format!("{folder}/.claude/settings.local.json");
                folders.writes(&file, settings);
                is_read(&worktree(), wanted, &format!("{folder} {settings}"));
                std::fs::remove_file(folders.at(&file)).expect("a file of a test");
            }
        }
    }

    /// Makes a link at `at` to a folder. On Windows it is a junction, which every person may make.
    fn links(to: &Path, at: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(to, at).expect("a link of a test");
        #[cfg(windows)]
        {
            // The command reads a `/` as the start of a switch.
            let plain = |path: &Path| -> PathBuf { path.components().collect() };
            let mut command = std::process::Command::new("cmd");
            command.args(["/C", "mklink", "/J"]);
            let made = command.arg(plain(at)).arg(plain(to)).output();
            let made = made.expect("the command of a test runs");
            assert!(made.status.success(), "a junction is made: {made:?}");
        }
    }

    /// Git names the checkout by its path, and the session its folder by another one, as by a link above it.
    #[test]
    fn a_folder_that_is_spelled_by_another_path_than_its_checkout_has_the_definitions_above_it() {
        let folders = Folders::new("types-spelled");
        folders.defines("config/agents/a.md", "writer", "haiku");
        folders.defines("shop/.claude/agents/a.md", "reviewer", "opus");
        folders.defines("shop/web/.claude/agents/a.md", "tester", "sonnet");
        links(&folders.at("shop"), &folders.at("by"));
        for spelled in ["shop/web/src", "by/web/src", "config/../shop/web/src"] {
            let types = folders.types(Some(&folders.place(spelled, Some("shop"))));
            for (kind, model) in [
                ("tester", "sonnet"),
                ("reviewer", "opus"),
                ("writer", "haiku"),
            ] {
                assert_eq!(types.model(kind), named(model), "{spelled} {kind}: {RULES}");
            }
            assert_eq!(types.unread(), 0, "{spelled}: {RULES}");
        }
    }

    #[test]
    fn what_stands_above_a_folder_that_is_not_below_its_checkout_is_not_known() {
        let folders = Folders::new("types-not-below");
        folders.defines("behind/.claude/agents/one.md", "reviewer", "haiku");
        folders.defines("config/agents/two.md", "tester", "haiku");
        let types = folders.types(Some(&folders.place("behind", Some("shop"))));
        assert_eq!(types.model("reviewer"), named("haiku"), "{RULES}");
        assert_eq!(types.model("tester"), Some(Model::Unclear), "{RULES}");
        assert_eq!(types.unread(), 1, "{RULES}");
    }

    #[test]
    fn no_more_than_the_most_files_of_a_place_are_read() {
        let folders = Folders::new("types-many");
        for n in 0..=MOST_FILES {
            folders.defines(
                &format!("config/agents/{n:04}.md"),
                &format!("t{n}"),
                "haiku",
            );
        }
        let types = folders.types(Some(&folders.place("shop", Some("shop"))));
        let past = types.model(&format!("t{MOST_FILES}"));
        assert_eq!(past, Some(Model::Unclear), "{RULES}");
        assert_eq!(types.unread(), 1, "{RULES}");
    }

    #[test]
    fn the_reading_of_a_place_ends_past_the_most_entries_and_past_the_most_text() {
        let agents = Path::new("agents");
        let one = "---\nname: reviewer\ndescription: One.\nmodel: haiku\n---\n";
        let most = usize::try_from(MOST_BYTES).expect("a length");
        let long = format!("{one}{}", "a".repeat(most - one.len()));
        let texts = usize::try_from(MOST_TEXT / MOST_BYTES).expect("a count");
        for (case, others, text, unread) in [
            ("the most entries", MOST_ENTRIES - 1, None, 0),
            ("one entry more", MOST_ENTRIES, None, 1),
            (
                "the most text, and the file that passes it",
                texts,
                Some(long.as_str()),
                0,
            ),
            ("one file more", texts + 1, Some(long.as_str()), 1),
        ] {
            let files = Memory::new();
            files.write(&agents.join("a.md"), text.unwrap_or(one).as_bytes());
            for n in 0..others {
                let (ending, bytes) =
                    text.map_or(("txt", &b""[..]), |text| ("md", text.as_bytes()));
                files.write(&agents.join(format!("b{n}.{ending}")), bytes);
            }
            let mut types = Types::default();
            types.place(&files, agents.to_owned(), false);
            assert_eq!(types.unread(), unread, "{case}: {RULES}");
            let tester = (unread > 0).then_some(Model::Unclear);
            assert_eq!(types.model("tester"), tester, "{case}: {RULES}");
        }
    }

    /// What a folder of a drawn project holds.
    #[derive(Clone, Debug)]
    enum Drawn {
        /// A definition that reads.
        Defines,
        /// A file with another ending.
        Other,
        /// A definition that the system does not give.
        Closed,
        /// A definition, or a folder of one, whose name is no UTF-8. At the path that its name shows as
        /// stands one that reads.
        Lossy(bool),
        /// A link of any name.
        Link(bool),
        /// A folder that does not list.
        ClosedFolder,
        Folder(Vec<Drawn>),
        /// So many folders in each other, the last with a definition.
        Deep(usize),
    }

    fn drawn() -> impl Strategy<Value = Drawn> {
        let one = prop_oneof![
            4 => Just(Drawn::Defines),
            2 => Just(Drawn::Other),
            1 => Just(Drawn::Closed),
            1 => any::<bool>().prop_map(Drawn::Lossy),
            1 => any::<bool>().prop_map(Drawn::Link),
            1 => Just(Drawn::ClosedFolder),
            1 => (MOST_DEPTH - 2..=MOST_DEPTH + 1).prop_map(Drawn::Deep),
        ];
        one.prop_recursive(3, 24, 4, |one| {
            prop::collection::vec(one, 0..4).prop_map(Drawn::Folder)
        })
    }

    /// Files as they are drawn, of which some do not read.
    #[derive(Default)]
    struct Shelf {
        folders: BTreeMap<PathBuf, Option<Vec<Item>>>,
        files: BTreeMap<PathBuf, Option<String>>,
        /// The paths that nobody may look at.
        closed: BTreeSet<PathBuf>,
        /// How many definitions, folders and places nobody read.
        unread: usize,
    }

    impl Shelf {
        /// Puts what was drawn into the folder `at`, which lies `level` folders below the one of a place.
        fn puts(&mut self, at: &Path, level: usize, drawn: &[Drawn]) {
            let mut items = Vec::new();
            for (n, one) in drawn.iter().enumerate() {
                let folder = |lossy, link| (format!("f{n}"), lossy, link, true);
                let file =
                    |ending: &str, lossy, link| (format!("f{n}.{ending}"), lossy, link, false);
                let (name, lossy, link, is_folder) = match one {
                    Drawn::Defines | Drawn::Closed => file("md", false, false),
                    Drawn::Other => file("txt", false, false),
                    Drawn::Lossy(true) => folder(true, false),
                    Drawn::Lossy(false) => file("md", true, false),
                    Drawn::Link(true) => (format!("f{n}"), false, true, false),
                    Drawn::Link(false) => file("md", false, true),
                    Drawn::ClosedFolder | Drawn::Folder(_) | Drawn::Deep(_) => folder(false, false),
                };
                let path = at.join(&name);
                let text = "---\nname: known\ndescription: Of a test.\nmodel: haiku\n---\n";
                match one {
                    Drawn::Defines | Drawn::Other | Drawn::Lossy(false) | Drawn::Link(_) => {
                        self.files.insert(path.clone(), Some(text.to_owned()));
                    }
                    Drawn::Closed => {
                        self.files.insert(path.clone(), None);
                    }
                    Drawn::Lossy(true) => self.puts(&path, level + 1, &[]),
                    Drawn::ClosedFolder => {
                        self.folders.insert(path.clone(), None);
                    }
                    Drawn::Folder(of) => self.puts(&path, level + 1, of),
                    Drawn::Deep(1) => self.puts(&path, level + 1, &[Drawn::Defines]),
                    Drawn::Deep(more) => self.puts(&path, level + 1, &[Drawn::Deep(more - 1)]),
                }
                // One that lies too deep is one place that nobody read, whatever stands below it.
                let is_reached = level <= MOST_DEPTH;
                let is_unread = match one {
                    Drawn::Defines | Drawn::Other => false,
                    Drawn::Closed | Drawn::Lossy(_) | Drawn::Link(_) | Drawn::ClosedFolder => true,
                    Drawn::Folder(_) | Drawn::Deep(_) => level == MOST_DEPTH,
                };
                self.unread += usize::from(is_reached && is_unread);
                items.push(Item {
                    name,
                    lossy,
                    link,
                    folder: is_folder,
                    stamp: None,
                });
            }
            self.folders.insert(at.to_owned(), Some(items));
        }
    }

    impl Files for Shelf {
        fn items(&self, folder: &Path) -> std::io::Result<Vec<Item>> {
            match self.folders.get(folder) {
                Some(Some(items)) => Ok(items.clone()),
                Some(None) => Err(std::io::ErrorKind::PermissionDenied.into()),
                None => Ok(Vec::new()),
            }
        }

        fn stamp(&self, file: &Path) -> std::io::Result<Option<Stamp>> {
            if self.closed.contains(file) {
                return Err(std::io::ErrorKind::PermissionDenied.into());
            }
            Ok(self.files.contains_key(file).then_some(Stamp {
                len: 0,
                modified: None,
                identity: None,
            }))
        }

        fn read(&self, file: &Path) -> std::io::Result<Vec<u8>> {
            let text = self.files.get(file).cloned().flatten();
            let text = text.ok_or(std::io::ErrorKind::PermissionDenied)?;
            Ok(text.into_bytes())
        }

        fn canonical(&self, path: &Path) -> std::io::Result<PathBuf> {
            Ok(path.to_owned())
        }
    }

    /// The local settings of a drawn project, and whether they may add a folder.
    const SETTINGS: [(&str, bool); 6] = [
        ("{}", false),
        (r#"{"permissions":{"allow":[]}}"#, false),
        (r#"{"permissions":{"additionalDirectories":[]}}"#, false),
        (
            r#"{"permissions":{"additionalDirectories":["../other"]}}"#,
            true,
        ),
        (
            r#"{"permissions":{"additionalDirectories":"../other"}}"#,
            true,
        ),
        ("{", true),
    ];

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        /// A type that no definition names is known to be none only where each place was read whole.
        #[test]
        fn each_definition_that_nobody_read_is_counted_and_makes_the_other_types_unknown(
            drawn in prop::collection::vec(drawn(), 0..5),
            settings in prop::option::of(prop::sample::select(SETTINGS.to_vec())),
            closed in prop::option::weighted(0.3, prop::sample::select(vec!["agents", "settings.local.json"])),
        ) {
            let folder = Path::new(if cfg!(windows) { r"C:\shop" } else { "/shop" });
            let text = Folder::new(folder.display().to_string()).expect("a folder");
            let node = NodeId::new(Timestamp::MIN, [0x11; RANDOM_BYTES]);
            let place = Place {
                node,
                key: text.as_str().to_owned(),
                workspace: text.workspace(node),
                folder: text,
                resolved: true,
                checkout: None,
                repository: None,
            };
            let mut shelf = Shelf::default();
            let below = folder.join(".claude");
            let is_closed = |name: &str| closed == Some(name);
            if is_closed("agents") {
                shelf.unread += 1;
            } else {
                shelf.puts(&below.join("agents"), 0, &drawn);
            }
            shelf.folders.insert(below.clone(), Some(vec![Item {
                name: "agents".to_owned(),
                lossy: false,
                link: false,
                folder: true,
                stamp: None,
            }]));
            if let Some((text, adds)) = settings {
                let file = below.join("settings.local.json");
                shelf.files.insert(file, Some(text.to_owned()));
                shelf.unread += usize::from(adds && !is_closed("settings.local.json"));
            }
            shelf.unread += usize::from(is_closed("settings.local.json"));
            shelf.closed.extend(closed.map(|name| below.join(name)));
            let config = folder.join("config");
            let types = of(&shelf, Some(&place), Some(&config), &[]);
            prop_assert_eq!(types.unread(), shelf.unread, "{}", RULES);
            let of_none = (shelf.unread > 0).then_some(Model::Unclear);
            prop_assert_eq!(types.model("nobody"), of_none, "{}", RULES);
        }
    }

    /// On Windows a link is made only by a person whom the system allows it.
    #[cfg(unix)]
    #[test]
    fn a_link_of_a_repository_is_not_followed_and_one_of_the_person_is() {
        use std::os::unix::fs::symlink;
        let folders = Folders::new("types-links");
        folders.defines("elsewhere/one.md", "reviewer", "haiku");
        std::fs::create_dir_all(folders.at("shop/.claude/agents")).expect("a folder");
        std::fs::create_dir_all(folders.at("other/.claude")).expect("a folder");
        std::fs::create_dir_all(folders.at("config")).expect("a folder");
        let link = |to: &str, at: &str| {
            symlink(folders.at(to), folders.at(at)).expect("a link of a test");
        };
        link("elsewhere/one.md", "shop/.claude/agents/one.md");
        link("elsewhere", "shop/.claude/agents/deep");
        link("elsewhere", "other/.claude/agents");
        for (checkout, unread) in [("shop", 2), ("other", 1)] {
            let types = folders.types(Some(&folders.place(checkout, Some(checkout))));
            assert_eq!(
                types.model("reviewer"),
                Some(Model::Unclear),
                "{checkout}: {RULES}"
            );
            assert_eq!(types.unread(), unread, "{checkout}: {RULES}");
        }
        // The folder above is a link itself: neither its agents nor its settings are looked into.
        folders.writes("aside/settings.local.json", "{}");
        std::fs::create_dir_all(folders.at("whole")).expect("a folder");
        link("aside", "whole/.claude");
        let types = folders.types(Some(&folders.place("whole", Some("whole"))));
        assert_eq!(
            (types.model("reviewer"), types.unread()),
            (Some(Model::Unclear), 2),
            "{RULES}"
        );
        link("elsewhere", "config/agents");
        let types = folders.types(Some(&folders.place("plain", Some("plain"))));
        assert_eq!(types.model("reviewer"), named("haiku"), "{RULES}");
        assert_eq!(types.unread(), 0, "{RULES}");
    }
}
