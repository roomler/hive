//! The OpenAPI document of the API, made from the table of routes and the schemas of the types,
//! and checked in as `crates/hive-api/openapi.json`.
//!
//! The document is OpenAPI 3.1.1, whose schemas are JSON Schema 2020-12: the dialect that the
//! exported schema of an event is written in. Every schema is made with the settings of every
//! schema of the contract ([`hive_core::schema::settings`]), so a whole number states its bounds
//! and no `format` of its width, and goes into the document as it is made.
//!
//! The schema of an event in the document is its envelope, with its data as an object
//! ([`crate::contract::live::envelope`]). The data of each kind is described by the exported
//! schema of `hive-core`, which the document names under `x-hive-event-schema`. A new kind of
//! event, or a new version of one, changes that file and leaves this document as it is.
//!
//! The door is in the document: one security scheme, a bearer credential in the header
//! `Authorization`, which every route asks for but the one that takes a code, and under
//! `x-hive-credential` which credential each route takes. No parameter is a cookie and no answer
//! sets one. Every route lists the refusals that it can answer with, grouped by status, each status
//! with its codes under `x-hive-codes`: those of the door, of finding the route, of reading a body,
//! its own, `not_built`, and a fault of the server. Every route lists `501 not_built`, since any
//! route may belong to a resource that a server does not serve yet, and the document cannot know
//! which. Every answer names its headers, as [`door::headers`] sets
//! them and [`door::about`] says them, each by a reference to the one header of that name in
//! `components`. The header `Allow` of a `405` is held to its form ([`door::ALLOW_PATTERN`]) and to
//! no list of its values, so that a path that gains a method only adds. Every route takes the
//! header `Hive-Nonce`, which no request needs, and every answer names the header `Hive-Proof`,
//! which it carries where its request had one nonce of that form, each by a reference to the one of
//! its name in `components`, with what [`proof`](super::proof) says it holds. Every parameter of a query
//! is written from its [`Param`](crate::contract::query::Param): its schema with its values and its
//! bounds, its default, and its sentence.
//!
//! The file is made by code and nothing in it is written by hand. A test holds the file equal to
//! [`text`], byte for byte, on every system: the names of every object in the order of their
//! letters, two spaces of indent, LF, and a line end at the end. Run as [`WRITE`] says, the test
//! writes the file anew, and the change shows in the diff of the change that made it, for the
//! reviewer to read.

use schemars::{Schema, SchemaGenerator};
use serde_json::{Map, Value, json};

use super::command::{Accepted, COMMAND, COMMAND_ABOUT, COMMAND_PATTERN};
use super::cursor::Cursor;
use super::door::{self, BODY_MOST};
use super::error::{ErrorCode, Problem};
use super::live::{
    ALIVE_AFTER_MS, CONTENT_TYPE, CUT_OFF_MS, LAST_EVENT_ID, RETRY_MS, STREAMS_MOST,
};
use super::proof::{NONCE, NONCE_ABOUT, NONCE_PATTERN, PROOF, PROOF_ABOUT, PROOF_PATTERN};
use super::query::Default;
use super::resource::Resource;
use super::routes::{Answer, Method, ROUTES, Route, SchemaFn, Takes, schema};
use super::transcripts::VIEWERS_MOST;
use super::{MAJOR, REVISION};

/// The file of the document, from the root of the repository.
pub const FILE: &str = "crates/hive-api/openapi.json";

/// The command that writes the file anew from the types: the test of the file, run under
/// `cargo test` with the variable `HIVE_OPENAPI` set to `write`. It refuses to run under nextest,
/// where every test is a process of its own.
pub const WRITE: &str = "HIVE_OPENAPI=write cargo test -p hive-api";

/// The exported schema of an event, from the root of the repository, which describes the data of
/// each kind.
pub const EVENT_SCHEMA: &str = "crates/hive-core/schema/event.schema.json";

/// The name of the one security scheme: a bearer credential in the header `Authorization`.
pub const SCHEME: &str = "token";

/// Where the schemas of the types are in the document.
const DEFINITIONS: &str = "/components/schemas";

/// The codes that a route can answer with but its own, in the order of [`ErrorCode::ALL`]: the
/// host and the origin of the door; the credential of the door, where the route takes one, and
/// `token_needed` where it takes the token of `api.json` only; a method that no route takes, a
/// path that names no route and a method that the path does not take; a body that does not read
/// or is too long; a resource that the server does not serve yet, which any route may belong to;
/// a server that still starts or takes no more work now; and a fault of the server.
pub fn refusals(route: &Route) -> Vec<ErrorCode> {
    let credential = route.takes != Takes::Code;
    ErrorCode::ALL
        .into_iter()
        .filter(|code| match code {
            ErrorCode::HostRefused
            | ErrorCode::OriginRefused
            | ErrorCode::NotFound
            | ErrorCode::MethodNotAllowed
            | ErrorCode::BadBody
            | ErrorCode::BodyTooLarge
            | ErrorCode::NotBuilt
            | ErrorCode::Busy
            | ErrorCode::Internal => true,
            ErrorCode::TokenMissing | ErrorCode::TokenRefused => credential,
            ErrorCode::TokenNeeded => route.takes == Takes::Installation,
            _ => route.errors.contains(code),
        })
        .collect()
}

/// The headers of the answers with `status`, as [`door::headers`] sets them, and the proof of the
/// answer ([`PROOF`]), each by a reference to the one header of that name in `components`.
/// Which headers an answer has depends on its status alone, and the methods in `Allow` are held to
/// their form, so the headers of an answer do not depend on the methods of its path.
fn answer_headers(status: u16) -> Value {
    let out: Map<String, Value> = door::headers(status, &Method::ALL)
        .into_iter()
        .map(|(name, _)| name)
        .chain([PROOF])
        .map(|name| {
            (
                name.to_owned(),
                json!({ "$ref": format!("{HEADERS}/{name}") }),
            )
        })
        .collect();
    Value::Object(out)
}

/// Where the document keeps the headers, each the same on every answer that has it.
const HEADERS: &str = "#/components/headers";

/// Where the document keeps the parameters that every route takes alike.
const PARAMETERS: &str = "#/components/parameters";

/// Adds the value of a header to its object in `out`, making the object where it is not there.
fn add_header(out: &mut Map<String, Value>, name: &str, value: String) {
    let header = out.entry(name.to_owned()).or_insert_with(|| {
        json!({
            "description": door::about(name).unwrap_or_default(),
            "required": true,
            "schema": { "type": "string", "enum": [] },
        })
    });
    if let Some(values) = header["schema"]["enum"].as_array_mut()
        && !values.contains(&Value::from(value.as_str()))
    {
        values.push(Value::from(value));
    }
}

/// Every header that [`door::headers`] sets on an answer of any status, with what [`door::about`]
/// says of it: a header of one value with that value, and `Allow`, whose methods are those of a
/// path, with their form ([`door::ALLOW_PATTERN`]) and no list of its values. A list of whole values
/// would lose one where a path gains a method: `GET` gives way to `GET, POST`. Beside them the
/// proof of an answer, which an answer carries where its request had one well-formed nonce.
fn header_components() -> Value {
    let mut out = Map::new();
    out.insert(
        PROOF.to_owned(),
        json!({
            "description": PROOF_ABOUT,
            "required": false,
            "schema": { "type": "string", "pattern": PROOF_PATTERN },
        }),
    );
    for status in 100..600 {
        for (name, value) in door::headers(status, &[]) {
            if name == "Allow" {
                out.insert(
                    name.to_owned(),
                    json!({
                        "description": door::about(name).unwrap_or_default(),
                        "required": true,
                        "schema": { "type": "string", "pattern": door::ALLOW_PATTERN },
                    }),
                );
            } else {
                add_header(&mut out, name, value);
            }
        }
    }
    Value::Object(out)
}

/// A schema of a type as the generator makes it, with the settings applied to it as well where it
/// is written in place and not as a definition.
fn made(generator: &mut SchemaGenerator, schema: SchemaFn) -> Value {
    let mut schema: Schema = schema(generator);
    for transform in generator.transforms_mut() {
        transform.transform(&mut schema);
    }
    schema.to_value()
}

/// The answers of a route that refuse, one per status, each with its codes.
fn refused(route: &Route, problem: &Value) -> Map<String, Value> {
    let mut by_status: Map<String, Value> = Map::new();
    for code in refusals(route) {
        let status = code.status().to_string();
        let entry = by_status.entry(status).or_insert_with(|| {
            json!({
                "description": "",
                "content": { "application/json": { "schema": problem } },
                "x-hive-codes": [],
            })
        });
        let name = serde_json::to_value(code).expect("a code is written as its name");
        if let Some(codes) = entry["x-hive-codes"].as_array_mut() {
            codes.push(name);
        }
    }
    for (status, answer) in &mut by_status {
        let status: u16 = status.parse().unwrap_or_default();
        answer["headers"] = answer_headers(status);
        let codes: Vec<&str> = answer["x-hive-codes"]
            .as_array()
            .map(|codes| codes.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        answer["description"] = format!(
            "Refused, with a Problem whose error is one of: {}. ErrorCode says what each means.",
            codes.join(", ")
        )
        .into();
    }
    by_status
}

/// The answer of a route with a JSON body of `schema`.
fn body(route: &Route, generator: &mut SchemaGenerator, schema: SchemaFn) -> Value {
    json!({
        "description": route.summary,
        "headers": answer_headers(route.answer.status()),
        "content": { "application/json": { "schema": made(generator, schema) } },
    })
}

/// The answer of a route that does not refuse.
fn answered(route: &Route, generator: &mut SchemaGenerator) -> (String, Value) {
    let status = route.answer.status().to_string();
    let answer = match route.answer {
        Answer::Json(schema) | Answer::Created(schema) => body(route, generator, schema),
        Answer::Accepted => body(route, generator, schema::<Accepted>),
        Answer::AcceptedWith(schema) => body(route, generator, schema),
        Answer::Stream(frames) => {
            let frames: Vec<Value> = frames
                .iter()
                .map(|frame| {
                    json!({
                        "event": frame.event,
                        "id": frame.id,
                        "description": frame.what,
                        "data": made(generator, frame.data),
                    })
                })
                .collect();
            json!({
                "description": format!(
                    "{} The frames of {CONTENT_TYPE}, read with fetch: one retry, the backlog after the cursor or a reset, one caught_up, and then what comes, with a comment after every silence. The data of each frame is one line of JSON, as x-hive-frames says.",
                    route.summary
                ),
                "headers": answer_headers(route.answer.status()),
                "content": { CONTENT_TYPE: {
                    "schema": { "type": "string" },
                    "x-hive-frames": frames,
                } },
                "x-hive-stream": {
                    "retry_ms": RETRY_MS,
                    "alive_after_ms": ALIVE_AFTER_MS,
                    "cut_off_ms": CUT_OFF_MS,
                    "streams_most": streams_most(route.resource),
                },
            })
        }
    };
    (status, answer)
}

/// The streams of a resource that a server serves at once.
fn streams_most(resource: Resource) -> usize {
    match resource {
        Resource::Transcripts => VIEWERS_MOST,
        _ => STREAMS_MOST,
    }
}

/// The parameter that every route takes alike: the nonce of a request that asks for the proof of
/// its answer ([`NONCE`]).
fn parameter_components() -> Value {
    json!({
        NONCE: {
            "name": NONCE,
            "in": "header",
            "required": false,
            "description": NONCE_ABOUT,
            "schema": { "type": "string", "pattern": NONCE_PATTERN },
        },
    })
}

/// The parameters of a route: its path, its query, on the stream the cursor of a reconnect, on a
/// command the header that names it, and the nonce that every route takes.
fn parameters(route: &Route, generator: &mut SchemaGenerator) -> Vec<Value> {
    let mut parameters: Vec<Value> = route
        .path_params
        .iter()
        .map(|param| {
            json!({
                "name": param.name,
                "in": "path",
                "required": true,
                "description": param.what,
                "example": param.example,
                "schema": { "type": "string", "minLength": 1 },
            })
        })
        .collect();
    for param in route.query.params {
        let value = made(generator, param.value);
        let mut schema = if param.list {
            json!({ "type": "array", "items": value, "minItems": 1, "uniqueItems": true })
        } else {
            value
        };
        let default = match param.default {
            Default::None => None,
            Default::Flag(flag) => Some(Value::from(flag)),
            Default::Whole(whole) => Some(Value::from(whole)),
        };
        if let (Some(default), Some(fields)) = (&default, schema.as_object_mut()) {
            fields.insert("default".to_owned(), default.clone());
        }
        let list = if param.list {
            " A list is one parameter, its values separated by commas, each once."
        } else {
            ""
        };
        parameters.push(json!({
            "name": param.name,
            "in": "query",
            "required": false,
            "style": "form",
            "explode": false,
            "description": format!("{}{list}", param.about),
            "schema": schema,
        }));
    }
    if matches!(route.answer, Answer::Stream(_)) {
        // The cursor of a reconnect is of the kind that the stream takes by its query.
        let after = route
            .query
            .params
            .iter()
            .find(|param| param.name == "after");
        let cursor = after.map_or(schema::<Cursor> as SchemaFn, |param| param.value);
        parameters.push(json!({
            "name": LAST_EVENT_ID,
            "in": "header",
            "required": false,
            "description": "On a reconnect, the cursor of the last item that the client took. It comes before the query's after.",
            "schema": made(generator, cursor),
        }));
    }
    if route.answer.is_command() {
        parameters.push(json!({
            "name": COMMAND,
            "in": "header",
            "required": true,
            "description": COMMAND_ABOUT,
            "schema": { "type": "string", "pattern": COMMAND_PATTERN },
        }));
    }
    parameters.push(json!({ "$ref": format!("{PARAMETERS}/{NONCE}") }));
    parameters
}

/// The operation of a route.
fn operation(route: &Route, generator: &mut SchemaGenerator, problem: &Value) -> Value {
    let mut responses = refused(route, problem);
    let (status, answer) = answered(route, generator);
    responses.insert(status, answer);
    let (security, credential) = match route.takes {
        Takes::Credential => (json!([{ SCHEME: [] }]), "any"),
        Takes::Installation => (json!([{ SCHEME: [] }]), "installation"),
        Takes::Code => (json!([]), "none"),
    };
    let mut operation = json!({
        "operationId": route.id,
        "summary": route.summary,
        "tags": [route.resource.name()],
        "parameters": parameters(route, generator),
        "security": security,
        "x-hive-credential": credential,
        "responses": responses,
    });
    if let Some(request) = route.request {
        operation["requestBody"] = json!({
            "required": true,
            "description": format!("One JSON object of at most {BODY_MOST} bytes, read strictly."),
            "content": { "application/json": { "schema": made(generator, request) } },
        });
    }
    operation
}

/// The document.
pub fn document() -> Value {
    let mut settings = hive_core::schema::settings();
    settings.definitions_path = DEFINITIONS.into();
    settings.meta_schema = None;
    let mut generator = settings.into_generator();
    let problem = made(&mut generator, |generator| {
        generator.subschema_for::<Problem>()
    });
    let mut paths: Map<String, Value> = Map::new();
    for route in ROUTES {
        let operation = operation(route, &mut generator, &problem);
        let method = match route.method {
            Method::Get => "get",
            Method::Post => "post",
        };
        let item = paths
            .entry(route.path.to_owned())
            .or_insert_with(|| json!({}));
        item[method] = operation;
    }
    let tags: Vec<Value> = Resource::ALL
        .iter()
        .filter(|resource| ROUTES.iter().any(|route| route.resource == **resource))
        .map(|resource| json!({ "name": resource.name() }))
        .collect();
    let reserved: Vec<Value> = Resource::ALL
        .iter()
        .filter(|resource| resource.reserved())
        .map(|resource| {
            json!({
                "name": resource.name(),
                "phase": resource.phase(),
                "path": format!("/v{MAJOR}/{}", resource.name()),
            })
        })
        .collect();
    json!({
        "openapi": "3.1.1",
        "info": {
            "title": "Hive API",
            "version": format!("{MAJOR}.{REVISION}.0"),
            "description": "The API of Hive, the only door to it. A client asks GET /v1/installation first: it holds no closed list and no record of hive-core, so a client of any revision reads it, and it names the revision of the server and what it serves. A route of a resource that it does not name under serves is answered 501 not_built after the door, as a path under a reserved resource is, whatever its parameters, its query and its body. A command of a session, a launch, a prompt, an interrupt or a stop, and one that sends a message to an agent, is refused 422 command_refused at the door while the installation's setting steer is off: after its credential, and before its parameters, its query and its body are read, or a 501 is given. Within one major version a later revision only adds: a client ignores a name that it does not know, and reads a value of an open list that it does not know as other. The API takes GET and POST and no other method: any other is 405 with Allow: GET, POST. A head of a request that does not read, or that is too large, is refused by the server's own HTTP with 400 or 431 and no body of the contract. A page token names a place in the order of its list and never a row: a row that kept its place for a whole walk comes exactly once, and a row that moved may come twice or not at all. Every page says the cursor that it was read at, and a client that wants a list whole and current opens the live stream after the cursor of the first page.",
            "license": { "name": "MIT", "identifier": "MIT" },
        },
        "servers": [{
            "url": "http://127.0.0.1:{port}",
            "description": "The server of this machine, at the port that api.json in the home of Hive names.",
            "variables": { "port": { "default": "0", "description": "The port that api.json names. No port is fixed: 0 stands for the one that the file names." } },
        }],
        "security": [{ SCHEME: [] }],
        "tags": tags,
        "paths": paths,
        "components": {
            "schemas": generator.take_definitions(true),
            "headers": header_components(),
            "parameters": parameter_components(),
            "securitySchemes": {
                SCHEME: {
                    "type": "http",
                    "scheme": "bearer",
                    "description": "The token of api.json, or the credential that a page of the web UI gets from POST /v1/open, in the header Authorization.",
                },
            },
        },
        "x-hive-reserved": reserved,
        "x-hive-limits": {
            "body_most": BODY_MOST,
            "streams_most": STREAMS_MOST,
        },
        "x-hive-event-schema": EVENT_SCHEMA,
    })
}

/// A value with the names of every object in the order of their letters, whatever the order of a
/// map of this build.
fn sorted(value: &Value) -> Value {
    match value {
        Value::Object(fields) => {
            let mut names: Vec<&String> = fields.keys().collect();
            names.sort();
            let mut out = Map::new();
            for name in names {
                out.insert(name.clone(), sorted(&fields[name]));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

/// The document as the file holds it: the names of every object in the order of their letters,
/// two spaces of indent, LF, and a line end at the end.
pub fn text() -> String {
    let mut text = serde_json::to_string_pretty(&sorted(&document()))
        .expect("the document is written as JSON");
    text.push('\n');
    text
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeSet;
    use std::ffi::OsString;
    use std::path::PathBuf;

    use regex::Regex;

    use super::*;
    use crate::contract::door::{Token, Under, cases};
    use crate::contract::routes::route;

    /// The file of the document.
    fn file() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("openapi.json")
    }

    /// Whether the test writes the file, by the value of `HIVE_OPENAPI` and of `NEXTEST`, or why it
    /// must not run: under nextest every test is a process of its own.
    fn may_write(openapi: Option<OsString>, nextest: Option<OsString>) -> Result<bool, String> {
        let writing = openapi.is_some_and(|value| value == "write");
        if writing && nextest.is_some() {
            return Err(format!(
                "HIVE_OPENAPI=write runs under cargo test and not under nextest, which runs every test in a process of its own. Nothing was written. Run {WRITE}"
            ));
        }
        Ok(writing)
    }

    #[test]
    fn the_file_is_what_the_types_make_byte_for_byte() {
        let text = text();
        let writing = may_write(
            std::env::var_os("HIVE_OPENAPI"),
            std::env::var_os("NEXTEST"),
        )
        .unwrap_or_else(|refusal| panic!("{refusal}"));
        if writing {
            std::fs::write(file(), &text).expect("the file of the document is written");
        }
        let held = std::fs::read(file()).unwrap_or_default();
        let at = held
            .iter()
            .zip(text.as_bytes())
            .position(|(held, made)| held != made)
            .unwrap_or(held.len().min(text.len()));
        assert!(
            held == text.as_bytes(),
            "{FILE} is not what the types make: it differs from byte {at} on ({} bytes held, {} made). The file is made by code and never by hand: run {WRITE} to write it anew, and read the diff",
            held.len(),
            text.len()
        );
    }

    #[test]
    fn the_limits_of_the_document_are_those_that_a_client_meets() {
        let document = document();
        let limits: BTreeSet<&str> = document["x-hive-limits"]
            .as_object()
            .map(|limits| limits.keys().map(String::as_str).collect())
            .unwrap_or_default();
        assert_eq!(
            limits,
            BTreeSet::from(["body_most", "streams_most"]),
            "x-hive-limits names {limits:?}, where it names the limits that a client meets, each with a refusal of the contract: body_most with 413 body_too_large and streams_most with 503 busy. How long a server reads a request and how many connections it holds are numbers of each server, which the contract leaves to it (the module doc of door.rs, The request as a whole)"
        );
    }

    #[test]
    fn writing_runs_under_cargo_test_and_never_under_nextest() {
        let set = |value: &str| Some(OsString::from(value));
        assert_eq!(may_write(None, None), Ok(false));
        assert_eq!(may_write(set("1"), None), Ok(false));
        assert_eq!(may_write(None, set("1")), Ok(false));
        assert_eq!(may_write(set("write"), None), Ok(true));
        let refusal =
            may_write(set("write"), set("1")).expect_err("writing under nextest is refused");
        assert!(refusal.contains(WRITE), "{refusal}");
    }

    #[test]
    fn the_text_does_not_hang_on_the_order_of_a_map() {
        let text = text();
        assert!(
            text.ends_with("}\n") && !text.contains('\r') && !text.contains('\t'),
            "the text of the document ends in a newline and holds no carriage return and no tab"
        );
        let read: Value = serde_json::from_str(&text).expect("the document reads as JSON");
        assert_eq!(read, document());
        let backwards = |value: &Value| -> Value {
            fn turn(value: &Value) -> Value {
                match value {
                    Value::Object(fields) => {
                        let mut out = Map::new();
                        for (name, field) in fields.iter().rev() {
                            out.insert(name.clone(), turn(field));
                        }
                        Value::Object(out)
                    }
                    Value::Array(items) => Value::Array(items.iter().map(turn).collect()),
                    other => other.clone(),
                }
            }
            turn(value)
        };
        let turned = serde_json::to_string_pretty(&sorted(&backwards(&document())))
            .expect("a value of the test writes as JSON")
            + "\n";
        assert_eq!(
            turned, text,
            "sorted() in document.rs leaves the order of a map in the text"
        );
    }

    #[test]
    fn every_schema_of_the_document_keeps_the_rules_of_the_contract() {
        let document = document();
        let schemas = schemas_of(&document);
        assert!(
            schemas.len() > ROUTES.len() * 3,
            "the walk finds {} schemas in the document",
            schemas.len()
        );
        let faults: Vec<String> = hive_core::schema::faults(&json!({ "$defs": schemas }))
            .iter()
            .map(|fault| {
                let fault = fault.strip_prefix("/$defs/").unwrap_or(fault);
                fault.replace("~1", "/").replace("~0", "~")
            })
            .collect();
        assert!(
            faults.is_empty(),
            "the document breaks a rule of the schemas of the contract, each place by its pointer in the document with its next step: {faults:#?}"
        );
        let schemas = document["components"]["schemas"]
            .as_object()
            .expect("the schemas");
        assert!(schemas.len() > 40, "{} schemas", schemas.len());
        let text = document.to_string();
        assert!(
            !text.contains("\"#/$defs/"),
            "a reference of the document points into $defs: the document's schemas are under {DEFINITIONS}"
        );
        for name in schemas.keys() {
            let base = name.trim_end_matches(|c: char| c.is_ascii_digit());
            assert!(
                base == name || !schemas.contains_key(base),
                "two types are named {base} in the document, the second {name}: give one of them a schema_name of its own"
            );
        }
    }

    /// Every operation of the document, with its method and its path.
    fn operations(document: &Value) -> Vec<(String, String, &Value)> {
        let mut out = Vec::new();
        for (path, item) in document["paths"].as_object().expect("the paths") {
            for (method, operation) in item.as_object().expect("a path item") {
                out.push((method.to_uppercase(), path.clone(), operation));
            }
        }
        out
    }

    #[test]
    fn every_route_is_in_the_document_and_nothing_else_is() {
        let document = document();
        let held: BTreeSet<(String, String, String)> = operations(&document)
            .into_iter()
            .map(|(method, path, operation)| {
                let id = operation["operationId"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                (id, method, path)
            })
            .collect();
        let routes: BTreeSet<(String, String, String)> = ROUTES
            .iter()
            .map(|route| {
                (
                    route.id.to_owned(),
                    route.method.name().to_owned(),
                    route.path.to_owned(),
                )
            })
            .collect();
        assert_eq!(
            held, routes,
            "the operations of the document are not the routes of ROUTES in routes.rs: the document is made from the table, and document() in document.rs writes one operation per route"
        );
        let file: Value = serde_json::from_slice(&std::fs::read(file()).unwrap_or_default())
            .unwrap_or(Value::Null);
        for route in ROUTES {
            let method = route.method.name().to_lowercase();
            assert!(
                file["paths"][route.path][&method].is_object(),
                "the route {} ({} {}) is not in {FILE}: run {WRITE} to write the file anew from the table, and read the diff",
                route.id,
                route.method.name(),
                route.path
            );
        }
    }

    #[test]
    fn installation_comes_first() {
        let document = document();
        assert_eq!(document["tags"][0]["name"], "installation");
        let tags: Vec<&str> = document["tags"]
            .as_array()
            .expect("the document holds a list here")
            .iter()
            .filter_map(|tag| tag["name"].as_str())
            .collect();
        let served: Vec<&str> = Resource::ALL
            .iter()
            .filter(|resource| !resource.reserved() && **resource != Resource::Other)
            .map(|resource| resource.name())
            .collect();
        assert_eq!(
            tags, served,
            "the tags of the document follow Resource::ALL"
        );
        assert!(
            document["info"]["description"]
                .as_str()
                .expect("the document holds a text here")
                .contains("asks GET /v1/installation first"),
            "the description of the document says that a client asks GET /v1/installation first"
        );
        let installation = route("installation.get").expect("the route of the installation");
        let answer = &document["paths"][installation.path]["get"]["responses"]["200"]["content"]["application/json"]
            ["schema"];
        assert_eq!(answer["$ref"], "#/components/schemas/Installation");
    }

    #[test]
    fn every_route_but_the_one_that_takes_a_code_asks_for_the_bearer_scheme() {
        let document = document();
        assert_eq!(document["security"], json!([{ SCHEME: [] }]));
        let schemes = document["components"]["securitySchemes"]
            .as_object()
            .expect("the document holds an object here");
        assert_eq!(
            schemes.keys().collect::<Vec<_>>(),
            [SCHEME],
            "the document has one security scheme"
        );
        assert_eq!(
            schemes[SCHEME]["type"], "http",
            "the scheme {SCHEME} of the document is a bearer credential in the header Authorization"
        );
        assert_eq!(schemes[SCHEME]["scheme"], "bearer");
        let mut code = 0;
        for route in ROUTES {
            let method = route.method.name().to_lowercase();
            let security = &document["paths"][route.path][&method]["security"];
            let expected = match route.takes {
                Takes::Credential | Takes::Installation => json!([{ SCHEME: [] }]),
                Takes::Code => {
                    code += 1;
                    json!([])
                }
            };
            assert_eq!(
                security, &expected,
                "the route {} asks for {security} in the document, where it takes {:?} at the door: a route that takes a credential asks for the scheme {SCHEME} and the route that takes a code for none. Read operation() in document.rs",
                route.id, route.takes
            );
        }
        assert_eq!(code, 1, "one route takes a code");
        assert_eq!(
            route("open.redeem").map(|route| route.takes),
            Some(Takes::Code)
        );
    }

    /// Every object of a value, with its pointer.
    fn objects<'a>(value: &'a Value, at: &str, out: &mut Vec<(String, &'a Map<String, Value>)>) {
        match value {
            Value::Object(fields) => {
                out.push((at.to_owned(), fields));
                for (name, field) in fields {
                    objects(field, &format!("{at}/{name}"), out);
                }
            }
            Value::Array(items) => {
                for (n, item) in items.iter().enumerate() {
                    objects(item, &format!("{at}/{n}"), out);
                }
            }
            _ => {}
        }
    }

    /// Every schema of the document by its pointer: each definition, and each schema of a
    /// parameter, a body, an answer or a frame.
    pub(crate) fn schemas_of(document: &Value) -> Map<String, Value> {
        let mut all = Vec::new();
        objects(document, "", &mut all);
        all.into_iter()
            .filter(|(at, _)| {
                let definition = at
                    .strip_prefix("/components/schemas/")
                    .is_some_and(|name| !name.contains('/'));
                let used = at.starts_with("/paths/")
                    && (at.ends_with("/schema")
                        || (at.contains("/x-hive-frames/") && at.ends_with("/data")));
                definition || used
            })
            .map(|(at, fields)| (at, Value::Object(fields.clone())))
            .collect()
    }

    #[test]
    fn no_parameter_is_a_cookie_and_no_answer_sets_one() {
        let document = document();
        let mut all = Vec::new();
        objects(&document, "", &mut all);
        for (at, fields) in &all {
            assert!(
                fields.get("in") != Some(&json!("cookie")),
                "the document takes a cookie at {at}: the API reads its credential from Authorization alone, and no parameter is a cookie (door.rs)"
            );
            assert!(
                !fields
                    .keys()
                    .any(|name| name.eq_ignore_ascii_case("set-cookie")),
                "an answer of the document sets a cookie at {at}: no answer of the API sets one (door.rs)"
            );
            if at.starts_with("/components/securitySchemes/") {
                assert_ne!(fields.get("in"), Some(&json!("cookie")), "{at}");
            }
        }
        let headers: BTreeSet<&str> = ROUTES
            .iter()
            .flat_map(|route| {
                [200, 201, 400, 401, 405, 500]
                    .map(|status| crate::contract::door::headers(status, &[route.method]))
            })
            .flatten()
            .map(|(name, _)| name)
            .collect();
        assert!(
            !headers
                .iter()
                .any(|name| name.eq_ignore_ascii_case("set-cookie")),
            "no answer of the door gives Set-Cookie: the door holds no cookie"
        );
    }

    #[test]
    fn every_route_documents_the_refusals_of_the_door_and_of_find() {
        let document = document();
        let token = Token::from_bytes([3; 32]);
        for route in ROUTES {
            let method = route.method.name().to_lowercase();
            let responses = &document["paths"][route.path][&method]["responses"];
            let documented: BTreeSet<String> = responses
                .as_object()
                .expect("the document holds an object here")
                .values()
                .filter_map(|answer| answer["x-hive-codes"].as_array())
                .flatten()
                .filter_map(|code| code.as_str().map(str::to_owned))
                .collect();
            let name = |code: ErrorCode| {
                serde_json::to_value(code)
                    .expect("a value of the test writes as JSON")
                    .as_str()
                    .expect("a value of the test writes as JSON")
                    .to_owned()
            };
            let path = route.example_path();
            let page = Token::from_bytes([4; 32]);
            let under = Under {
                port: 7810,
                token: &token,
                page: &page,
                dev: "http://localhost:5173",
            };
            let door = cases(&under, route.method.name(), &path);
            let mut needed: BTreeSet<String> = door
                .iter()
                .filter_map(|case| case.expect.err())
                .map(name)
                .collect();
            // Any route may belong to a resource that a server does not serve yet, and be asked of one
            // that still starts.
            needed.extend(
                [
                    ErrorCode::NotFound,
                    ErrorCode::MethodNotAllowed,
                    ErrorCode::NotBuilt,
                    ErrorCode::Busy,
                ]
                .map(name),
            );
            needed.extend(route.errors.iter().map(|code| name(*code)));
            let missing: Vec<&String> = needed.difference(&documented).collect();
            assert!(
                missing.is_empty(),
                "the route {} does not document {missing:?}, which the door, find, a server that does not serve its resource yet or still starts, or the route answers it with: refusals() in document.rs lists every code of the door, of find, of a resource not served yet, of a server that starts and of the route",
                route.id
            );
            for (status, answer) in responses
                .as_object()
                .expect("the document holds an object here")
            {
                let Some(codes) = answer["x-hive-codes"].as_array() else {
                    assert_eq!(status, &route.answer.status().to_string(), "{}", route.id);
                    continue;
                };
                for code in codes {
                    let code: ErrorCode = serde_json::from_value(code.clone())
                        .expect("the JSON of the test reads as its type");
                    assert_eq!(code.status().to_string(), *status, "{} {code:?}", route.id);
                }
                assert_eq!(
                    answer["content"]["application/json"]["schema"]["$ref"],
                    "#/components/schemas/Problem"
                );
            }
            let credential =
                documented.contains("token_missing") && documented.contains("token_refused");
            assert_eq!(
                credential,
                route.takes != Takes::Code,
                "the route {} documents the refusals of a credential where it takes none, or none where it takes one",
                route.id
            );
        }
    }

    /// A schema with every reference of the document or of the exported schema put in its place.
    fn inlined(schema: &Value, defs: &Map<String, Value>, depth: u8) -> Value {
        match schema {
            Value::Object(fields) => {
                if let Some(Value::String(target)) = fields.get("$ref") {
                    let name = target
                        .rsplit_once('/')
                        .map(|(_, name)| name)
                        .unwrap_or(target);
                    assert!(depth < 32, "a reference to {target} past a depth of 32");
                    let def = defs
                        .get(name)
                        .unwrap_or_else(|| panic!("no definition {target}"));
                    return inlined(def, defs, depth + 1);
                }
                let mut out = Map::new();
                for (name, field) in fields {
                    out.insert(name.clone(), inlined(field, defs, depth));
                }
                Value::Object(out)
            }
            Value::Array(items) => Value::Array(
                items
                    .iter()
                    .map(|item| inlined(item, defs, depth))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// The envelope of an event, from a schema whose definitions are `defs`: its properties, each
    /// with its references in place, and the names it requires.
    fn envelope_of(schema: &Value, defs: &Map<String, Value>) -> (Map<String, Value>, Value) {
        let properties = schema["properties"]
            .as_object()
            .expect("the envelope names its fields")
            .iter()
            .map(|(name, field)| (name.clone(), inlined(field, defs, 0)))
            .collect();
        (properties, schema["required"].clone())
    }

    /// The differences of two envelopes, name by name and rule by rule.
    pub(crate) fn differences(
        ours: &(Map<String, Value>, Value),
        core: &(Map<String, Value>, Value),
    ) -> Vec<String> {
        let mut out = Vec::new();
        let names: BTreeSet<&String> = ours.0.keys().chain(core.0.keys()).collect();
        for name in names {
            match (ours.0.get(name), core.0.get(name)) {
                (Some(ours), Some(core)) if ours != core => {
                    let mut ours_all = Vec::new();
                    let mut core_all = Vec::new();
                    objects(ours, name, &mut ours_all);
                    objects(core, name, &mut core_all);
                    let rules = |all: &[(String, &Map<String, Value>)]| -> BTreeSet<String> {
                        all.iter()
                            .flat_map(|(at, fields)| {
                                fields
                                    .iter()
                                    .filter(|(_, value)| !value.is_object() && !value.is_array())
                                    .map(move |(rule, value)| format!("{at}/{rule} = {value}"))
                            })
                            .collect()
                    };
                    let (a, b) = (rules(&ours_all), rules(&core_all));
                    out.push(format!(
                        "{name}: the document has {:?}, hive-core has {:?}",
                        a.difference(&b).collect::<Vec<_>>(),
                        b.difference(&a).collect::<Vec<_>>()
                    ));
                }
                (Some(_), None) => out.push(format!("{name}: in the document, not in hive-core")),
                (None, Some(_)) => out.push(format!("{name}: in hive-core, not in the document")),
                _ => {}
            }
        }
        if ours.1 != core.1 {
            out.push(format!(
                "required: the document has {}, hive-core has {}",
                ours.1, core.1
            ));
        }
        out
    }

    #[test]
    fn the_envelope_of_the_document_is_the_envelope_of_hive_core() {
        let document = document();
        let defs = document["components"]["schemas"]
            .as_object()
            .expect("the document holds an object here");
        let ours = envelope_of(&defs["Event"], defs);
        let exported = hive_core::schema::event().to_value();
        let core = envelope_of(
            &exported,
            exported["$defs"]
                .as_object()
                .expect("the document holds an object here"),
        );
        assert!(ours.0.len() >= 12, "{:?}", ours.0.keys());
        let differences = differences(&ours, &core);
        assert!(
            differences.is_empty(),
            "the envelope of an event in the document differs from the exported schema of hive-core ({EVENT_SCHEMA}), name by name and rule by rule: {differences:#?}. envelope() in live.rs writes the envelope as hive-core does: follow hive-core and run {WRITE}"
        );
        assert_eq!(document["x-hive-event-schema"], EVENT_SCHEMA);
        assert_eq!(
            defs["Event"]["properties"]["data"],
            json!({ "type": "object" })
        );
    }

    #[test]
    fn the_comparison_of_envelopes_sees_one_rule() {
        let document = document();
        let defs = document["components"]["schemas"]
            .as_object()
            .expect("the document holds an object here");
        let ours = envelope_of(&defs["Event"], defs);
        let mut changed = ours.clone();
        changed.0["kind"]["maxLength"] = json!(65);
        let differences = differences(&changed, &ours);
        assert_eq!(differences.len(), 1, "{differences:?}");
        assert!(differences[0].contains("maxLength = 65"), "{differences:?}");
    }

    #[test]
    fn the_stream_names_its_frames_and_its_times() {
        let document = document();
        let live = route("events.live").expect("the route is in the table of routes");
        let operation = &document["paths"][live.path]["get"];
        let answer = &operation["responses"]["200"];
        let frames: Vec<&str> = answer["content"][CONTENT_TYPE]["x-hive-frames"]
            .as_array()
            .expect("the document holds a list here")
            .iter()
            .filter_map(|frame| frame["event"].as_str())
            .collect();
        assert_eq!(frames, ["event", "reset", "caught_up"]);
        assert_eq!(answer["x-hive-stream"]["retry_ms"], RETRY_MS);
        let header = operation["parameters"]
            .as_array()
            .expect("the document holds a list here")
            .iter()
            .find(|parameter| parameter["name"] == LAST_EVENT_ID)
            .expect("the header of a reconnect");
        assert_eq!(header["in"], "header");
        assert_eq!(header["schema"]["$ref"], "#/components/schemas/Cursor");
    }

    /// The operation of a route in the document.
    fn operation_of<'a>(document: &'a Value, route: &Route) -> &'a Value {
        &document["paths"][route.path][route.method.name().to_lowercase()]
    }

    #[test]
    fn every_header_that_the_door_sets_stands_in_the_document() {
        let document = document();
        for route in ROUTES {
            let responses = operation_of(&document, route)["responses"]
                .as_object()
                .unwrap_or_else(|| {
                    panic!("the route {} has its answers in the document", route.id)
                });
            for (status, answer) in responses {
                let status: u16 = status
                    .parse()
                    .unwrap_or_else(|_| panic!("{status} of {} is a status", route.id));
                let allow: Vec<Method> = ROUTES
                    .iter()
                    .filter(|other| other.path == route.path)
                    .map(|other| other.method)
                    .collect();
                let mut set = crate::contract::door::headers(status, &allow);
                if status == 405 {
                    set.extend(crate::contract::door::refused(ErrorCode::MethodNotAllowed));
                }
                for (name, value) in set {
                    let header = &answer["headers"][name];
                    let header = match header["$ref"].as_str() {
                        Some(pointer) => document
                            .pointer(pointer.trim_start_matches('#'))
                            .unwrap_or(&Value::Null),
                        None => header,
                    };
                    let schema = &header["schema"];
                    let said = match schema["pattern"].as_str() {
                        Some(pattern) => {
                            Regex::new(pattern).is_ok_and(|pattern| pattern.is_match(&value))
                        }
                        None => schema["enum"]
                            .as_array()
                            .is_some_and(|values| values.contains(&Value::from(value.as_str()))),
                    };
                    assert!(
                        said,
                        "the answer {status} of {} does not say the header {name}: {value}, which door::headers sets on it. The document writes the headers of every answer from door::headers in answer_headers() and header_components() of document.rs; run {WRITE}",
                        route.id
                    );
                    assert!(
                        header["description"]
                            .as_str()
                            .is_some_and(|text| !text.is_empty()),
                        "the header {name} of the answer {status} of {} has no sentence: door::about in door.rs says each header that door::headers sets",
                        route.id
                    );
                }
            }
        }
    }

    #[test]
    fn a_command_needs_the_header_that_names_it_and_is_answered_202_with_its_event() {
        let document = document();
        for route in ROUTES {
            let operation = operation_of(&document, route);
            let commands: Vec<&Value> = operation["parameters"]
                .as_array()
                .unwrap_or_else(|| panic!("the route {} has its parameters", route.id))
                .iter()
                .filter(|parameter| parameter["name"] == COMMAND)
                .collect();
            if route.answer.is_command() {
                assert_eq!(
                    commands,
                    [&json!({
                        "name": COMMAND,
                        "in": "header",
                        "required": true,
                        "description": COMMAND_ABOUT,
                        "schema": { "type": "string", "pattern": COMMAND_PATTERN },
                    })],
                    "the command {} needs the header {COMMAND} once: parameters() in document.rs; run {WRITE}",
                    route.id
                );
                let answer = &operation["responses"]["202"];
                let of = match route.id {
                    "budgets.set" => "BudgetAccepted",
                    "project-moves.confirm" => "MoveAccepted",
                    "kept-tasks.create" => "TaskAccepted",
                    _ => "Accepted",
                };
                assert_eq!(
                    answer["content"]["application/json"]["schema"]["$ref"],
                    format!("#/components/schemas/{of}"),
                    "the command {} is answered 202 with {of}",
                    route.id
                );
                assert!(
                    operation["responses"].get("200").is_none(),
                    "the command {} has a 200",
                    route.id
                );
            } else {
                assert!(
                    commands.is_empty(),
                    "{} is no command and takes the header {COMMAND}",
                    route.id
                );
            }
        }
    }

    #[test]
    fn every_route_takes_the_nonce_and_every_answer_names_the_proof() {
        let document = document();
        let resolved = |value: &Value| -> Value {
            match value["$ref"].as_str() {
                Some(pointer) => document
                    .pointer(pointer.trim_start_matches('#'))
                    .cloned()
                    .unwrap_or(Value::Null),
                None => value.clone(),
            }
        };
        for route in ROUTES {
            let operation = operation_of(&document, route);
            let nonces: Vec<Value> = operation["parameters"]
                .as_array()
                .unwrap_or_else(|| panic!("the route {} has its parameters", route.id))
                .iter()
                .map(resolved)
                .filter(|parameter| parameter["name"] == NONCE)
                .collect();
            assert_eq!(
                nonces,
                [json!({
                    "name": NONCE,
                    "in": "header",
                    "required": false,
                    "description": NONCE_ABOUT,
                    "schema": { "type": "string", "pattern": NONCE_PATTERN },
                })],
                "the route {} takes the header {NONCE} once, which no request needs: parameters() in document.rs; run {WRITE}",
                route.id
            );
            let responses = operation["responses"]
                .as_object()
                .unwrap_or_else(|| panic!("the route {} has its answers", route.id));
            for (status, answer) in responses {
                assert_eq!(
                    resolved(&answer["headers"][PROOF]),
                    json!({
                        "description": PROOF_ABOUT,
                        "required": false,
                        "schema": { "type": "string", "pattern": PROOF_PATTERN },
                    }),
                    "the answer {status} of {} names the header {PROOF}, which every answer to a request with a well-formed nonce carries: answer_headers() in document.rs; run {WRITE}",
                    route.id
                );
            }
        }
        let nonce = Regex::new(NONCE_PATTERN).expect("the form of a nonce is a pattern");
        let proof = Regex::new(PROOF_PATTERN).expect("the form of a proof is a pattern");
        let written = crate::contract::proof::Nonce::from_bytes([0xab; 16]);
        assert!(
            nonce.is_match(&written.text()) && nonce.is_match(&written.text().to_uppercase()),
            "the form of a nonce takes what a client writes, in either case"
        );
        assert!(
            !nonce.is_match(&"ab".repeat(15)) && !nonce.is_match(&"ab".repeat(17)),
            "the form of a nonce takes 32 digits and no other number"
        );
        let proven = crate::contract::proof::ProofKey::from_bytes([1; 32]).prove(&written);
        assert!(
            proof.is_match(&proven) && !proof.is_match(&proven.to_uppercase()),
            "the form of a proof takes what a server writes, in lower case alone: {proven}"
        );
    }

    /// The header `Allow` of a `405` is held to its form and to no list of its values: the `405`
    /// of every route refers to the one header `Allow` of the document, whose pattern takes the
    /// methods of every path and every method of the API, and no text of another form. So a path
    /// that gains a method leaves the header as it was, and the document only adds, where a list
    /// of whole values would give `GET` up for `GET, POST`.
    #[test]
    fn the_header_allow_is_held_to_its_form_and_not_to_its_values() {
        let document = document();
        let allow = &document["components"]["headers"]["Allow"];
        assert!(
            allow["schema"].get("enum").is_none(),
            "the header Allow of the document lists its values, so a path that gains a method takes one of them away: {allow}. header_components() in document.rs holds it to door::ALLOW_PATTERN"
        );
        assert_eq!(allow["schema"]["pattern"], door::ALLOW_PATTERN);
        let pattern = Regex::new(door::ALLOW_PATTERN).expect("the pattern of Allow reads");
        let allow_of = |methods: &[Method]| -> String {
            door::headers(405, methods)
                .into_iter()
                .find(|(name, _)| *name == "Allow")
                .map(|(_, value)| value)
                .expect("a 405 has Allow")
        };
        let mut values: BTreeSet<String> = ROUTES
            .iter()
            .map(|route| {
                let methods: Vec<Method> = ROUTES
                    .iter()
                    .filter(|other| other.path == route.path)
                    .map(|other| other.method)
                    .collect();
                allow_of(&methods)
            })
            .collect();
        values.extend(
            door::refused(ErrorCode::MethodNotAllowed)
                .into_iter()
                .filter(|(name, _)| *name == "Allow")
                .map(|(_, value)| value),
        );
        let lists: [&[Method]; 3] = [&[Method::Get], &[Method::Post], &Method::ALL];
        values.extend(lists.map(allow_of));
        for value in &values {
            assert!(
                pattern.is_match(value),
                "the form of Allow in the document does not take {value:?}, which door::headers writes"
            );
        }
        for other in [
            "",
            "get",
            "Get",
            "GET,POST",
            "GET ,POST",
            "GET,  POST",
            "GET POST",
            "GET, ",
            ", GET",
            " GET",
        ] {
            assert!(
                !pattern.is_match(other),
                "the form of Allow takes {other:?}, which is no list of methods in capitals separated by a comma and a space"
            );
        }
        for route in ROUTES {
            assert_eq!(
                operation_of(&document, route)["responses"]["405"]["headers"]["Allow"],
                json!({ "$ref": format!("{HEADERS}/Allow") }),
                "the 405 of {} does not refer to the one header Allow of the document",
                route.id
            );
        }
    }

    #[test]
    fn every_parameter_that_a_reader_takes_stands_in_the_document_as_it_reads() {
        let document = document();
        for route in ROUTES {
            let documented: Vec<&Value> = operation_of(&document, route)["parameters"]
                .as_array()
                .unwrap_or_else(|| {
                    panic!("the route {} has its parameters in the document", route.id)
                })
                .iter()
                .filter(|parameter| parameter["in"] == "query")
                .collect();
            let names: Vec<&str> = documented
                .iter()
                .filter_map(|parameter| parameter["name"].as_str())
                .collect();
            let params: Vec<&str> = route.query.params.iter().map(|param| param.name).collect();
            assert_eq!(
                names, params,
                "the document says the query parameters {names:?} of {}, where its reader takes {params:?}: parameters() in document.rs writes each Param of the route",
                route.id
            );
            for (param, parameter) in route.query.params.iter().zip(&documented) {
                let place = format!("the parameter {} of {}", param.name, route.id);
                let description = parameter["description"].as_str().unwrap_or_default();
                assert!(
                    description.starts_with(param.about) && !param.about.is_empty(),
                    "{place} has not its own sentence in the document"
                );
                let default = match param.default {
                    Default::None => Value::Null,
                    Default::Flag(flag) => Value::from(flag),
                    Default::Whole(whole) => Value::from(whole),
                };
                assert_eq!(
                    parameter["schema"]
                        .get("default")
                        .cloned()
                        .unwrap_or(Value::Null),
                    default,
                    "{place} has another default in the document than its reader takes"
                );
                let item = if param.list {
                    assert_eq!(parameter["schema"]["type"], "array", "{place} is a list");
                    &parameter["schema"]["items"]
                } else {
                    &parameter["schema"]
                };
                assert!(
                    item.as_object().is_some_and(|fields| !fields.is_empty()),
                    "{place} has no schema of its value"
                );
            }
        }
        let runs = route("runs.list").expect("the route runs.list");
        let limit = operation_of(&document, runs)["parameters"]
            .as_array()
            .and_then(|parameters| parameters.iter().find(|p| p["name"] == "limit"))
            .expect("runs.list takes limit");
        assert_eq!(
            (
                &limit["schema"]["minimum"],
                &limit["schema"]["maximum"],
                &limit["schema"]["default"]
            ),
            (&json!(1), &json!(1000), &json!(100)),
            "limit is not 1 to 1000 with 100 by default in the document"
        );
        let events = route("events.list").expect("the route events.list");
        let installation = operation_of(&document, events)["parameters"]
            .as_array()
            .and_then(|parameters| parameters.iter().find(|p| p["name"] == "installation"))
            .expect("events.list takes installation");
        assert_eq!(installation["schema"]["default"], json!(true));
    }
}
