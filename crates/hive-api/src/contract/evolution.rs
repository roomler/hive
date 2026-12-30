//! The rule of evolution of [`crate::contract`], held over the schemas that the types generate
//! with the settings of every schema of the contract, [`hive_core::schema::settings`], as the
//! document is made.
//!
//! The walk starts at the answer and the request of every route of [`ROUTES`] and at the body of
//! an error, and follows every reference, so that a type that a route reaches is held to the rules
//! whether or not anyone named it. The records of `hive-core` are told apart by what the schemas
//! of the roots of `hive-core` reach: whatever a route reaches beyond them is a type of the
//! contract. A record of `hive-core` that a view embeds and that the roots below do not reach is
//! held to the rules of the contract, and fails them, until it is named among the roots.

use std::collections::BTreeSet;

use schemars::{JsonSchema, SchemaGenerator};
use serde_json::{Map, Value};

use hive_core::account::{Account, Limit};
use hive_core::decider::Decider;
use hive_core::event::Event;
use hive_core::event::placement::Decided;
use hive_core::spine::{Agent, Project, Run, Session};
use hive_core::task::Task;

use super::error::Problem;
use super::routes::{ROUTES, SchemaFn};
use super::views::Installation;

fn schema<T: JsonSchema>(generator: &mut SchemaGenerator) -> schemars::Schema {
    generator.subschema_for::<T>()
}

/// The roots of `hive-core`: the event, whose schema reaches most leaf types that an event
/// carries, the records of the spine, of an account and of a task, which no event carries whole,
/// the data of a kind that a view embeds whole, which the schema of the event writes under the
/// name of the kind, and the decider of an answer, which the inbox embeds whole.
fn core_roots() -> Vec<(&'static str, SchemaFn)> {
    macro_rules! roots {
        ($($ty:ty),*) => { vec![$((std::any::type_name::<$ty>(), schema::<$ty> as SchemaFn)),*] };
    }
    roots!(
        Event, Project, Run, Agent, Session, Account, Limit, Decided, Task, Decider
    )
}

/// The schemas of the contract as one generator makes them, or as the document holds them.
struct Walk {
    /// Where the schemas come from, for the message of a failure.
    from: &'static str,
    /// Every definition, by its name.
    defs: Map<String, Value>,
    /// The names of the definitions that the roots of `hive-core` reach.
    core: BTreeSet<String>,
    /// What a client reads, each with the place it comes from.
    answers: Vec<(String, Value)>,
    /// What a client sends, each with the place it comes from.
    requests: Vec<(String, Value)>,
}

/// The definitions that the roots of `hive-core` reach, as the generator makes them.
fn core_definitions(generator: &mut SchemaGenerator) -> Map<String, Value> {
    for (name, root) in core_roots() {
        assert!(
            name.starts_with("hive_core::"),
            "{name} is among the roots of hive-core in evolution.rs, and it is no type of hive-core: a type of the contract is held to the rules of the contract"
        );
        root(generator);
    }
    generator.definitions().clone()
}

/// The walks: over the schemas of the types, and over the document.
fn walks() -> [Walk; 2] {
    [Walk::new(), Walk::of_document()]
}

impl Walk {
    fn new() -> Self {
        let mut generator = hive_core::schema::settings().into_generator();
        let core = core_definitions(&mut generator).keys().cloned().collect();
        let mut answers = vec![(
            "the body of an error".to_owned(),
            schema::<Problem>(&mut generator).to_value(),
        )];
        let mut requests = Vec::new();
        for route in ROUTES {
            let answer = route.answer.schemas().into_iter();
            let answer = answer.map(|schema| schema(&mut generator).to_value());
            let answer = Value::Array(answer.collect());
            answers.push((format!("the answer of {}", route.id), answer));
            if let Some(request) = route.request {
                let request = request(&mut generator).to_value();
                requests.push((format!("the body of {}", route.id), request));
            }
        }
        Self {
            from: "the schemas of the types",
            defs: generator.take_definitions(true),
            core,
            answers,
            requests,
        }
    }

    /// The walk over the document: its schemas, what its answers give, and what its bodies take.
    /// A definition of the document is of `hive-core` where the roots of `hive-core` make it under
    /// its name exactly as the document holds it, so a type of the contract that shares a name
    /// with one of `hive-core`, as the envelope of an event does, is held to the rules.
    fn of_document() -> Self {
        let document = super::document::document();
        let defs = document["components"]["schemas"]
            .as_object()
            .cloned()
            .expect("the document holds its schemas");
        let mut settings = hive_core::schema::settings();
        settings.definitions_path = "/components/schemas".into();
        let mut generator = settings.into_generator();
        core_definitions(&mut generator);
        let core = generator
            .take_definitions(true)
            .into_iter()
            .filter(|(name, def)| defs.get(name) == Some(def))
            .map(|(name, _)| name)
            .collect();
        let mut answers = Vec::new();
        let mut requests = Vec::new();
        for (path, item) in document["paths"].as_object().expect("the paths") {
            for (method, operation) in item.as_object().expect("a path item") {
                let place = format!("{method} {path} in the document");
                for answer in operation["responses"]
                    .as_object()
                    .expect("its answers")
                    .values()
                {
                    for content in answer["content"]
                        .as_object()
                        .into_iter()
                        .flat_map(Map::values)
                    {
                        answers.push((place.clone(), content["schema"].clone()));
                        for frame in content["x-hive-frames"].as_array().into_iter().flatten() {
                            answers.push((place.clone(), frame["data"].clone()));
                        }
                    }
                }
                let bodies = operation["requestBody"]["content"].as_object();
                for content in bodies.into_iter().flat_map(Map::values) {
                    requests.push((place.clone(), content["schema"].clone()));
                }
            }
        }
        Self {
            from: "the document",
            defs,
            core,
            answers,
            requests,
        }
    }

    /// The names of the definitions that the schemas reach, through every reference.
    fn reach<'a>(&self, roots: impl IntoIterator<Item = &'a Value>) -> BTreeSet<String> {
        let mut reached = BTreeSet::new();
        let mut todo: Vec<String> = Vec::new();
        for root in roots {
            references(root, &mut todo);
        }
        while let Some(name) = todo.pop() {
            if reached.insert(name.clone()) {
                let def = self.def(&name);
                references(def, &mut todo);
            }
        }
        reached
    }

    fn def(&self, name: &str) -> &Value {
        self.defs.get(name).unwrap_or_else(|| {
            panic!(
                "a schema of {} refers to the definition {name}, which is not there",
                self.from
            )
        })
    }

    /// The definitions of the contract that the schemas reach: what they reach beyond `hive-core`.
    fn contract<'a>(&self, roots: impl IntoIterator<Item = &'a Value>) -> BTreeSet<String> {
        let reached = self.reach(roots);
        reached.difference(&self.core).cloned().collect()
    }

    fn answer_types(&self) -> BTreeSet<String> {
        self.contract(self.answers.iter().map(|(_, root)| root))
    }

    fn request_types(&self) -> BTreeSet<String> {
        self.contract(self.requests.iter().map(|(_, root)| root))
    }
}

/// Every `$ref` of a schema, at any depth, by the name of its definition.
fn references(schema: &Value, out: &mut Vec<String>) {
    match schema {
        Value::Object(fields) => {
            if let Some(Value::String(target)) = fields.get("$ref") {
                let name = target
                    .strip_prefix("#/$defs/")
                    .or_else(|| target.strip_prefix("#/components/schemas/"))
                    .unwrap_or_else(|| panic!("a reference that is no definition: {target}"));
                out.push(name.replace("~1", "/").replace("~0", "~"));
            }
            fields.values().for_each(|value| references(value, out));
        }
        Value::Array(items) => items.iter().for_each(|value| references(value, out)),
        _ => {}
    }
}

/// Calls `visit` with every schema inside `schema`, itself first, by the keywords that hold a
/// schema, without following a reference. The pointer says where each lies.
fn each_schema(schema: &Value, at: &str, visit: &mut dyn FnMut(&str, &Map<String, Value>)) {
    let Value::Object(fields) = schema else {
        return;
    };
    visit(at, fields);
    for (keyword, value) in fields {
        let here = format!("{at}/{keyword}");
        match (keyword.as_str(), value) {
            ("properties" | "patternProperties" | "$defs", Value::Object(map)) => {
                for (name, sub) in map {
                    each_schema(sub, &format!("{here}/{name}"), visit);
                }
            }
            ("anyOf" | "oneOf" | "allOf" | "prefixItems", Value::Array(items)) => {
                for (n, sub) in items.iter().enumerate() {
                    each_schema(sub, &format!("{here}/{n}"), visit);
                }
            }
            (
                "items"
                | "additionalProperties"
                | "unevaluatedProperties"
                | "not"
                | "if"
                | "then"
                | "else"
                | "contains"
                | "propertyNames",
                sub,
            ) => each_schema(sub, &here, visit),
            _ => {}
        }
    }
}

/// Whether a schema refuses a name that it does not list.
fn closed(fields: &Map<String, Value>) -> bool {
    fields.get("additionalProperties") == Some(&Value::Bool(false))
        || fields.get("unevaluatedProperties") == Some(&Value::Bool(false))
}

/// The values of a schema that is a list of values: an `enum`, alternatives that are each one
/// value, or alternatives that each hold one value of a common field, as a tagged enum is written.
fn values(fields: &Map<String, Value>) -> Option<Vec<Value>> {
    if let Some(Value::Array(values)) = fields.get("enum") {
        return Some(values.clone());
    }
    let alternatives = ["oneOf", "anyOf"]
        .iter()
        .find_map(|keyword| fields.get(*keyword)?.as_array())?;
    let consts: Option<Vec<Value>> = alternatives
        .iter()
        .map(|alternative| alternative.get("const").cloned())
        .collect();
    if consts.is_some() {
        return consts;
    }
    let first = alternatives.first()?.get("properties")?.as_object()?;
    first.keys().find_map(|tag| {
        alternatives
            .iter()
            .map(|alternative| {
                alternative
                    .get("properties")?
                    .get(tag)?
                    .get("const")
                    .cloned()
            })
            .collect()
    })
}

fn types(fields: &Map<String, Value>) -> Vec<&str> {
    match fields.get("type") {
        Some(Value::String(one)) => vec![one.as_str()],
        Some(Value::Array(many)) => many.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

#[test]
fn the_walk_reaches_every_route_and_the_types_of_the_contract() {
    for walk in walks() {
        let from = walk.from;
        let answers = walk.answer_types();
        for name in [
            "Installation",
            "RunViewPage",
            "CostTable",
            "Problem",
            "SessionState",
            "Resource",
        ] {
            assert!(
                answers.contains(name),
                "in {from}, the walk over the answers of ROUTES does not reach {name}: the evolution tests would pass on nothing. Read how Walk::new and references() follow the schemas"
            );
        }
        for core in [
            "Run",
            "Session",
            "Count",
            "Tier",
            "AccountRef",
            "Actor",
            "Decided",
        ] {
            assert!(
                walk.core.contains(core),
                "in {from}, the roots of hive-core in evolution.rs do not reach {core}, of {:?}",
                walk.core
            );
            assert!(
                !answers.contains(core),
                "in {from}, {core} of hive-core counts as a type of the contract"
            );
        }
        assert!(
            walk.answers.len() > ROUTES.len(),
            "in {from}, the walk starts from {} answers",
            walk.answers.len()
        );
        // The readers of the schema see what they look for: a list, a tagged list, a closed record.
        let list = |name: &str| {
            let Value::Object(fields) = walk.def(name) else {
                panic!("{name} is no schema");
            };
            values(fields).unwrap_or_else(|| panic!("values() reads no list in {name}"))
        };
        let other = Value::String("other".to_owned());
        for name in ["SessionState", "CostBy", "CostKey", "ErrorCode", "Resource"] {
            assert!(list(name).contains(&other), "{name}: {:?}", list(name));
        }
        assert!(
            list("CostKey").contains(&Value::String("day".to_owned())),
            "the schema of CostKey lists day"
        );
        let mut seen = false;
        each_schema(walk.def("Session"), "Session", &mut |_, fields| {
            seen |= closed(fields)
        });
        assert!(
            seen,
            "closed() does not see that a record of hive-core is closed"
        );
    }
}

#[test]
fn every_type_of_an_answer_takes_a_name_it_does_not_know() {
    for walk in walks() {
        let from = walk.from;
        for name in walk.answer_types() {
            each_schema(walk.def(&name), &name, &mut |at, fields| {
                assert!(
                    !closed(fields),
                    "in {from}, the type {name}, which an answer of a route reaches, refuses a field it does not know at {at}: take #[serde(deny_unknown_fields)] off it, since an answer takes a name it does not know (the rule of evolution in contract/mod.rs). If it is a record of hive-core, name it in core_roots() in evolution.rs"
                );
            });
        }
    }
}

#[test]
fn every_list_of_values_of_an_answer_has_other() {
    for walk in walks() {
        let from = walk.from;
        let other = Value::String("other".to_owned());
        for name in walk.answer_types() {
            each_schema(walk.def(&name), &name, &mut |at, fields| {
                if let Some(values) = values(fields) {
                    assert!(
                        values.contains(&other),
                        "in {from}, the list of values at {at}, {values:?}, which an answer of a route reaches, has no `other`: give the enum a variant `#[serde(other)] Other`, which a value of a later revision is read as (the rule of evolution in contract/mod.rs). If it is a list of hive-core, name its type in core_roots() in evolution.rs"
                    );
                }
            });
        }
    }
}

#[test]
fn every_type_of_a_request_refuses_a_name_it_does_not_know() {
    for walk in walks() {
        let from = walk.from;
        let answers = walk.answer_types();
        for name in walk.request_types() {
            let def = walk.def(&name);
            let text = def["type"] == "string"
                && def.get("enum").is_none()
                && def.get("properties").is_none();
            assert!(
                text || !answers.contains(&name),
                "in {from}, {name} is both in an answer and in a request: an answer takes a name it does not know and a request refuses one, so give each its own type. A text of one form, such as a code, reads alike both ways and may be shared"
            );
            each_schema(walk.def(&name), &name, &mut |at, fields| {
                let object = types(fields).contains(&"object") || fields.contains_key("properties");
                assert!(
                    !object || closed(fields),
                    "in {from}, the type {name}, which the body of a route reaches, takes a field it does not know at {at}: add #[serde(deny_unknown_fields)] to it, since a request refuses a name it does not know (the rule of evolution in contract/mod.rs)"
                );
                if let Some(Value::Object(properties)) = fields.get("properties") {
                    assert!(
                        !properties.contains_key("actor"),
                        "in {from}, the type {name}, which the body of a route reaches, has a field `actor` at {at}: a request never names its actor, which is the actor of its credential (contract/command.rs)"
                    );
                }
            });
        }
    }
}

#[test]
fn no_type_of_the_contract_holds_a_number_a_reader_cannot_hold() {
    for walk in walks() {
        let from = walk.from;
        let roots = walk
            .answers
            .iter()
            .chain(&walk.requests)
            .map(|(_, root)| root);
        let mut checked = 0;
        for name in walk.contract(roots) {
            let def = walk.def(&name);
            each_schema(def, &name, &mut |at, fields| {
                let kinds = types(fields);
                assert!(
                    !kinds.contains(&"number"),
                    "in {from}, the type {name} holds a float at {at}: a type of the contract holds whole numbers only (the rule of evolution in contract/mod.rs)"
                );
                if kinds.contains(&"integer") {
                    checked += 1;
                }
            });
            let faults = hive_core::schema::faults(def);
            assert!(
                faults.is_empty(),
                "in {from}, the schema of the type {name} breaks a rule of the schemas of the contract at {faults:#?}: a whole number of the contract is a u32 or smaller, or a Count or another type of hive-core that states its bounds, since a reader holds a whole number exactly only up to 2^53 - 1 (the rule of evolution in contract/mod.rs)"
            );
        }
        assert!(
            checked > 0,
            "in {from}, the walk found no whole number in the contract"
        );
    }
}

#[test]
fn installation_holds_no_closed_record_or_list_at_any_depth() {
    for walk in walks() {
        let from = walk.from;
        let root =
            serde_json::json!({ "$ref": format!("#/$defs/{}", Installation::schema_name()) });
        let reached = walk.reach([&root]);
        assert!(
            reached.contains("Installation") && reached.contains("Resource"),
            "in {from}, the walk from Installation reaches {reached:?}"
        );
        let other = Value::String("other".to_owned());
        let core: Vec<&String> = reached
            .iter()
            .filter(|name| walk.core.contains(*name))
            .filter(|name| {
                let mut shut = false;
                each_schema(walk.def(name), name, &mut |_, fields| {
                    shut |= closed(fields) || values(fields).is_some_and(|v| !v.contains(&other));
                });
                shut
            })
            .collect();
        assert!(
            core.is_empty(),
            "in {from}, Installation reaches the closed types {core:?} of hive-core: Installation is what a client of another revision reads first, so it holds no record of hive-core (views.rs). Give it a type of the contract that takes a name it does not know"
        );
        for name in reached {
            each_schema(walk.def(&name), &name, &mut |at, fields| {
                assert!(
                    !closed(fields),
                    "in {from}, Installation reaches {name}, which refuses a field it does not know at {at}: Installation is what a client of another revision reads first, so it holds no record of hive-core and no closed type (views.rs)"
                );
                if let Some(values) = values(fields) {
                    assert!(
                        values.contains(&other),
                        "in {from}, Installation reaches the closed list {values:?} at {at}: Installation is what a client of another revision reads first, so every list in it has `other` (views.rs)"
                    );
                }
            });
        }
    }
}

/// A page of an older daemon says nothing of what it left out and reads as before, and a page that
/// left nothing out by request is written as an older client knows it.
#[test]
fn a_page_says_how_many_it_left_out_only_where_it_was_asked_to() {
    let old = r#"{"cursor":"c.test.1","at":"2026-12-06T09:00:00.000Z","narrowed":null,"items":[],"next":null}"#;
    let page: super::views::SiftedRuns =
        serde_json::from_str(old).expect("a page of an older daemon");
    assert_eq!(page.left_out, None);
    assert_eq!(serde_json::to_string(&page).expect("a page"), old);
    let new = old.replace("}", r#","left_out":281}"#);
    let page: super::views::SiftedRuns =
        serde_json::from_str(&new).expect("a page that left some out");
    assert_eq!(page.left_out.map(|count| count.get()), Some(281));
    assert_eq!(serde_json::to_string(&page).expect("a page"), new);
}

/// An open sanitizer is left out, a closed one says since when and why, and a state of a later revision
/// reads as one of which this client can say nothing.
#[test]
fn an_installation_says_what_its_sanitizer_cannot_do() {
    let with = |sanitizer: &str| {
        let text = format!(
            r#"{{"api":{{"major":1,"revision":20}},"build":"0.1.0","node":"019af463-8f9b-7005-8203-040506070809","person":"019af463-8f9b-7003-8203-040506070809","zone":"UTC","serves":[],"reserved":[]{sanitizer}}}"#
        );
        let read: Installation =
            serde_json::from_str(&text).expect("the JSON of the test reads as its type");
        (
            serde_json::to_string(&read).expect("an answer is JSON"),
            text,
            read.sanitizer,
        )
    };
    let (written, text, open) = with("");
    assert_eq!((written, open), (text, None));
    let shut = r#","sanitizer":{"closed":{"since":"2026-12-23T17:00:00.000Z","why":"the key is out of reach"}}"#;
    let (written, text, state) = with(shut);
    assert_eq!(written, text);
    let closed = state.and_then(|state| state.closed).expect("it is closed");
    assert_eq!(closed.why, "the key is out of reach");
    let found = r#","sanitizer":{"rotate":{"count":2,"first":[{"handle":"vault:acme/reports-db","event":"019af463-8f9b-7001-8203-040506070809"},{"handle":"vault:acme/warehouse"}]}}"#;
    let (written, text, state) = with(found);
    assert_eq!(written, text);
    let rotate = state.and_then(|state| state.rotate).expect("two to rotate");
    let events: Vec<bool> = rotate.first.iter().map(|one| one.event.is_some()).collect();
    assert_eq!((rotate.count, events), (2, vec![true, false]));
    let both = shut.replace("}}", r#"},"rotate":{"count":0,"first":[]}}"#);
    let (written, text, _) = with(&both);
    assert_eq!(written, text);
    let (_, _, later) = with(r#","sanitizer":{"later":{"n":1}}"#);
    let later = later.map(|state| (state.closed, state.rotate));
    assert_eq!(later, Some((None, None)));
}

/// The member is left out where no session waits. One that waits says for which folder, where that
/// may be named, and how much was lost, where something was.
#[test]
fn an_installation_says_which_sessions_wait_for_their_folder() {
    let with = |waits: &str| {
        let text = format!(
            r#"{{"api":{{"major":1,"revision":43}},"build":"0.1.0","node":"019af463-8f9b-7005-8203-040506070809","person":"019af463-8f9b-7003-8203-040506070809","zone":"UTC","serves":[],"reserved":[]{waits}}}"#
        );
        let read: Installation =
            serde_json::from_str(&text).expect("the JSON of the test reads as its type");
        let written = serde_json::to_string(&read).expect("an answer is JSON");
        assert_eq!(written, text);
        read.waits
    };
    assert_eq!(with(""), None);
    let two = with(
        r#","waits":{"count":2,"first":[{"session":"019af463-8f9b-7007-8203-040506070809","harness":"claude-code","folder":"/work/shop","since":"2026-12-23T17:00:00.000Z","kept":12},{"session":"019af463-8f9b-7008-8203-040506070809","harness":"claude-code","since":"2026-12-23T17:00:01.000Z","kept":3,"lost":4}]}"#,
    );
    let two = two.expect("two wait");
    let says: Vec<_> = (two.first.iter())
        .map(|one| {
            let folder = one.folder.as_ref().map(|folder| folder.as_str());
            (folder, one.kept, one.lost)
        })
        .collect();
    assert_eq!(two.count, 2);
    assert_eq!(says, [(Some("/work/shop"), 12, None), (None, 3, Some(4))]);
}

/// The number is left out where every event of the log is known, and no server says that none is lost.
#[test]
fn an_installation_says_how_many_events_are_not_known() {
    let with = |unknown: &str| {
        let text = format!(
            r#"{{"api":{{"major":1,"revision":45}},"build":"0.1.0","node":"019af463-8f9b-7005-8203-040506070809","person":"019af463-8f9b-7003-8203-040506070809","zone":"UTC","serves":[],"reserved":[]{unknown}}}"#
        );
        let read = serde_json::from_str::<Installation>(&text).ok()?;
        let written = serde_json::to_string(&read).expect("an answer is JSON");
        assert_eq!(written, text);
        Some(read.unknown_events.map(core::num::NonZeroU32::get))
    };
    assert_eq!(with(""), Some(None));
    assert_eq!(with(r#","unknown_events":2"#), Some(Some(2)));
    assert_eq!(with(r#","unknown_events":0"#), None);
}

#[test]
fn an_answer_reads_a_field_and_a_value_of_a_later_revision() {
    let text = r#"{"api":{"major":1,"revision":9,"later":true},"build":"0.9.0","node":"019af463-8f9b-7005-8203-040506070809","person":"019af463-8f9b-7003-8203-040506070809","zone":"UTC","serves":["runs","timelines"],"reserved":["search"],"later":[1,2]}"#;
    let installation: Installation =
        serde_json::from_str(text).expect("the JSON of the test reads as its type");
    assert_eq!(installation.api.revision, 9);
    assert_eq!(
        installation.serves,
        [
            super::resource::Resource::Runs,
            super::resource::Resource::Other
        ]
    );
}
