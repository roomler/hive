//! The JSON Schemas of the kinds, for editors.
//!
//! Each kind's schema is generated from the type that serde reads its files into, in draft 7, the
//! draft that the language servers of TOML and of YAML read. The schemas stand in
//! `crates/hive-registry/schemas/`, one file a kind, `hive-<kind>.schema.json`, and a release
//! carries the folder. A static test (`tests/schemas.rs`) holds each file equal to the schema the
//! code generates, with the golden files of the test kit: `HIVE_GOLDEN=add` writes a file that is
//! missing, outside CI, and a file that differs fails.
//!
//! An editor finds a schema by a comment at the top of a file, which the loader reads as any
//! comment: `#:schema <url>` for Taplo in a TOML file, and
//! `# yaml-language-server: $schema=<url>` in YAML and in the front matter of a role. The URL is
//! that of the file in the release.

use schemars::generate::SchemaSettings;
use schemars::{JsonSchema, Schema};

use crate::kind::Kinds;

/// The folder of the schemas, below the crate.
pub const FOLDER: &str = "schemas";

/// The schema of a type, in draft 7.
pub fn of<T: JsonSchema>() -> Schema {
    SchemaSettings::draft07()
        .into_generator()
        .into_root_schema_for::<T>()
}

/// The file name of a kind's schema: `hive-project.schema.json`.
pub fn file_name(kind: &str) -> String {
    format!("hive-{kind}.schema.json")
}

/// The schema of every kind that is built, by its file name, in the order of the list, each as
/// pretty JSON with a line end.
pub fn schemas(kinds: &Kinds) -> Vec<(String, String)> {
    kinds
        .built()
        .iter()
        .map(|kind| {
            let text = serde_json::to_string_pretty(&kind.schema())
                .unwrap_or_else(|_| unreachable!("a schema is JSON"));
            (file_name(kind.name()), format!("{text}\n"))
        })
        .collect()
}
