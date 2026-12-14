//! The JSON Schemas (step 5, layer `static`): the files in `schemas/` are the schemas the kinds
//! generate, held with the golden files of the test kit, each kind that is built has its file
//! there and no other file stands there, and the comments by which an editor finds a schema leave
//! a file loading as it did.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use hive_registry::file::{FilePath, Memory, Root};
use hive_registry::kinds::every;
use hive_registry::registry::{Origin, load};
use hive_registry::schema::{FOLDER, file_name, schemas};
use hive_testkit::golden::hold::golden;

/// The folder of the schemas.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FOLDER)
}

#[test]
fn each_schema_file_is_the_generated_schema() {
    let generated = schemas(&every());
    assert!(!generated.is_empty());
    for (name, text) in generated {
        assert!(
            text.starts_with('{') && text.ends_with("}\n"),
            "{name} is pretty JSON with a line end"
        );
        let schema: serde_json::Value =
            serde_json::from_str(&text).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(
            schema["$schema"], "http://json-schema.org/draft-07/schema#",
            "{name} is a schema of draft 7, which the language servers of TOML and YAML read"
        );
        if let Err(not_held) = golden(&folder().join(&name), text.as_bytes()) {
            panic!(
                "{not_held}: the schema of a kind changed. A schema is a contract with the editors of the person: a change that only adds is written again by removing the file and running with HIVE_GOLDEN=add"
            );
        }
    }
}

#[test]
fn a_file_that_names_its_schema_for_an_editor_loads() {
    // The comments by which editors find a schema are comments to the loader: `#:schema` in
    // TOML, and `# yaml-language-server: $schema=` in YAML and in the front matter of a role.
    let url = |kind: &str| format!("https://example.invalid/schemas/{}", file_name(kind));
    let memory = Memory::new();
    let hive = Path::new("repository").join(".hive");
    memory.write(
        &hive.join("project.toml"),
        format!(
            "#:schema {}\nid = \"019a3c00-0000-7000-8000-000000000001\"\nname = \"shop\"\n",
            url("project")
        )
        .as_bytes(),
    );
    memory.write(
        &hive.join("router.toml"),
        format!(
            "#:schema {}\n[[rule]]\nname = \"reviewers\"\nmatch = {{ role = \"reviewer\" }}\ntier = \"deep\"\n",
            url("router")
        )
        .as_bytes(),
    );
    memory.write(
        &hive.join("roles").join("reviewer.md"),
        format!(
            "---\n# yaml-language-server: $schema={}\ndescription: Reviews a change.\ntier: deep\n---\nRead the diff.\n",
            url("role")
        )
        .as_bytes(),
    );
    let snapshot = load(
        &every(),
        &[
            Root::Home(PathBuf::from("home")),
            Root::Repository(PathBuf::from("repository")),
        ],
        &memory,
    );
    assert_eq!(snapshot.problems(), [], "{:?}", snapshot.problems());
    let origin = Origin::Root(Root::Repository(PathBuf::from("repository")));
    for path in ["project.toml", "router.toml", "roles/reviewer.md"] {
        let path = FilePath::new(path).unwrap_or_else(|| panic!("{path}"));
        assert!(
            snapshot.version(&origin, &path).is_some(),
            "{} gives a definition",
            path.as_str()
        );
    }
}

#[test]
fn every_kind_that_is_built_has_a_schema_file() {
    let kinds = every();
    let wanted: BTreeSet<String> = kinds.names().into_iter().map(file_name).collect();
    assert_eq!(
        wanted.len(),
        kinds.names().len(),
        "each kind has one file of its own"
    );
    let entries = std::fs::read_dir(folder())
        .unwrap_or_else(|error| panic!("{}: {error}", folder().display()));
    let found: BTreeSet<String> = entries
        .map(|entry| {
            entry
                .unwrap_or_else(|error| panic!("{error}"))
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(
        found, wanted,
        "the folder of the schemas holds the file of each kind that is built, and no other"
    );
}
