//! The scope of a name: which names are unique only within the project that declares them, and so
//! are stored with that project.
//!
//! A pin, a permission rule and a pattern of the sanitizer are limits, which a child may only
//! tighten, so the definitions of several projects of one line of the tree are in force together
//! (`docs/concepts/project.md`, settings go down the tree). A rule's name is unique within the
//! project whose files declare the rule, and among the installation's own
//! ([`RuleName`](crate::name::RuleName)). A schedule's name is unique within the project that
//! declares it, and among the installation's own (`docs/concepts/scheduler.md`), and an actor names
//! a schedule outside any run as well as in one, where no run's project says which it is. A name of
//! such a definition says which one acted only with the project that declares it, so every place
//! that stores one names that project beside it, or none for one of the installation's own, as an
//! actor that is a rule does. Every other name is unique where the record already says, or means
//! the nearest definition as seen from the run's project.

use serde_json::Value;

use crate::seams::source_files;

/// Whether a name type is unique only within the project that declares it.
enum Scope {
    /// Unique only within the project whose files declare the thing, and among the installation's
    /// own, while a record can name one that another project declares. Every place of such a name
    /// has `project` beside it.
    Project,
    /// Unique where the record already says, for the reason given.
    Not(&'static str),
}

/// Every name type of the crate, each with its scope. The test holds it equal to the calls of
/// `define_name!` in the source.
const NAMES: &[(&str, Scope)] = &[
    (
        "ProjectName",
        Scope::Not(
            "unique within its parent, and an event names a project by its id, never by its name",
        ),
    ),
    (
        "RunName",
        Scope::Not("unique within its project, which the run's record names"),
    ),
    (
        "RoleName",
        Scope::Not(
            "a role is a default: the name means the nearest definition as seen from the run's project",
        ),
    ),
    (
        "AgentName",
        Scope::Not("unique within its run, which the envelope names"),
    ),
    (
        "HarnessName",
        Scope::Not("the name of a product that Hive drives, the same in every project"),
    ),
    (
        "SwarmName",
        Scope::Not(
            "a swarm is a default: the name means the nearest definition as seen from the run's project",
        ),
    ),
    (
        "WorkflowName",
        Scope::Not(
            "a workflow is a default: the name means the nearest definition as seen from the run's project",
        ),
    ),
    (
        "WorkflowStepName",
        Scope::Not("unique within its workflow, which is named beside it"),
    ),
    (
        "TemplateName",
        Scope::Not(
            "a template is a default: the name means the nearest definition as seen from the run's project",
        ),
    ),
    ("ScheduleName", Scope::Project),
    ("RuleName", Scope::Project),
    (
        "LandscapeName",
        Scope::Not("a name of the person's landscape file, of which there is one"),
    ),
    (
        "JobName",
        Scope::Not("a job of Hive's own, which the build defines, of which there is one list"),
    ),
    (
        "TimerKey",
        Scope::Not("what a job keys its timers by, which the job names beside it"),
    ),
    (
        "AccountName",
        Scope::Not("the person's label of one of their accounts, of which there is one list"),
    ),
    (
        "ProviderName",
        Scope::Not("the name of a vendor, the same in every project"),
    ),
    (
        "Tag",
        Scope::Not("a label the person gives an account, which names no definition"),
    ),
    (
        "ArtifactKindName",
        Scope::Not("a kind of artifact as its recorder reported it, which names no definition"),
    ),
    (
        "MeasureName",
        Scope::Not(
            "a label that a detector or the diagnosis gives a number of a finding, which names no definition",
        ),
    ),
    (
        "OutputName",
        Scope::Not("unique within its step or contract, which is named beside it"),
    ),
    ("PatternName", Scope::Project),
    (
        "InputName",
        Scope::Not("unique within the plan of its run, which the envelope names"),
    ),
    (
        "ConnectorName",
        Scope::Not(
            "a connector is declared once per external system and shared down the tree, so its name is the installation's",
        ),
    ),
];

/// The names of the name types that the source of the crate defines with `define_name!`, and
/// every file whose calls of it the scan could not read.
fn defined_names() -> (Vec<String>, Vec<String>) {
    let read = regex::Regex::new(
        r"(?m)^[ \t]*define_name![ \t]*\{[ \t]*\n(?:[ \t]*///[^\n]*\n)*[ \t]*([A-Za-z_][A-Za-z0-9_]*)[ \t]*\n[ \t]*\}",
    )
    .unwrap();
    let call = regex::Regex::new(r"(?m)^[ \t]*define_name!").unwrap();
    let mut names = Vec::new();
    let mut unread = Vec::new();
    for (path, text) in source_files() {
        let found: Vec<String> = read
            .captures_iter(&text)
            .map(|found| found[1].to_owned())
            .collect();
        let calls = call.find_iter(&text).count();
        if calls != found.len() {
            unread.push(format!(
                "{}: {calls} calls of define_name!, {} read",
                path.display(),
                found.len()
            ));
        }
        names.extend(found);
    }
    names.sort();
    (names, unread)
}

/// The names of the types that a schema refers to, through the alternatives, the items and the
/// values of a map of one field, and not into the fields of an object.
fn refers_to(schema: &Value, to: &mut Vec<String>) {
    if let Some(name) = schema["$ref"]
        .as_str()
        .and_then(|link| link.strip_prefix("#/$defs/"))
    {
        to.push(name.to_owned());
    }
    for key in ["anyOf", "oneOf", "allOf", "prefixItems"] {
        for branch in schema[key].as_array().into_iter().flatten() {
            refers_to(branch, to);
        }
    }
    for key in ["items", "additionalProperties"] {
        if schema[key].is_object() {
            refers_to(&schema[key], to);
        }
    }
}

/// Every place below `schema` that refers to a name of the class, by its path in the schema and
/// the name, and whether a `project` that refers to a project's id stands beside it. A field of an
/// object is such a place, through its alternatives and its items, and so is any other reference
/// to such a name, which has no object to stand in. `in_field` says that `schema` is a field's
/// value or a part of one, whose reference the field has counted.
fn places(
    schema: &Value,
    path: &str,
    class: &[&str],
    in_field: bool,
    found: &mut Vec<(String, String, bool)>,
) {
    match schema {
        Value::Object(map) => {
            let own = map
                .get("$ref")
                .and_then(Value::as_str)
                .and_then(|link| link.strip_prefix("#/$defs/"))
                .filter(|name| class.contains(name));
            if let (false, Some(name)) = (in_field, own) {
                found.push((path.to_owned(), name.to_owned(), false));
            }
            if let Some(properties) = map.get("properties").and_then(Value::as_object) {
                let mut project = Vec::new();
                if let Some(schema) = properties.get("project") {
                    refers_to(schema, &mut project);
                }
                let beside = project.iter().any(|name| name == "ProjectId");
                for (field, value) in properties {
                    let at = format!("{path}/properties/{field}");
                    let mut to = Vec::new();
                    refers_to(value, &mut to);
                    for name in to.into_iter().filter(|name| class.contains(&name.as_str())) {
                        found.push((at.clone(), name, beside));
                    }
                    places(value, &at, class, true, found);
                }
            }
            for (key, value) in map.iter().filter(|(key, _)| *key != "properties") {
                places(value, &format!("{path}/{key}"), class, in_field, found);
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                places(item, &format!("{path}/{index}"), class, in_field, found);
            }
        }
        _ => {}
    }
}

/// Every name type of the crate is in the list of scopes, and every place of the exported schema
/// that stores a name unique only within the project that declares it names that project beside
/// it (decision F2 of the pages round). A new name type fails here until its scope is decided, and
/// a new place of a rule's, a schedule's or a pattern's name fails until it names its project.
#[test]
fn every_name_that_a_project_scopes_is_stored_with_its_project() {
    let (defined, unread) = defined_names();
    assert!(
        unread.is_empty(),
        "the scan of define_name! cannot read these calls: {unread:?}. Write each as the others are, the docs and the name inside braces, so that the list of scopes in src/name/scope.rs holds it"
    );
    let mut listed: Vec<String> = NAMES.iter().map(|(name, _)| (*name).to_owned()).collect();
    listed.sort();
    let unlisted: Vec<&String> = defined
        .iter()
        .filter(|name| !listed.contains(name))
        .collect();
    let gone: Vec<&String> = listed
        .iter()
        .filter(|name| !defined.contains(name))
        .collect();
    assert!(
        unlisted.is_empty() && gone.is_empty(),
        "the name types {unlisted:?} have no scope, and {gone:?} are listed but not defined. Put each name type into NAMES in src/name/scope.rs: Scope::Project where it is unique only within the project that declares it while a record can name one that another project declares, or Scope::Not with the reason why its name says which thing it is"
    );
    for (name, scope) in NAMES {
        if let Scope::Not(reason) = scope {
            assert!(!reason.is_empty(), "{name} gives no reason");
        }
    }
    let class: Vec<&str> = NAMES
        .iter()
        .filter(|(_, scope)| matches!(scope, Scope::Project))
        .map(|(name, _)| *name)
        .collect();
    let schema = crate::schema::event().to_value();
    let mut found = Vec::new();
    places(&schema, "", &class, false, &mut found);
    for name in &class {
        assert!(
            found.iter().any(|(_, of, _)| of == name),
            "the exported schema stores no {name}, so this test holds nothing of it. Take it out of Scope::Project in src/name/scope.rs only where no event stores it"
        );
    }
    let without: Vec<String> = found
        .iter()
        .filter(|(_, _, beside)| !beside)
        .map(|(path, name, _)| format!("{name} at {path}"))
        .collect();
    assert!(
        without.is_empty(),
        "these places store a name that is unique only within the project that declares it, and name no project beside it: {without:?}. Give each object `project: Option<ProjectId>` beside the name, the project that declares it or none for one of the installation's own, as Actor in src/actor/mod.rs does, and say so in the doc of the type"
    );
}
