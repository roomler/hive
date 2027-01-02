//! The part of the check that asks every refusal that a client can provoke, each answered with its
//! status and its code, and the one list of the codes that no request provokes.
//!
//! A refusal holds for a class of routes, and the check asks it on every route of its class
//! ([`Class`]). The cases are built by [`cases`] from the table of routes and the descriptors of
//! their queries, so a route added to the table is asked every case of its classes with no change
//! here, and a test of this module holds it so. Where the contract decides a refusal by the reader
//! of a route's query, the case expects what that reader gives: its code and the parameter that it
//! names.

use std::collections::BTreeSet;

use hive_api::contract::command::COMMAND;
use hive_api::contract::cursor::Cursor;
use hive_api::contract::door::{BODY_MOST, Code};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::launch;
use hive_api::contract::live::{CaughtUp, Frame, LAST_EVENT_ID, Reset, ResetReason, STREAMS_MOST};
use hive_api::contract::query::Param;
use hive_api::contract::resource::Resource;
use hive_api::contract::routes::{Answer, Method, ROUTES, Route, Takes};
use serde_json::Value;

use super::{Answer as Answered, Check, Whole, cursor_of};

/// The codes that no request of a client provokes from a server without faults, each with the
/// reason. Every other code of [`ErrorCode::ALL`] is asked by a case of the check, and a test of
/// the check holds it so: the codes of a command by the commands of the inbox
/// ([`Check::inbox_commands`]).
pub const UNPROVOKABLE: &[(ErrorCode, &str)] = &[(
    ErrorCode::Internal,
    "a fault of the server, which no request provokes from a server without faults",
)];

/// The id of the command of each case of a budget that is refused, which no command is answered by, since a
/// server answers those cases before it runs anything.
const REFUSED_COMMAND: &str = "019af463-8f9b-7c01-8abc-0123456789ab";

/// The id of the command of the case of an id that names nothing on the command `route`, another one for each
/// route: a server may keep the answer of a command that it refused, and the same id with another path is then
/// `409 command_conflict`.
fn command_on(route: &str) -> String {
    let at = ROUTES.iter().take_while(|known| known.id != route).count();
    format!("019af463-8f9b-7c02-8abc-{at:012x}")
}

/// A body that the request of the command `route` reads, which a case sends where it asks what
/// comes after the body.
fn fitting(route: &str) -> String {
    match route {
        "inbox.answer" => r#"{"choice":0}"#,
        "inbox.defer" => r#"{"until":"2026-12-06T11:00:00.000Z"}"#,
        "inbox.rules.confirm" => OTHER_RULES,
        "project-moves.confirm" => {
            r#"{"project":"019af463-8f9b-7abc-8abc-0123456789ab","shown":"sha256:0000000000000000000000000000000000000000000000000000000000000000","said":"gone"}"#
        }
        "templates.confirm" => OTHER_TEMPLATES,
        "unknown-events.accept" => OTHER_LIST,
        "account-order.set" => {
            r#"{"order":["019af463-8f9b-7abc-8abc-0123456789ab"],"seen":["019af463-8f9b-7abc-8abc-0123456789ab"]}"#
        }
        "account-order.skip" => {
            r#"{"account":"019af463-8f9b-7abc-8abc-0123456789ab","skipped":true,"until":null}"#
        }
        "kept-tasks.change" => r#"{"seen":"019af463-8f9b-7abc-8abc-0123456789ab","status":"doing"}"#,
        "kept-tasks.tick" => {
            r#"{"seen":"019af463-8f9b-7abc-8abc-0123456789ab","evidence":{"kind":"agent","commit":null}}"#
        }
        "kept-tasks.untick" => r#"{"tick":"019af463-8f9b-7abc-8abc-0123456789ab"}"#,
        "proposals.decide" => {
            r#"{"verdict":"rejected","diff":"sha256:0000000000000000000000000000000000000000000000000000000000000000"}"#
        }
        "secrets.rotated" => r#"{"guard":"guarded"}"#,
        "secrets.scope" => {
            r#"{"scope":{"projects":{"kind":"every"},"roles":{"kind":"every"},"nodes":{"kind":"every"}}}"#
        }
        "secrets.use" => r#"{"grant":"invented-grant"}"#,
        _ => "",
    }
    .to_owned()
}

/// A confirmation of standing rules that no file declares.
const OTHER_RULES: &str = r#"{"rules":"sha256:0000000000000000000000000000000000000000000000000000000000000000","seen":null}"#;

/// A yes to a list of lost events that no server gives.
const OTHER_LIST: &str =
    r#"{"shown":"sha256:0000000000000000000000000000000000000000000000000000000000000000"}"#;

/// A confirmation of templates that no file declares.
const OTHER_TEMPLATES: &str = r#"{"templates":"sha256:0000000000000000000000000000000000000000000000000000000000000000","seen":null}"#;

/// An id of the form of every id of the API that the seed log holds nowhere.
const UNKNOWN_ID: &str = "019af463-8f9b-7abc-8abc-0123456789ab";

/// A handle of the vault that names nothing, percent-encoded as one segment as the path of a route
/// of `secrets` takes it: an id of the form of an id would not read as a handle, which is
/// `400 bad_parameter` (the module doc of `routes.rs`, step 2) and not a handle that names
/// nothing. A segment of a path is a handle where the route writes it as the literal `{handle}`,
/// as every route of `secrets` with one in its path does.
const UNKNOWN_HANDLE: &str = "vault%3Aclient%2Fnothing";

/// A value that no parameter reads: no number, no flag, no id, no name, no kind, no day, no time,
/// no value of a closed list, and no cursor or page token, whose alphabet it lies outside.
const UNREADABLE: &str = "~";

/// The pairs of parameters that a reader refuses together, each read alone: a parameter, a
/// parameter beside it with the value that the reader refuses beside it and one that it takes, and
/// a value of the first. `ended_since` gives only runs that have ended, so it is refused beside
/// `ended=false` and taken beside `ended=true`.
const APART: &[(&str, &str, &str, &str, &str)] = &[(
    "ended_since",
    "ended",
    "false",
    "true",
    "2026-12-06T09:00:00.000Z",
)];

/// The class of routes that a refusal holds for. The check asks each refusal on every route of its
/// class.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Class {
    /// Every reserved resource, at its path and at a path below it: `501 not_built`.
    Reserved,
    /// Every route of a resource that the server does not name under `serves`: `501 not_built`,
    /// as it is asked and with a query that its reader would refuse, since such a route is
    /// answered before its query is read.
    Unserved,
    /// Every command of a session, while the setting steer is off: `422 command_refused`, as it
    /// is asked and with a query that its reader would refuse, since the door refuses it before
    /// its path, its query and its body are read. No server of this build turns the setting on.
    Off,
    /// Every route with an id in its path: an id that names nothing, `404 not_found`. The id of a
    /// route of `secrets` is a handle, and the case names a handle that names nothing.
    WithId,
    /// The path of every route under each method of the contract that the path does not take:
    /// `405`, with the methods of the path in `Allow`.
    OtherMethod,
    /// Each method of the contract, in lower case and in mixed case, on the first route that takes
    /// its capital form: a method that is none, `405` with `Allow: GET, POST`.
    MethodCase,
    /// Every route: a parameter name that the route does not take.
    UnknownName,
    /// Every route that takes a parameter: its first parameter given twice.
    NameTwice,
    /// Every parameter of every route: a value that does not read.
    Unreadable,
    /// Each bound of each parameter that has bounds, on each route that takes it: the value past
    /// the bound is refused, and the value at it is answered, or on a route with an id in its path
    /// `404 not_found`, since the id of the case names nothing.
    Bound,
    /// Each pair of [`APART`] on each route that takes both: the value that the reader refuses
    /// beside the first is refused, and the one that it takes is answered.
    Apart,
    /// Every route that takes a page token: one that no page made.
    PageToken,
    /// Every route that takes projects: one that names nothing.
    UnknownProject,
    /// Every route that takes no body, every `GET` and `POST /v1/codes`: a body.
    BodyOnNone,
    /// Every route: a body past [`BODY_MOST`].
    BodyTooLarge,
    /// Every route that takes a body: one that is no JSON, and one that is no object, though a reader
    /// may take a list for the values of one.
    BodyNoObject,
    /// Every route that takes a one-time code in its body: a body that names none, and codes that
    /// the server did not make.
    Code,
    /// Each code of a command, on the commands of the inbox and an item of the seed log that
    /// waits ([`Check::inbox_commands`]).
    Command,
    /// Every route that takes a cursor: one ahead of the log, by its parameter, and on a stream by
    /// `Last-Event-ID` as well. A list refuses it with `410 cursor_unknown`, and a stream answers
    /// it with a `reset`.
    CursorAhead,
}

/// What a case expects.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Expect {
    /// The refusal with this code, naming this parameter where it is given.
    Refused {
        code: ErrorCode,
        parameter: Option<String>,
    },
    /// The answer of the route, a stream for a route of a stream: a request within every bound.
    Answered,
    /// A stream that gives `retry`, a `reset` of `cursor_unknown` with the newest cursor, and
    /// `caught_up` with it.
    Reset,
}

impl Expect {
    fn refused(code: ErrorCode) -> Self {
        Self::Refused {
            code,
            parameter: None,
        }
    }

    fn naming(code: ErrorCode, parameter: &str) -> Self {
        Self::Refused {
            code,
            parameter: Some(parameter.to_owned()),
        }
    }
}

/// One case of a refusal.
#[derive(Clone, Debug)]
pub(super) struct Refusal {
    /// The class that it holds for.
    pub(super) class: Class,
    /// The route that it is asked on, by its id, or the reserved resource by its name.
    pub(super) on: &'static str,
    /// What the case tries.
    pub(super) name: String,
    method: String,
    target: String,
    /// The headers beside those of a request that passes the door.
    more: Vec<(&'static str, String)>,
    body: Vec<u8>,
    /// Whether the route answers a stream.
    stream: bool,
    expect: Expect,
}

impl Refusal {
    fn on(
        class: Class,
        route: &Route,
        name: impl Into<String>,
        target: String,
        expect: Expect,
    ) -> Self {
        Self {
            class,
            on: route.id,
            name: name.into(),
            method: route.method.name().to_owned(),
            target,
            more: Vec::new(),
            body: Vec::new(),
            stream: matches!(route.answer, Answer::Stream(_)),
            expect,
        }
    }

    fn with_body(self, body: impl Into<Vec<u8>>) -> Self {
        Self {
            body: body.into(),
            ..self
        }
    }

    fn under(self, method: impl Into<String>) -> Self {
        Self {
            method: method.into(),
            stream: false,
            ..self
        }
    }
}

/// The schema of one value of a parameter, of each value for a list, with a reference replaced by
/// the schema that it names, and the name of that schema.
fn value_schema(param: &Param) -> (Option<String>, Value) {
    let mut generator = hive_core::schema::settings().into_generator();
    let schema = (param.value)(&mut generator).to_value();
    let name = schema
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|reference| reference.rsplit('/').next())
        .map(str::to_owned);
    let resolved = name
        .as_ref()
        .and_then(|name| generator.definitions().get(name).cloned())
        .unwrap_or(schema);
    (name, resolved)
}

/// The bounds of a number that a schema states, each as what it is, the value past it, and the
/// value at it where the bound takes one.
fn bounds(schema: &Value) -> Vec<(&'static str, i64, Option<i64>)> {
    let bound = |key: &str| schema.get(key).and_then(Value::as_i64);
    let mut bounds = Vec::new();
    if let Some(least) = bound("minimum") {
        bounds.push(("the least", least - 1, Some(least)));
    }
    if let Some(most) = bound("maximum") {
        bounds.push(("the most", most + 1, Some(most)));
    }
    if let Some(above) = bound("exclusiveMinimum") {
        bounds.push(("the bound below", above, None));
    }
    if let Some(below) = bound("exclusiveMaximum") {
        bounds.push(("the bound above", below, None));
    }
    bounds
}

/// What the reader of a route's query gives for `pairs`: its refusal, or `None` where it reads
/// them, so that the case is not one of a refusal.
fn read(route: &Route, pairs: &[(&str, &str)]) -> Option<Expect> {
    (route.query.read)(pairs)
        .err()
        .map(|refused| Expect::naming(refused.error, &refused.parameter))
}

/// The target of a route with a query.
fn with_query(route: &Route, query: &str) -> String {
    format!("{}?{query}", route.example_path())
}

/// A method written with its letters in capitals and in lower case by turns, from a capital.
fn mixed(capital: &str) -> String {
    capital
        .chars()
        .enumerate()
        .map(|(at, letter)| {
            if at % 2 == 0 {
                letter
            } else {
                letter.to_ascii_lowercase()
            }
        })
        .collect()
}

/// Every case of a refusal on the routes of `routes`, with `ahead` a cursor ahead of the log. The
/// check asks them on [`ROUTES`]; a test builds them on a scratch copy with a route more.
pub(super) fn cases(routes: &[Route], ahead: Option<&str>) -> Vec<Refusal> {
    let mut cases = Vec::new();
    for reserved in Resource::ALL.into_iter().filter(|r| r.reserved()) {
        for path in [
            format!("/v1/{}", reserved.name()),
            format!("/v1/{}/x", reserved.name()),
        ] {
            cases.push(Refusal {
                class: Class::Reserved,
                on: reserved.name(),
                name: format!("the reserved resource {}", reserved.name()),
                method: "GET".to_owned(),
                target: path,
                more: Vec::new(),
                body: Vec::new(),
                stream: false,
                expect: Expect::refused(ErrorCode::NotBuilt),
            });
        }
    }
    for route in routes.iter().filter(|route| route.path.contains('{')) {
        let mut path = String::new();
        for segment in route.path.split('/').skip(1) {
            path.push('/');
            path.push_str(match segment {
                "{handle}" => UNKNOWN_HANDLE,
                _ if segment.starts_with('{') => UNKNOWN_ID,
                _ => segment,
            });
        }
        let mut case = Refusal::on(
            Class::WithId,
            route,
            format!("an id that names nothing on {}", route.id),
            path,
            Expect::refused(ErrorCode::NotFound),
        );
        // A server reads the body before it looks the id up (the module doc of routes.rs, steps
        // 4 and 5), and a command its header, so the case of a command sends a body that reads.
        if route.answer.is_command() {
            case.more.push((COMMAND, command_on(route.id)));
            case.body = fitting(route.id).into_bytes();
        }
        cases.push(case);
    }
    let mut paths: Vec<&str> = Vec::new();
    for route in routes {
        if paths.contains(&route.path) {
            continue;
        }
        paths.push(route.path);
        for method in Method::ALL {
            if routes
                .iter()
                .any(|other| other.path == route.path && other.method == method)
            {
                continue;
            }
            cases.push(
                Refusal::on(
                    Class::OtherMethod,
                    route,
                    format!("the path of {} under {}", route.id, method.name()),
                    route.example_path(),
                    Expect::refused(ErrorCode::MethodNotAllowed),
                )
                .under(method.name()),
            );
        }
    }
    for method in Method::ALL {
        let Some(route) = routes.iter().find(|route| route.method == method) else {
            continue;
        };
        let capital = method.name();
        for (form, written) in [
            ("lower", capital.to_ascii_lowercase()),
            ("mixed", mixed(capital)),
        ] {
            cases.push(
                Refusal::on(
                    Class::MethodCase,
                    route,
                    format!(
                        "the method {capital} in {form} case, {written}, on {}",
                        route.id
                    ),
                    route.example_path(),
                    Expect::refused(ErrorCode::MethodNotAllowed),
                )
                .under(written),
            );
        }
    }
    for route in routes {
        query_cases(&mut cases, route, ahead);
        body_cases(&mut cases, route);
    }
    cases
}

/// The cases of the query of a route.
fn query_cases(cases: &mut Vec<Refusal>, route: &Route, ahead: Option<&str>) {
    let id = route.id;
    let mut found: Vec<(Class, String, String, Option<Expect>)> = vec![(
        Class::UnknownName,
        format!("a parameter that {id} does not take"),
        "nothing=1".to_owned(),
        read(route, &[("nothing", "1")]),
    )];
    if let Some(first) = route.query.params.first() {
        found.push((
            Class::NameTwice,
            format!("the parameter {} twice on {id}", first.name),
            format!("{0}=1&{0}=1", first.name),
            read(route, &[(first.name, "1"), (first.name, "1")]),
        ));
    }
    for param in route.query.params {
        let name = param.name;
        found.push((
            Class::Unreadable,
            format!("a value of {name} that does not read, on {id}"),
            format!("{name}={UNREADABLE}"),
            read(route, &[(name, UNREADABLE)]),
        ));
        let (schema_name, schema) = value_schema(param);
        for (bound, past, at) in bounds(&schema) {
            let past = past.to_string();
            found.push((
                Class::Bound,
                format!("{name} past {bound}, on {id}"),
                format!("{name}={past}"),
                read(route, &[(name, &past)]),
            ));
            if let Some(at) = at {
                found.push((
                    Class::Bound,
                    format!("{name} at {bound}, on {id}"),
                    format!("{name}={at}"),
                    // The example of an id names nothing in the seed log, which a server finds
                    // once it read the query: a value that is refused is told before that.
                    Some(if route.path.contains('{') {
                        Expect::refused(ErrorCode::NotFound)
                    } else {
                        Expect::Answered
                    }),
                ));
            }
        }
        match schema_name.as_deref() {
            Some("PageToken") => found.push((
                Class::PageToken,
                format!("a page token that no page made, on {id}"),
                format!("{name}=x"),
                Some(Expect::naming(ErrorCode::BadParameter, name)),
            )),
            Some("ProjectId") => found.push((
                Class::UnknownProject,
                format!("a project that names nothing, on {id}"),
                format!("{name}={UNKNOWN_ID}"),
                Some(Expect::naming(ErrorCode::BadParameter, name)),
            )),
            Some("Cursor") => {
                let Some(ahead) = ahead else {
                    continue;
                };
                let stream = matches!(route.answer, Answer::Stream(_));
                let expect = if stream {
                    Expect::Reset
                } else {
                    Expect::refused(ErrorCode::CursorUnknown)
                };
                found.push((
                    Class::CursorAhead,
                    format!("a cursor ahead of the log by {name}, on {id}"),
                    format!("{name}={ahead}"),
                    Some(expect.clone()),
                ));
                if stream {
                    cases.push(Refusal {
                        more: vec![(LAST_EVENT_ID, ahead.to_owned())],
                        ..Refusal::on(
                            Class::CursorAhead,
                            route,
                            format!("a cursor ahead of the log by {LAST_EVENT_ID}, on {id}"),
                            route.example_path(),
                            expect,
                        )
                    });
                }
            }
            _ => {}
        }
    }
    for (first, beside, refused, taken, value) in APART {
        let takes = |name: &str| route.query.params.iter().any(|param| param.name == name);
        if !(takes(first) && takes(beside)) {
            continue;
        }
        for with in [refused, taken] {
            let pairs = [(*beside, *with), (*first, *value)];
            let expect = read(route, &pairs).unwrap_or(Expect::Answered);
            found.push((
                Class::Apart,
                format!("{first} beside {beside}={with}, on {id}"),
                format!("{beside}={with}&{first}={value}"),
                Some(expect),
            ));
        }
    }
    for (class, name, query, expect) in found {
        if let Some(expect) = expect {
            cases.push(Refusal::on(
                class,
                route,
                name,
                with_query(route, &query),
                expect,
            ));
        }
    }
}

/// The cases of the body of a route.
fn body_cases(cases: &mut Vec<Refusal>, route: &Route) {
    let id = route.id;
    let path = route.example_path();
    let on = |class: Class, name: String, code: ErrorCode| {
        Refusal::on(class, route, name, path.clone(), Expect::refused(code))
    };
    cases.push(
        on(
            Class::BodyTooLarge,
            format!("a body past BODY_MOST, on {id}"),
            ErrorCode::BodyTooLarge,
        )
        .with_body(vec![b' '; BODY_MOST + 1]),
    );
    if route.request.is_none() {
        cases.push(
            on(
                Class::BodyOnNone,
                format!("a body on {id}, which takes none"),
                ErrorCode::BadBody,
            )
            .with_body(*b"{}"),
        );
        return;
    }
    for (what, body) in [("no JSON", &b"code"[..]), ("no object", b"[]")] {
        cases.push(
            on(
                Class::BodyNoObject,
                format!("a body that is {what}, on {id}"),
                ErrorCode::BadBody,
            )
            .with_body(body),
        );
    }
    if route.takes != Takes::Code {
        return;
    }
    cases.push(
        on(
            Class::Code,
            format!("a body that names no code, on {id}"),
            ErrorCode::BadBody,
        )
        .with_body(*b"{}"),
    );
    let made = Code::from_bytes([7; 32]);
    for (form, text) in [
        ("that the server did not make", made.as_str().to_owned()),
        (
            "of another length",
            made.as_str()[..made.as_str().len() - 1].to_owned(),
        ),
        ("of another alphabet", format!("{}=", made.as_str())),
        ("the empty one", String::new()),
    ] {
        cases.push(
            on(
                Class::Code,
                format!("a code {form}, on {id}"),
                ErrorCode::CodeRefused,
            )
            .with_body(serde_json::json!({ "code": text }).to_string().into_bytes()),
        );
    }
}

/// The cases of the routes of `routes` whose ids `unserved` names, the routes of a resource that
/// the server does not serve: each as it is asked, and with a name that it does not take, which
/// its reader would refuse. Both are `501 not_built`, since the server answers such a route as
/// soon as it has found it (the module doc of `routes.rs`, step 1).
pub(super) fn unserved(routes: &[Route], unserved: &BTreeSet<&'static str>) -> Vec<Refusal> {
    let mut cases = Vec::new();
    for route in routes.iter().filter(|route| unserved.contains(route.id)) {
        for (name, target) in [
            (
                format!("{}, of a resource that the server does not serve", route.id),
                route.example_path(),
            ),
            (
                format!(
                    "{}, of a resource that the server does not serve, with a name that it does not take",
                    route.id
                ),
                with_query(route, "nothing=1"),
            ),
        ] {
            cases.push(Refusal {
                stream: false,
                ..Refusal::on(
                    Class::Unserved,
                    route,
                    name,
                    target,
                    Expect::refused(ErrorCode::NotBuilt),
                )
            });
        }
    }
    cases
}

/// Whether the route of the id `id` is a command of a session, which the door refuses while the
/// setting steer is off, before a server answers a route of a resource that it does not serve.
pub(super) fn off_by_steer(id: &str) -> bool {
    ROUTES
        .iter()
        .any(|route| route.id == id && launch::needs_setting(route))
}

/// The cases of the commands of a session among `routes`, which the door refuses while the setting
/// steer is off ([`launch::off`]): each as it is asked, and with a name that it does not take,
/// which its reader would refuse. Both are `422 command_refused`.
pub(super) fn off(routes: &[Route]) -> Vec<Refusal> {
    let mut cases = Vec::new();
    for route in routes.iter().filter(|route| launch::needs_setting(route)) {
        for (name, target) in [
            (
                format!("{}, while the setting steer is off", route.id),
                route.example_path(),
            ),
            (
                format!(
                    "{}, while the setting steer is off, with a name that it does not take",
                    route.id
                ),
                with_query(route, "nothing=1"),
            ),
        ] {
            cases.push(Refusal::on(
                Class::Off,
                route,
                name,
                target,
                Expect::refused(ErrorCode::CommandRefused),
            ));
        }
    }
    cases
}

/// Whether the refusals of a route are asked with the credential of a page (the module doc of check.rs).
fn of_a_page(route: &str) -> bool {
    route.starts_with("account-order.") || route == "proposals.decide"
}

impl Check {
    /// Every refusal that a client can provoke, on every route of its class, beside those of the
    /// door and of the cursors, which their own parts ask.
    pub(super) fn refusals(&mut self, whole: &Whole) {
        let ahead = ahead_of(&whole.newest);
        if ROUTES
            .iter()
            .any(|route| of_a_page(route.id) && self.serves(route.id))
        {
            self.page = self.open_page();
        }
        for case in cases(ROUTES, ahead.as_deref()) {
            // A route of a resource that the server does not serve keeps the cases of finding
            // the route, and has its own in place of every other.
            let found_first = matches!(
                case.class,
                Class::Reserved | Class::OtherMethod | Class::MethodCase
            );
            // A command of a session keeps them as well, and has its own in place of every
            // other while the setting steer is off.
            if found_first || (self.serves(case.on) && !off_by_steer(case.on)) {
                self.refuse(&case, whole);
            }
        }
        for case in unserved(ROUTES, &self.unserved) {
            if !off_by_steer(case.on) {
                self.refuse(&case, whole);
            }
        }
        for case in off(ROUTES) {
            self.refuse(&case, whole);
        }
        for route in ROUTES.iter().filter(|route| route.takes == Takes::Code) {
            self.code_twice(route);
        }
        if self.serves("inbox.answer") {
            self.inbox_commands(whole);
        }
        if self.serves("budgets.set") {
            self.budget_commands(whole);
        }
        if self.serves("account-order.set") {
            self.order_commands(whole);
        }
        self.streams_most();
    }

    /// Asks one case and holds its answer to what it expects.
    fn refuse(&mut self, case: &Refusal, whole: &Whole) {
        let place = format!(
            "{}, {} {} (the class {:?} on {})",
            case.name, case.method, case.target, case.class, case.on
        );
        match &case.expect {
            Expect::Refused { code, parameter } => {
                self.asked.insert(code.name());
                let mut headers = self.passing();
                if let (Some(page), true) = (&self.page, of_a_page(case.on)) {
                    headers.retain(|(name, _)| *name != "Authorization");
                    headers.push(("Authorization", format!("Bearer {}", page.as_str())));
                }
                headers.extend(case.more.iter().cloned());
                let Some(answer) =
                    self.ask(&place, &case.method, &case.target, &headers, &case.body)
                else {
                    return;
                };
                self.answer_headers(&place, &answer);
                self.refused_as(&place, &answer, *code, parameter.as_deref());
            }
            Expect::Answered if case.stream => {
                if let Some(stream) = self.open(&place, &case.target, &case.more)
                    && stream.status != 200
                {
                    self.fail(
                        &place,
                        format!(
                            "the stream is answered {}, where a request within every bound is 200",
                            stream.status
                        ),
                    );
                }
            }
            Expect::Answered => {
                let passing = self.passing();
                let Some(answer) =
                    self.ask(&place, &case.method, &case.target, &passing, &case.body)
                else {
                    return;
                };
                if !(200..300).contains(&answer.status) {
                    self.fail(
                        &place,
                        format!(
                            "the answer is {} {}, where a request within every bound is answered by its route",
                            answer.status,
                            String::from_utf8_lossy(&answer.body)
                        ),
                    );
                }
            }
            Expect::Reset => {
                self.asked.insert(ErrorCode::CursorUnknown.name());
                let Some(mut stream) = self.open(&place, &case.target, &case.more) else {
                    return;
                };
                let frames = match stream.backlog(0) {
                    Ok(frames) => frames,
                    Err(why) => {
                        self.fail(&place, why);
                        return;
                    }
                };
                let frames: Vec<Frame> = frames.into_iter().map(|(frame, _)| frame).collect();
                let want = [
                    Frame::Retry,
                    Frame::Reset(Reset {
                        reason: ResetReason::CursorUnknown,
                        cursor: cursor_of(&whole.newest),
                    }),
                    Frame::CaughtUp(CaughtUp {
                        cursor: cursor_of(&whole.newest),
                        narrowed: None,
                    }),
                ];
                if frames != want {
                    self.fail(
                        &place,
                        "the stream does not give retry, reset of cursor_unknown with the newest cursor, and caught_up: a cursor that the server did not give gets a reset on the stream, and never a silent gap",
                    );
                }
            }
        }
    }

    /// Holds an answer to a refusal: its status, its code, and the parameter that it names where
    /// one is given.
    fn refused_as(
        &mut self,
        place: &str,
        answer: &Answered,
        code: ErrorCode,
        parameter: Option<&str>,
    ) {
        let problem: Option<Problem> = serde_json::from_slice(&answer.body).ok();
        let given = problem.as_ref().map(|problem| problem.error);
        let named = problem
            .as_ref()
            .and_then(|problem| problem.parameter.clone());
        if answer.status != code.status()
            || given != Some(code)
            || (parameter.is_some() && named.as_deref() != parameter)
        {
            self.fail(
                place,
                format!(
                    "the answer is {} {}, where it is {} {code}{}: ErrorCode in error.rs says when each code is given, and the reader of the route's query in routes.rs decides a query",
                    answer.status,
                    String::from_utf8_lossy(&answer.body),
                    code.status(),
                    parameter
                        .map(|name| format!(" naming the parameter {name}"))
                        .unwrap_or_default()
                ),
            );
        }
    }

    /// The codes of a command, asked on the commands of the inbox, on the first item of the seed
    /// log that waits and on the first that is closed: an answer that saw an answer that is not in
    /// force, `409 command_conflict`; the id of that command again with another body that the
    /// mock would take under a new id, `409` as well; a command without the header
    /// `Hive-Command`, `400 bad_parameter`; an answer that says nothing, an answer that chooses an
    /// option that the item does not offer, an answer to a closed item, and a putting aside until a
    /// time that has passed, each `422 command_refused`; and a confirmation of standing rules that no
    /// file declares, `409`. A refused command runs nothing, so the
    /// items stand after them as before.
    pub(super) fn inbox_commands(&mut self, whole: &Whole) {
        let place = "the commands of the inbox";
        let items = super::seed_items(&whole.seed);
        let waiting = items
            .iter()
            .find(|item| super::super::serve::inbox::waits(item));
        let closed = items
            .iter()
            .find(|item| !super::super::serve::inbox::waits(item));
        let (Some(item), Some(closed)) = (waiting, closed) else {
            self.fail(
                place,
                "the seed log holds no needs-you item that waits and none that is closed, on which the check asks the codes of a command",
            );
            return;
        };
        let offered = item.options.len();
        let cases = [
            (
                "an answer that saw an answer that is not in force",
                "inbox.answer",
                item,
                Some("019af463-8f9b-7c02-8abc-0123456789ab"),
                serde_json::json!({ "choice": 0, "seen": UNKNOWN_ID }),
                ErrorCode::CommandConflict,
            ),
            (
                "the id of that command again, with another body that a new id would make an answer",
                "inbox.answer",
                item,
                Some("019af463-8f9b-7c02-8abc-0123456789ab"),
                serde_json::json!({ "choice": 0 }),
                ErrorCode::CommandConflict,
            ),
            (
                "an answer without the header Hive-Command",
                "inbox.answer",
                item,
                None,
                serde_json::json!({ "choice": 0 }),
                ErrorCode::BadParameter,
            ),
            (
                "an answer that chooses no option and says nothing",
                "inbox.answer",
                item,
                Some("019af463-8f9b-7c05-8abc-0123456789ab"),
                serde_json::json!({}),
                ErrorCode::CommandRefused,
            ),
            (
                "an answer that chooses an option that the item does not offer",
                "inbox.answer",
                item,
                Some("019af463-8f9b-7c03-8abc-0123456789ab"),
                serde_json::json!({ "choice": offered }),
                ErrorCode::CommandRefused,
            ),
            (
                "an answer to an item that is closed",
                "inbox.answer",
                closed,
                Some("019af463-8f9b-7c06-8abc-0123456789ab"),
                serde_json::json!({ "choice": 0 }),
                ErrorCode::CommandRefused,
            ),
            (
                "a putting aside until a time that has passed",
                "inbox.defer",
                item,
                Some("019af463-8f9b-7c04-8abc-0123456789ab"),
                serde_json::json!({ "until": "2026-12-06T09:00:00.000Z" }),
                ErrorCode::CommandRefused,
            ),
            (
                "a confirmation of standing rules that no file declares",
                "inbox.rules.confirm",
                item,
                Some("019af463-8f9b-7c07-8abc-0123456789ab"),
                serde_json::from_str(OTHER_RULES).unwrap_or_default(),
                ErrorCode::CommandConflict,
            ),
        ];
        for (name, id, on, command, body, code) in cases {
            let Some(route) = ROUTES.iter().find(|route| route.id == id) else {
                self.fail(place, format!("the table of routes has no route {id}"));
                continue;
            };
            let target = route.path.replace("{item}", &on.item.to_string());
            let mut case = Refusal::on(
                Class::Command,
                route,
                format!("{name}, on {id}"),
                target,
                Expect::refused(code),
            )
            .with_body(body.to_string().into_bytes());
            if let Some(command) = command {
                case.more.push((COMMAND, command.to_owned()));
            }
            self.refuse(&case, whole);
        }
    }

    /// What a command that sets a budget is refused with, on a server that takes one: a body that
    /// leaves the cap out, one with a unit that no revision has, one without the unit and the list of
    /// the values of one that reads, each `400 bad_body`, and one for a place of each kind whose id
    /// names nothing, `404 not_found`. None of them writes, so the log stands after them as before.
    pub(super) fn budget_commands(&mut self, whole: &Whole) {
        let route = "budgets.set";
        let Some(route) = ROUTES.iter().find(|known| known.id == route) else {
            self.fail(route, format!("the table of routes has no route {route}"));
            return;
        };
        let place = |kind: &str| {
            let mut place = serde_json::json!({ "kind": kind });
            place[kind] = UNKNOWN_ID.into();
            place
        };
        let run = place("run");
        let mut cases = vec![
            (
                "a budget as the list of its values".to_owned(),
                serde_json::json!([run, null, "money"]),
                ErrorCode::BadBody,
            ),
            (
                "a budget that does not say its cap".to_owned(),
                serde_json::json!({ "place": run, "unit": "money" }),
                ErrorCode::BadBody,
            ),
            (
                "a budget that counts what no budget does".to_owned(),
                serde_json::json!({ "place": run, "cap": null, "unit": "nothing" }),
                ErrorCode::BadBody,
            ),
            (
                "a budget that does not say what it counts".to_owned(),
                serde_json::json!({ "place": run, "cap": null }),
                ErrorCode::BadBody,
            ),
        ];
        cases.extend(["run", "project", "account"].map(|kind| {
            (
                format!("a budget of a place that names nothing, {kind}"),
                serde_json::json!({ "place": place(kind), "cap": null, "unit": "money" }),
                ErrorCode::NotFound,
            )
        }));
        for (name, body, code) in cases {
            let mut case = Refusal::on(
                Class::Command,
                route,
                format!("{name}, on {}", route.id),
                route.path.to_owned(),
                Expect::refused(code),
            )
            .with_body(body.to_string().into_bytes());
            case.more.push((COMMAND, REFUSED_COMMAND.to_owned()));
            self.refuse(&case, whole);
        }
    }

    /// What the commands on the order of the accounts are refused with, on a server that takes them. The
    /// order that was seen is judged first, so a new order over one that is not that of the list is
    /// `409 command_conflict` whatever it holds. What an order of the list itself is refused with hangs on
    /// the accounts file of the server, so the tests of each server hold that. None of them writes, so the
    /// log stands after them as before.
    pub(super) fn order_commands(&mut self, whole: &Whole) {
        let listed = whole.seed.views.checkpoints.last().map(|last| {
            super::super::serve::account_order::listed(&last.views)
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        });
        let now = listed.unwrap_or_default();
        let [first, .., _] = &now[..] else {
            self.fail(
                "account-order.set",
                "the seed log lists no two accounts, whose order the check asks to change",
            );
            return;
        };
        let turned: Vec<_> = now.iter().rev().cloned().collect();
        let gone: Vec<_> = now.iter().cloned().chain([UNKNOWN_ID.to_owned()]).collect();
        let (set, skip) = ("account-order.set", "account-order.skip");
        let cases = [
            (
                set,
                "a new order that does not say what was seen",
                serde_json::json!({ "order": turned }),
                ErrorCode::BadBody,
            ),
            (
                set,
                "a new order over one that does not stand",
                serde_json::json!({ "order": now, "seen": turned }),
                ErrorCode::CommandConflict,
            ),
            (
                set,
                "the order that was seen, where another one stands",
                serde_json::json!({ "order": turned, "seen": turned }),
                ErrorCode::CommandConflict,
            ),
            (
                set,
                "a new order of a list with an account that is gone",
                serde_json::json!({ "order": turned, "seen": gone }),
                ErrorCode::CommandConflict,
            ),
            (
                set,
                "a new order of a list that an account joined",
                serde_json::json!({ "order": turned, "seen": [first] }),
                ErrorCode::CommandConflict,
            ),
            (
                skip,
                "a skip that does not say its end",
                serde_json::json!({ "account": first, "skipped": true }),
                ErrorCode::BadBody,
            ),
            (
                skip,
                "a skip of an account that is not listed",
                serde_json::json!({ "account": UNKNOWN_ID, "skipped": true, "until": null }),
                ErrorCode::NotFound,
            ),
            (
                skip,
                "a skip that has ended",
                serde_json::json!({ "account": first, "skipped": true, "until": "2020-01-01T00:00:00.000Z" }),
                ErrorCode::CommandRefused,
            ),
            (
                skip,
                "a skip that is taken back and has an end",
                serde_json::json!({ "account": first, "skipped": false, "until": "2100-01-01T00:00:00.000Z" }),
                ErrorCode::CommandRefused,
            ),
        ];
        for (at, (id, name, body, code)) in cases.into_iter().enumerate() {
            let Some(route) = ROUTES.iter().find(|known| known.id == id) else {
                self.fail(id, format!("the table of routes has no route {id}"));
                return;
            };
            let mut case = Refusal::on(
                Class::Command,
                route,
                format!("{name}, on {id}"),
                route.path.to_owned(),
                Expect::refused(code),
            )
            .with_body(body.to_string().into_bytes());
            // An id of its own for each, since the same id with another body is a conflict by itself.
            let command = format!("019af463-8f9b-7c1{at:x}-8abc-0123456789ab");
            case.more.push((COMMAND, command));
            self.refuse(&case, whole);
        }
    }

    /// A code used twice on a route that takes a code: the second use is refused.
    fn code_twice(&mut self, route: &Route) {
        let path = route.example_path();
        let place = format!("a code used twice, {} {path}", route.method.name());
        self.asked.insert(ErrorCode::CodeRefused.name());
        let code = match self.draw_code() {
            Ok(code) => code,
            Err(why) => {
                self.fail(&place, why);
                return;
            }
        };
        let host = [("Host", self.address.clone())];
        let body = serde_json::json!({ "code": code }).to_string();
        let mut statuses = Vec::new();
        for _ in 0..2 {
            let Some(answer) = self.ask(&place, route.method.name(), &path, &host, body.as_bytes())
            else {
                return;
            };
            let problem: Option<Problem> = serde_json::from_slice(&answer.body).ok();
            statuses.push((answer.status, problem.map(|problem| problem.error)));
        }
        if statuses.get(1) != Some(&(401, Some(ErrorCode::CodeRefused))) {
            self.fail(
                &place,
                format!(
                    "the two uses of one code are answered {statuses:?}, where the second is 401 code_refused: a code is used once"
                ),
            );
        }
    }

    /// The most streams at once, and one more, which is `503 busy`. The streams are opened one by
    /// one, each held, until one is refused. A server may still count a stream that the check
    /// reset a moment before, so `open` asks again for a stream refused while the check holds
    /// fewer than the most (the module doc of `check.rs`, "The place of an ended stream"), and the
    /// refusal comes at the most.
    pub(super) fn streams_most(&mut self) {
        let place = format!("{STREAMS_MOST} streams and one more, GET /v1/events/live");
        self.asked.insert(ErrorCode::Busy.name());
        let mut open = Vec::new();
        for _ in 0..=STREAMS_MOST {
            let Some(mut stream) = self.open(&place, "/v1/events/live", &[]) else {
                return;
            };
            if stream.status == 200 {
                match stream.backlog(0) {
                    Ok(_) => {
                        open.push(stream);
                        continue;
                    }
                    Err(why) => {
                        self.fail(&place, why);
                        return;
                    }
                }
            }
            let mut body = Vec::new();
            let _ = std::io::Read::read_to_end(&mut stream.reader, &mut body);
            let problem: Option<Problem> = serde_json::from_slice(&body).ok();
            if stream.status != 503 || problem.map(|problem| problem.error) != Some(ErrorCode::Busy)
            {
                self.fail(
                    &place,
                    format!(
                        "the stream after {} open ones is answered {} {}, where it is 200 within the most and 503 busy past it",
                        open.len(),
                        stream.status,
                        String::from_utf8_lossy(&body)
                    ),
                );
            }
            return;
        }
        self.fail(
            &place,
            format!(
                "the server serves {} streams at once, where it serves at most STREAMS_MOST and answers one more 503 busy",
                open.len()
            ),
        );
    }
}

/// A cursor of the store of `newest` at a position past it, which no server has given.
fn ahead_of(newest: &str) -> Option<String> {
    let cursor = Cursor::try_from(newest.to_owned()).ok()?;
    let (store, text) = cursor.parts()?;
    let ahead = match text.parse::<u64>() {
        Ok(position) => (position + 1).to_string(),
        Err(_) => format!("{text}0"),
    };
    Cursor::of(store, &ahead)
        .ok()
        .map(|cursor| cursor.as_str().to_owned())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use hive_api::contract::command::command_id;
    use hive_api::contract::routes::route;

    use super::*;

    /// A cursor ahead of the log, of the form of a cursor of the mock.
    const AHEAD: &str = "m1-0123456789abcdef.99";

    /// How many cases of each class a route is asked, by its id.
    fn classes(cases: &[Refusal], id: &str) -> BTreeMap<Class, usize> {
        let mut classes = BTreeMap::new();
        for case in cases.iter().filter(|case| case.on == id) {
            *classes.entry(case.class).or_insert(0) += 1;
        }
        classes
    }

    #[test]
    fn a_route_added_to_the_table_is_asked_every_case_of_its_classes() {
        let table = cases(ROUTES, Some(AHEAD));
        for (like, id, path) in [
            ("runs.list", "scratch.list", "/v1/scratch"),
            ("runs.get", "scratch.get", "/v1/scratch/{run}"),
            ("events.live", "scratch.live", "/v1/scratch/live"),
            ("open.redeem", "scratch.open", "/v1/scratch/open"),
            ("codes.make", "scratch.codes", "/v1/scratch/codes"),
        ] {
            let like = route(like).expect("a route of the table");
            let mut scratch: Vec<Route> = ROUTES.to_vec();
            scratch.push(Route { id, path, ..*like });
            let added = cases(&scratch, Some(AHEAD));
            // A method in another case is asked on the first route that takes it, so a route
            // added after it does not get those cases.
            let mut want = classes(&table, like.id);
            want.remove(&Class::MethodCase);
            assert!(
                !want.is_empty() && classes(&added, id) == want,
                "the route {id}, added to a scratch copy of ROUTES as {} is, is asked {:?}, where {} is asked {want:?}: cases() in check/refusals.rs builds every case from the table and the descriptors of the queries",
                like.id,
                classes(&added, id),
                like.id
            );
        }
    }

    #[test]
    fn an_id_that_names_nothing_is_a_handle_on_a_route_of_secrets() {
        let table = cases(ROUTES, None);
        let with_id: Vec<(&str, &str)> = table
            .iter()
            .filter(|case| case.class == Class::WithId && case.on.starts_with("secrets."))
            .map(|case| (case.on, case.target.as_str()))
            .collect();
        assert_eq!(
            with_id,
            [
                ("secrets.get", "/v1/secrets/vault%3Aclient%2Fnothing"),
                (
                    "secrets.rotated",
                    "/v1/secrets/vault%3Aclient%2Fnothing/rotated"
                ),
                (
                    "secrets.scope",
                    "/v1/secrets/vault%3Aclient%2Fnothing/scope"
                ),
                (
                    "secrets.remove",
                    "/v1/secrets/vault%3Aclient%2Fnothing/remove"
                ),
                ("secrets.use", "/v1/secrets/vault%3Aclient%2Fnothing/use"),
            ],
            "a route of secrets is asked a handle that names nothing, which reads as a handle: UNKNOWN_HANDLE in check/refusals.rs"
        );
        assert!(
            table
                .iter()
                .filter(|case| case.class == Class::WithId && !case.on.starts_with("secrets."))
                .all(|case| case.target.contains(UNKNOWN_ID)),
            "every other route with an id is asked an id that names nothing"
        );
    }

    /// A server may keep the 404 of a command under its id, and the id with another path is then a conflict.
    #[test]
    fn each_command_with_an_id_that_names_nothing_has_an_id_of_its_own() {
        let table = cases(ROUTES, None);
        let of_a_command = |case: &&Refusal| {
            case.class == Class::WithId
                && ROUTES
                    .iter()
                    .any(|route| route.id == case.on && route.answer.is_command())
        };
        let ids: Vec<&str> = (table.iter().filter(of_a_command))
            .map(|case| {
                let named = case.more.iter().find(|(name, _)| *name == COMMAND);
                named.map_or("", |(_, id)| id.as_str())
            })
            .collect();
        assert!(!ids.is_empty(), "a command takes an id in its path");
        assert!(ids.iter().all(|id| command_id(id).is_some()), "{ids:?}");
        let each: BTreeSet<&str> = ids.iter().copied().chain([REFUSED_COMMAND]).collect();
        assert_eq!(each.len(), ids.len() + 1, "{ids:?}");
    }

    #[test]
    fn a_route_of_a_resource_not_served_is_asked_as_it_is_and_with_a_query_that_does_not_read() {
        let named: BTreeSet<&'static str> = ["router.sessions"].into();
        let cases = unserved(ROUTES, &named);
        let targets: Vec<&str> = cases.iter().map(|case| case.target.as_str()).collect();
        assert_eq!(
            targets,
            ["/v1/router/sessions", "/v1/router/sessions?nothing=1"],
            "unserved() in check/refusals.rs asks each route that the server does not serve twice"
        );
        assert!(
            cases.iter().all(|case| {
                case.class == Class::Unserved
                    && case.on == "router.sessions"
                    && case.method == "GET"
                    && case.expect == Expect::refused(ErrorCode::NotBuilt)
            }),
            "each case of a route that the server does not serve expects 501 not_built: {cases:?}"
        );
        assert!(
            unserved(ROUTES, &BTreeSet::new()).is_empty(),
            "a server that serves every resource is asked no such case"
        );
    }

    #[test]
    fn a_command_of_a_session_is_asked_as_it_is_and_with_a_query_that_does_not_read_while_steer_is_off()
     {
        let cases = off(ROUTES);
        let asked: Vec<(&str, &str, &str)> = cases
            .iter()
            .map(|case| (case.on, case.method.as_str(), case.target.as_str()))
            .collect();
        let session = "019af463-8f9b-7004-8203-040506070809";
        let agent = "019af463-8f9b-7003-8203-040506070809";
        let mut want = Vec::new();
        for (id, path) in [
            ("agents.rotate", format!("/v1/agents/{agent}/rotate")),
            ("sessions.launch", "/v1/sessions".to_owned()),
            ("sessions.prompt", format!("/v1/sessions/{session}/prompt")),
            (
                "sessions.interrupt",
                format!("/v1/sessions/{session}/interrupt"),
            ),
            ("sessions.stop", format!("/v1/sessions/{session}/stop")),
            (
                "sessions.continue",
                format!("/v1/sessions/{session}/continue"),
            ),
            ("messages.send", "/v1/messages".to_owned()),
        ] {
            want.push((id, "POST", path.clone()));
            want.push((id, "POST", format!("{path}?nothing=1")));
        }
        let want: Vec<(&str, &str, &str)> = want
            .iter()
            .map(|(id, method, path)| (*id, *method, path.as_str()))
            .collect();
        assert_eq!(
            asked, want,
            "off() in check/refusals.rs asks each command of a session twice"
        );
        assert!(
            cases.iter().all(|case| case.class == Class::Off
                && case.expect == Expect::refused(ErrorCode::CommandRefused)),
            "each case of a command of a session expects 422 command_refused: {cases:?}"
        );
    }

    #[test]
    fn every_class_of_a_route_is_asked_on_it_and_a_value_that_does_not_read_on_every_parameter() {
        let table = cases(ROUTES, Some(AHEAD));
        let of = |id: &str| classes(&table, id);
        for route in ROUTES {
            let classes = of(route.id);
            let mut want = vec![Class::UnknownName, Class::BodyTooLarge];
            want.push(if route.request.is_none() {
                Class::BodyOnNone
            } else {
                Class::BodyNoObject
            });
            if !route.query.params.is_empty() {
                want.push(Class::NameTwice);
            }
            assert!(
                want.iter().all(|class| classes.contains_key(class))
                    && classes.get(&Class::Unreadable).copied().unwrap_or(0)
                        == route.query.params.len(),
                "{} is asked {classes:?}, where it is asked every case of {want:?} and a value that does not read for each of its {} parameters: cases() in check/refusals.rs",
                route.id,
                route.query.params.len()
            );
        }
        for (id, class, count) in [
            ("runs.list", Class::Bound, 4),
            ("events.list", Class::Bound, 4),
            ("events.list", Class::CursorAhead, 1),
            ("events.live", Class::CursorAhead, 2),
            ("runs.list", Class::PageToken, 1),
            ("runs.list", Class::Apart, 2),
            ("cost.get", Class::UnknownProject, 1),
            ("runs.get", Class::WithId, 1),
            ("open.redeem", Class::Code, 5),
        ] {
            assert_eq!(
                of(id).get(&class).copied(),
                Some(count),
                "{id} is not asked {count} cases of {class:?}: cases() in check/refusals.rs"
            );
        }
        let apart: Vec<&Expect> = table
            .iter()
            .filter(|case| case.class == Class::Apart)
            .map(|case| &case.expect)
            .collect();
        assert_eq!(
            apart,
            [
                &Expect::naming(ErrorCode::BadParameter, "ended_since"),
                &Expect::Answered
            ],
            "runs.list is asked ended_since beside ended=false, which its reader refuses naming ended_since, and beside ended=true, which it answers: APART and cases() in check/refusals.rs"
        );
        let lower: Vec<&Refusal> = table
            .iter()
            .filter(|case| case.class == Class::MethodCase)
            .collect();
        assert!(
            Method::ALL.iter().all(|method| {
                let capital = method.name();
                [capital.to_ascii_lowercase(), mixed(capital)]
                    .iter()
                    .all(|form| lower.iter().any(|case| case.method == *form))
            }),
            "the methods of the contract are not each asked in lower case and in mixed case: {lower:?}"
        );
    }
}
