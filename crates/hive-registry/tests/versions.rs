//! Versions (step 3, layer `integration`): a file that changes while a run is in progress leaves
//! that run on its old version, shown by its hash on the events.
//!
//! The test adds a stand-in kind of the test's own through the interface of step 7, a template of
//! one name in `templates/*.yaml`, since the event of a template that ran is the frozen event that
//! carries the version of a definition (`hive_core::event::template::Ran`). With files in memory
//! and the simulated clock, a run takes the snapshot, the file changes, a scan makes a new
//! snapshot, and the event that the run then writes from its snapshot carries the old hash, while a
//! run that starts after the scan carries the new one. The events are made and read back as JSON;
//! no daemon and no store are needed.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use hive_core::clock::{Clock, SimulatedClock};
use hive_core::event::template::{Point, Position, Ran, Rung, UseOutcome};
use hive_core::name::TemplateName;
use hive_core::plan::DefinitionVersion;
use hive_core::time::{Duration, Timestamp};
use hive_registry::file::{Memory, Scope};
use hive_registry::format::Format;
use hive_registry::kind::{FileOf, Kind, Kinds, Layout, Pattern};
use hive_registry::problem::{Code, Problem};
use hive_registry::registry::{FileChange, Registry, Snapshot, load};
use hive_registry::version::{SCAN_EVERY_MS, VERIFY_EVERY, version_of};
use schemars::JsonSchema;
use serde::Deserialize;

/// A stand-in for the template kind of B46: `templates/*.yaml` in both scopes, named by its stem,
/// with a description.
struct TemplateKind;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct TemplateFields {
    description: String,
}

/// A template: its name and its description.
#[derive(Clone, PartialEq, Debug)]
struct Template {
    name: TemplateName,
    description: String,
}

const TEMPLATE_PATTERNS: &[Pattern] = &[
    Pattern {
        scope: Scope::Installation,
        glob: "templates/*.yaml",
    },
    Pattern {
        scope: Scope::Project,
        glob: "templates/*.yaml",
    },
];

impl Kind for TemplateKind {
    type Fields = TemplateFields;
    type Definition = Template;
    const NAME: &'static str = "template";

    fn layout(&self) -> Layout {
        Layout {
            format: Format::Yaml,
            patterns: TEMPLATE_PATTERNS,
        }
    }

    fn make(&self, fields: TemplateFields, file: &FileOf<'_>) -> Result<Template, Vec<Problem>> {
        let name = file.path.stem().parse::<TemplateName>().map_err(|_| {
            vec![file.problem(
                "",
                Code::WrongValue,
                "the name of the file is the name of a template",
            )]
        })?;
        Ok(Template {
            name,
            description: fields.description,
        })
    }
}

/// The kinds of the tests.
fn kinds() -> Kinds {
    Kinds::new().with(TemplateKind)
}

/// The home of the tests.
fn home() -> PathBuf {
    PathBuf::from("home")
}

/// The file of the template `second-opinion` in the home.
fn template_file() -> PathBuf {
    home().join("templates").join("second-opinion.yaml")
}

/// A clock that stands at a time of the tests.
fn clock() -> SimulatedClock {
    let start = Timestamp::from_unix_millis(1_767_225_600_000)
        .unwrap_or_else(|error| panic!("a time of the tests: {error:?}"));
    SimulatedClock::new(start)
}

/// The time between two scans.
fn every_scan() -> Duration {
    Duration::from_millis(SCAN_EVERY_MS).unwrap_or_else(|error| panic!("{error:?}"))
}

/// The version of the template `second-opinion` in a snapshot.
fn version_in(snapshot: &Snapshot) -> DefinitionVersion {
    let all = snapshot.all::<TemplateKind>();
    assert_eq!(all.len(), 1, "one template is loaded");
    all[0].version.clone()
}

/// The event that a run writes when the template `second-opinion` of its snapshot ran, as the
/// JSON it is stored as, read back.
fn ran_from(snapshot: &Snapshot) -> Ran {
    let all = snapshot.all::<TemplateKind>();
    let template = &all[0];
    let point = Point::try_from("agent.says_done".to_owned())
        .unwrap_or_else(|error| panic!("a point: {error:?}"));
    let ran = Ran {
        template: template.definition.name.clone(),
        version: template.version.clone(),
        at: Position::Point { point },
        outcome: UseOutcome::Answered,
        rung: Rung::Code,
        agent: None,
        outputs: Vec::new(),
        took: Duration::from_millis(1_200).unwrap_or_else(|error| panic!("{error:?}")),
    };
    let json = serde_json::to_string(&ran).unwrap_or_else(|error| panic!("{error}"));
    serde_json::from_str(&json).unwrap_or_else(|error| panic!("{error}: {json}"))
}

#[test]
fn a_run_keeps_the_version_it_started_with() {
    let memory = Memory::new();
    let first = "description: asks a second model\n";
    let second = "description: asks a second model, and a third where they differ\n";
    memory.write(&template_file(), first.as_bytes());
    let clock = clock();
    let mut registry = Registry::new(kinds(), &home());
    registry.load(&memory, clock.now());

    // A run starts, and keeps the snapshot it started on.
    let run = registry.current();
    assert_eq!(version_in(&run), version_of(first));

    // The file changes while the run is in progress, and the next scan finds it.
    memory.write(&template_file(), second.as_bytes());
    let at = clock.advance(every_scan());
    assert_eq!(registry.next_scan(), at);
    let changed = registry
        .scan(&memory, at)
        .unwrap_or_else(|| panic!("a scan after a change makes a new snapshot"));
    assert_eq!(changed.files.len(), 1);
    assert!(
        changed.files[0]
            .file
            .replace('\\', "/")
            .ends_with("home/templates/second-opinion.yaml")
    );
    assert_eq!(changed.files[0].before, Some(version_of(first)));
    assert_eq!(changed.files[0].after, Some(version_of(second)));
    assert!(Arc::ptr_eq(&changed.snapshot, &registry.current()));

    // The run writes its event from the snapshot it started on: the old hash.
    let ran = ran_from(&run);
    assert_eq!(ran.version, version_of(first));
    assert_eq!(ran.template.as_str(), "second-opinion");
    assert_eq!(
        run.all::<TemplateKind>()[0].definition.description,
        "asks a second model"
    );

    // A run that starts after the scan writes the new hash.
    let later = ran_from(&registry.current());
    assert_eq!(later.version, version_of(second));
    assert_ne!(ran.version, later.version);
}

#[test]
fn one_text_has_one_version_on_every_system() {
    let text = "description: asks a second model\n";
    // The hash of the text, as `sha256sum` gives it, the same on every system that checks it.
    assert_eq!(
        version_of(text).as_str(),
        "sha256:15138ecf462956b88e2ceb525b4bc8efcbe20187fd56594616525e58e395fd0c"
    );
    // A checkout on Windows gives CR LF, and an editor may write a byte order mark: the file has
    // the version of the text with LF alone, through the loader and through a registry alike.
    for bytes in [
        text.as_bytes().to_vec(),
        text.replace('\n', "\r\n").into_bytes(),
        [b"\xEF\xBB\xBF".as_slice(), text.as_bytes()].concat(),
        [
            b"\xEF\xBB\xBF".as_slice(),
            text.replace('\n', "\r\n").as_bytes(),
        ]
        .concat(),
    ] {
        let memory = Memory::new();
        memory.write(&template_file(), &bytes);
        let snapshot = load(
            &kinds(),
            &[hive_registry::file::Root::Home(home())],
            &memory,
        );
        assert_eq!(snapshot.problems(), []);
        assert_eq!(version_in(&snapshot), version_of(text));
        let mut registry = Registry::new(kinds(), &home());
        assert_eq!(
            version_in(&registry.load(&memory, clock().now())),
            version_of(text)
        );
    }
}

#[test]
fn a_file_that_stops_loading_keeps_its_last_good_version() {
    let memory = Memory::new();
    let good = "description: asks a second model\n";
    memory.write(&template_file(), good.as_bytes());
    let clock = clock();
    let mut registry = Registry::new(kinds(), &home());
    registry.load(&memory, clock.now());
    let held = registry.current();

    // Half a save: the file no longer reads. The snapshot keeps the definition and the version it
    // had, and holds the problem.
    memory.write(&template_file(), b"description: [asks\n");
    let changed = registry
        .scan(&memory, clock.advance(every_scan()))
        .unwrap_or_else(|| panic!("a problem that appears makes a new snapshot"));
    assert_eq!(changed.files, [], "the version of the file did not change");
    let snapshot = registry.current();
    assert_eq!(version_in(&snapshot), version_of(good));
    assert_eq!(
        snapshot.all::<TemplateKind>()[0].definition.description,
        "asks a second model"
    );
    let codes: Vec<Code> = snapshot
        .problems()
        .iter()
        .map(|problem| problem.code)
        .collect();
    assert_eq!(codes, [Code::Syntax]);
    assert_eq!(held.problems(), []);

    // Another broken text keeps it still, and the full reading too.
    memory.write(&template_file(), b"colour: red\n");
    for _ in 0..VERIFY_EVERY {
        registry.scan(&memory, clock.advance(every_scan()));
    }
    let snapshot = registry.current();
    assert_eq!(version_in(&snapshot), version_of(good));
    let codes: Vec<Code> = snapshot
        .problems()
        .iter()
        .map(|problem| problem.code)
        .collect();
    assert_eq!(codes, [Code::UnknownKey]);

    // The file loads again with a new text: its new version.
    let fixed = "description: asks a second model, fixed\n";
    memory.write(&template_file(), fixed.as_bytes());
    let changed = registry
        .scan(&memory, clock.advance(every_scan()))
        .unwrap_or_else(|| panic!("a new version makes a new snapshot"));
    assert_eq!(changed.files.len(), 1);
    assert_eq!(changed.files[0].before, Some(version_of(good)));
    assert_eq!(changed.files[0].after, Some(version_of(fixed)));
    assert_eq!(changed.snapshot.problems(), []);

    // It breaks again and goes: the version goes with it.
    memory.write(&template_file(), b"description: [\n");
    registry.scan(&memory, clock.advance(every_scan()));
    assert_eq!(version_in(&registry.current()), version_of(fixed));
    memory.remove(&template_file());
    let changed = registry
        .scan(&memory, clock.advance(every_scan()))
        .unwrap_or_else(|| panic!("a file that went makes a new snapshot"));
    assert_eq!(
        changed
            .files
            .iter()
            .map(|change| (change.before.clone(), change.after.clone()))
            .collect::<Vec<_>>(),
        [(Some(version_of(fixed)), None)]
    );
    assert_eq!(changed.snapshot.all::<TemplateKind>().len(), 0);
    assert_eq!(changed.snapshot.problems(), []);

    // A file that never loaded is left out, and its problem is said.
    memory.write(&template_file(), b"description: [\n");
    let changed = registry
        .scan(&memory, clock.advance(every_scan()))
        .unwrap_or_else(|| panic!("a new problem makes a new snapshot"));
    assert_eq!(changed.files, Vec::<FileChange>::new());
    assert_eq!(changed.snapshot.all::<TemplateKind>().len(), 0);
    assert_eq!(changed.snapshot.problems().len(), 1);
}

#[test]
fn a_scan_that_finds_no_change_makes_no_snapshot() {
    let memory = Memory::new();
    let text = "description: asks a second model\n";
    memory.write(&template_file(), text.as_bytes());
    memory.write(
        &Path::new("work")
            .join("app")
            .join(".hive")
            .join("templates")
            .join("review.yaml"),
        b"description: reviews a change\n",
    );
    let clock = clock();
    let mut registry = Registry::new(kinds(), &home());
    let loaded = registry.load(&memory, clock.now());
    assert_eq!(
        registry.next_scan(),
        clock
            .now()
            .checked_add(every_scan())
            .unwrap_or(Timestamp::MAX)
    );
    let with_repository = registry.add_repository(&Path::new("work").join("app"), &memory);
    assert_eq!(with_repository.all::<TemplateKind>().len(), 2);
    assert!(!Arc::ptr_eq(&loaded, &with_repository));
    // A repository that is a root already is not loaded again.
    let again = registry.add_repository(&Path::new("work").join("app"), &memory);
    assert!(Arc::ptr_eq(&with_repository, &again));
    assert_eq!(registry.repositories(), [Path::new("work").join("app")]);

    // Scans with nothing changed, the full reading among them, keep the snapshot.
    for _ in 0..=VERIFY_EVERY {
        let at = clock.advance(every_scan());
        assert!(registry.scan(&memory, at).is_none());
        assert_eq!(
            registry.next_scan(),
            at.checked_add(every_scan()).unwrap_or(Timestamp::MAX)
        );
    }
    assert!(Arc::ptr_eq(&with_repository, &registry.current()));

    // A write of the same text moves the stamp and keeps the version: nothing is said, the
    // definitions are the ones the run holds, and the next scan reads nothing again.
    memory.write(&template_file(), text.as_bytes());
    assert!(
        registry
            .scan(&memory, clock.advance(every_scan()))
            .is_none()
    );
    let restamped = registry.current();
    assert_eq!(
        restamped.all::<TemplateKind>(),
        with_repository.all::<TemplateKind>()
    );
    assert_eq!(restamped.problems(), with_repository.problems());
    assert!(
        registry
            .scan(&memory, clock.advance(every_scan()))
            .is_none()
    );
    assert!(Arc::ptr_eq(&restamped, &registry.current()));
}
