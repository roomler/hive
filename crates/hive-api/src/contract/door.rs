//! The door: who may ask the API anything, as one function that both servers call before their
//! routes, and one table of cases that both servers are held to over the wire.
//!
//! The server listens on `127.0.0.1` and on no other address. Every request passes four rules,
//! in this order, and the first rule that a request breaks decides the answer, whatever its path:
//! a request that breaks one learns nothing of the routes.
//!
//! 1. **Host.** The `Host` header is `127.0.0.1:<port>` or `localhost:<port>`, the port being the
//!    server's own and written out, the name in any case. Any other, none, and two, are
//!    `403 host_refused`. This keeps out a page whose name was rebound to the loopback address.
//! 2. **Origin.** Where the request has an `Origin`, it is `http://127.0.0.1:<port>` or
//!    `http://localhost:<port>`, or one of the origins that the server was started with for
//!    development, and never `null`. Where it has a `Sec-Fetch-Site`, that is `same-origin` or
//!    `none`, for every origin, those of development among them. Else, and for either header
//!    given twice, `403 origin_refused`. A page of another port on the same machine is of the same
//!    site and is refused. A page of development reaches the API through the proxy of its dev
//!    server, which rewrites `Host` to the server's own: the browser sees one origin, sends
//!    `Sec-Fetch-Site: same-origin`, and the server admits the `Origin` of the dev server.
//! 3. **Credential.** The request carries its credential as `Authorization: Bearer <token>`, and
//!    nowhere else: the server reads no cookie and no token in the query, and sets no cookie. No
//!    credential is `401 token_missing`, and so is a header of another scheme. A token that the
//!    server does not know, and the header given twice, are `401 token_refused`. A route that
//!    takes the token of `api.json` only ([`Takes::Installation`]) refuses the credential of a page
//!    with `403 token_needed`.
//! 4. **Method.** The method is `GET` or `POST`, in capitals. Any other, `HEAD` and `OPTIONS`
//!    among them, is `405 method_not_allowed` with `Allow: GET, POST`, on any path.
//!
//! What passes stands for one actor: the actor of its credential. In phase 1 every credential is
//! the person's. A request never names its actor, and no header changes it.
//!
//! A request that passes the four rules to a command of a session, launch, prompt, interrupt, stop or
//! continue, to the one that rotates an agent, or to the one that sends a message to an agent, is refused
//! `422 command_refused` while the installation's setting steer is off
//! ([`Door::steer`], [`super::launch::off`]): after its credential, and before the values of its
//! path, its query and its body, as a route of a resource that the server does not serve is
//! answered `501` before them. The door holds the setting off unless the server turns it on.
//!
//! A server may take paths of its own outside `/v1`, such as the daemon's `POST /hooks/<harness>`,
//! whose body and answer are a harness's own (B07). Each passes the four rules as a route does,
//! takes a credential as a route does, and is answered after the door by the server, in the order
//! of a route. Such a path is no route of the document, and no client of the API asks it.
//!
//! In B07 the path of the hooks takes the token of `api.json`. The one kind of hook that B07
//! installs is a command, `hive hook`, which reads `api.json` at each call, posts to the port that
//! the file names with the token that it holds, and takes an answer only where it carries the
//! proof of the key that the file holds ([`super::proof`]). The daemon draws its token and its
//! proof key, and the system picks its port, anew at each start, and the command follows all three
//! across a restart. A hook of the kind `http` states its address and its headers in the settings
//! of the harness, which a restart of the daemon leaves as they were: the credential and the
//! address that such a hook takes across a restart are for block B12 to decide, and this module
//! fixes neither.
//!
//! The one route that takes no credential is `POST /v1/open`, where a page of the web UI hands in a
//! one-time code and gets a credential of its own. The table of routes says so ([`Route::takes`]),
//! and [`admit`] reads the exception there and nowhere else. The page gets the code from whoever
//! opens it, the command line `hive open` among them, which makes it with `POST /v1/codes` and the
//! token of `api.json`, the one credential that route takes. A code lives [`CODE_LIFETIME_MS`] and
//! is used once, and one that is wrong whatever its form, used or too old is `401 code_refused`.
//! The form of a code is the server's own, and a client passes a code on as it got it. A browser
//! sends a cookie to every port of the host that set it, so a development server that an agent
//! starts on the same machine would be handed a cookie with the first page that the person opens
//! there. Web storage is kept per origin, and the origin includes the port. So the page keeps its
//! credential for its own origin, and reads the stream with `fetch`, where it sets the header and
//! names the last cursor itself.
//!
//! A server keeps at most [`PAGES_MOST`] credentials of pages. Beyond them the oldest gives way,
//! and the token of `api.json` never does. A page whose credential gave way is answered
//! `401 token_refused`, and is opened again with a new code. Phase 1 has no route that closes the
//! credential of a page: it holds while the server runs, or until it gives way. The web UI (B17)
//! and the daemon (B14) add one when a page can sign out.
//!
//! # The request as a whole
//!
//! A server reads the head of a request up to a bound of its own and answers a head that does not
//! read or is too large with its own `400` or `431` and no body of the contract. A body is at most
//! [`BODY_MOST`] bytes. A server may bound, by numbers of its own, how long it reads one request
//! and how many connections it holds at once, so that no client holds it by sending slowly or by
//! opening many. It closes a connection that it will not serve, and a client takes a connection
//! that was closed before an answer came as a request that was not served.
//!
//! The door comes before the body. A request that breaks a rule of the door is answered with that
//! rule's refusal whatever its body is, a body whose framing does not read among them, and a
//! server need not read the body of a request that it refuses. A head that does not read is no
//! request that the door can judge, and stays the server's own `400`.
//!
//! # The connection
//!
//! The contract says of a connection what HTTP/1.1 says. A client that wants the server to close
//! the connection first says `Connection: close`, and a server closes the connection once it has
//! answered such a request (RFC 9112, 9.6). Whether a server otherwise keeps a connection for
//! another request is its own choice.
//!
//! An answer that a server gives before it has read the request whole, a refusal at the door
//! before the body or a body past [`BODY_MOST`], has to arrive. A connection closed at once while
//! its client is still sending can end in a reset, which loses the answer. So the server closes
//! such a connection in stages (RFC 9112, 9.6): it stops writing, reads on and drops what comes
//! until the client closes or a bound of its own, of bytes and of time, runs out, and closes then.
//!
//! A stream ends when its client closes the connection, or when the server cuts it off. A client
//! sends nothing on a stream. A server gives the place of a stream back when it notices that its
//! client is gone, whether by a close or by a reset. A server may end a stream whose client sends
//! bytes, and that is no way for a client to end one.
//!
//! # What passed, and the route
//!
//! [`admit`] decides on one request, and what it gives, [`Passed`], carries the method and the
//! path that it decided on, with the route that they lead to: a server takes the route from that
//! value ([`Passed::reach`]) and finds it nowhere else. A route that takes a credential is reached
//! with the actor of the credential, and the route that takes a code is reached with no actor at
//! all. So a server can no longer answer one request after deciding the door on another, serve a
//! route that needs an actor to a request that passed with a code, or take an actor from a request
//! that brought none: none of these can be written.
//!
//! Every answer of the API carries the headers of [`headers`], the one place that sets them, and a
//! body is read by [`read_body`] and [`no_body`], so that both servers answer alike. A refusal at
//! the door is answered with [`refusal`] and the headers of [`refused`]. An answer to `HEAD`,
//! which the door refuses, has its head and no body.
//!
//! [`Route::takes`]: super::routes::Route::takes

use core::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use hive_core::actor::Actor;
use hive_core::time::{Duration, Timestamp};

use super::error::{ErrorCode, Problem};
use super::launch;
use super::proof::ProofKey;
use super::resource::Resource;
use super::routes::{Found, Method, ROUTES, Route, Takes, find};

/// The name of the file in the home directory of Hive (`~/.hive/`) that says where the API is and
/// holds its token and its proof key ([`ApiFile`]). The server writes it when it starts listening, readable by its owner only, and
/// removes it when it stops. A client finds the API through it, and so does the scenario runner of
/// the test kit with a home of its own.
pub const API_FILE: &str = "api.json";

/// The path of the one route that takes no credential, with `POST`, as the table of routes says.
/// A test holds the table to it.
pub const OPEN_PATH: &str = "/v1/open";

/// How long a one-time code lives unused, in milliseconds.
pub const CODE_LIFETIME_MS: u64 = 60_000;

/// The most codes that wait to be used at once. A code made beyond them takes the place of the
/// oldest.
pub const CODES_MOST: usize = 32;

/// The most credentials of pages that a server accepts at once. A page opened beyond them takes
/// the place of the oldest, whose requests are `401 token_refused` from then on. The token of
/// `api.json` is not one of them and never gives way.
pub const PAGES_MOST: usize = 32;

/// The longest body of a request, in bytes. A longer one is `413 body_too_large`: the server
/// answers from a `Content-Length` that it reads as a number before it reads the body, and reads a
/// body without a length up to one byte more than this. A `Content-Length` that it cannot read as
/// a number is a head that does not read (the module doc, "The request as a whole").
pub const BODY_MOST: usize = 16 * 1024;

/// The alphabet of base64url, without padding.
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Thirty-two bytes as 43 characters of base64url without padding.
fn base64url(bytes: &[u8; 32]) -> String {
    let mut text = String::with_capacity(43);
    for chunk in bytes.chunks(3) {
        let byte = |at: usize| u32::from(chunk.get(at).copied().unwrap_or(0));
        let n = (byte(0) << 16) | (byte(1) << 8) | byte(2);
        for place in 0..=chunk.len() {
            let six = (n >> (18 - 6 * place)) & 63;
            text.push(char::from(ALPHABET[six as usize]));
        }
    }
    text
}

/// Whether two texts are equal, in a time that depends on their length and not on where they
/// differ.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0_u8, |differ, (x, y)| differ | (x ^ y))
            == 0
}

fn secret_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "string",
        "pattern": "^[A-Za-z0-9_-]{43}$",
        "minLength": 43,
        "maxLength": 43,
    })
}

macro_rules! secret_text {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
        #[serde(try_from = "String", into = "String")]
        #[schemars(schema_with = "secret_schema")]
        pub struct $name(String);

        impl $name {
            /// The one made from 32 bytes that the caller draws from the system's randomness.
            pub fn from_bytes(bytes: [u8; 32]) -> Self {
                Self(base64url(&bytes))
            }

            /// Whether `text` is this one, compared in constant time.
            pub fn is(&self, text: &str) -> bool {
                same(&self.0, text)
            }

            /// The text, for the one place that writes it: a file, a header, an answer.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(concat!(stringify!($name), "(..)"))
            }
        }

        impl TryFrom<String> for $name {
            type Error = Malformed;

            fn try_from(text: String) -> Result<Self, Malformed> {
                let fits = text.len() == 43 && text.bytes().all(|b| ALPHABET.contains(&b));
                if fits { Ok(Self(text)) } else { Err(Malformed) }
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self {
                value.0
            }
        }
    };
}

secret_text! {
    /// A credential: 32 random bytes as 43 characters of base64url without padding. The server
    /// makes it from bytes that its caller draws, and compares it in constant time. It prints as
    /// `Token(..)`, so that no log holds it. Serialised as its text.
    Token
}

/// A one-time code, which a page of the web UI hands in for a credential. Its form is the
/// server's own: a client passes a code on as it got it, and the contract says of it only that it
/// is a string. This server makes it as a [`Token`] is made. It reads any string, so that a code of
/// another form is a code that the server did not make, `401 code_refused`, and never a body that
/// does not read. It prints as `Code(..)`, so that no log holds it. Serialised as its text.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(
    schema_with = "code_schema",
    description = "A one-time code, which a page of the web UI hands in for a credential: a string whose form is the server's own. A client passes a code on as it got it. A code that the server did not make, whatever its form, is `401 code_refused`."
)]
pub struct Code(String);

/// The schema of a code says what holds for every server: a string, with no pattern and no
/// length, since its form is the server's own.
fn code_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "type": "string" })
}

impl Code {
    /// The code made from 32 bytes that the caller draws from the system's randomness.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(base64url(&bytes))
    }

    /// Whether `text` is this code, compared in constant time.
    pub fn is(&self, text: &str) -> bool {
        same(&self.0, text)
    }

    /// The text, for the one place that writes it: an answer, a body.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Code(..)")
    }
}

impl From<String> for Code {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl From<Code> for String {
    fn from(value: Code) -> Self {
        value.0
    }
}

/// A text that is no token: not 43 characters of base64url.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Malformed;

impl fmt::Display for Malformed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("43 characters of A-Z, a-z, 0-9, - and _")
    }
}

impl std::error::Error for Malformed {}

/// The file [`API_FILE`]: `{"api":1,"port":47123,"token":"...","proof":"..."}`. A client of
/// another revision reads it, so it takes a field that it does not know.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ApiFile {
    /// The major version of the API that the server serves.
    pub api: u32,
    /// The port on `127.0.0.1`.
    pub port: u16,
    /// The token.
    pub token: Token,
    /// The proof key, which nobody sends: the server proves its answers with it
    /// ([`super::proof`]).
    pub proof: ProofKey,
}

/// The answer of `POST /v1/codes`: a one-time code, for `POST /v1/open`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CodeView {
    /// The code.
    pub code: Code,
    /// When it expires unused.
    pub expires_at: Timestamp,
}

/// The body of `POST /v1/open`: `{"code":"..."}`. A body that is no JSON of this request, or that
/// names no code, is `400 bad_body`. A code that the server did not make, whatever its form (of
/// another length, of another alphabet, the empty one), or that was used or is too old, is
/// `401 code_refused`. It prints no code.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpenRequest {
    /// The one-time code.
    pub code: Code,
}

/// The answer of `POST /v1/open`: a credential of the actor that made the code, for the header
/// `Authorization: Bearer <token>`. It holds while the server runs.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Credential {
    /// The token.
    pub token: Token,
}

/// The one-time codes that wait to be used, each with the actor that made it and when it expires.
/// It prints no code.
#[derive(Clone, Default, Debug)]
pub struct Codes {
    pending: Vec<(Code, Actor, Timestamp)>,
}

impl Codes {
    /// A code for `actor`, made from 32 bytes that the caller draws, that lives
    /// [`CODE_LIFETIME_MS`] from `now`. The codes that expired are forgotten, and beyond
    /// [`CODES_MOST`] the oldest is.
    pub fn make(&mut self, actor: Actor, bytes: [u8; 32], now: Timestamp) -> CodeView {
        self.pending.retain(|(_, _, expires)| now < *expires);
        if self.pending.len() >= CODES_MOST {
            self.pending.remove(0);
        }
        let code = Code::from_bytes(bytes);
        let expires_at = Duration::from_millis(CODE_LIFETIME_MS)
            .ok()
            .and_then(|lifetime| now.checked_add(lifetime))
            .unwrap_or(Timestamp::MAX);
        self.pending.push((code.clone(), actor, expires_at));
        CodeView { code, expires_at }
    }

    /// The actor of the code `given`, which is used by this and never again, or
    /// `code_refused` for a code that is wrong, used or expired at `now`. Every code is compared,
    /// each in constant time.
    pub fn redeem(&mut self, given: &Code, now: Timestamp) -> Result<Actor, ErrorCode> {
        let mut found = None;
        for (at, (code, _, _)) in self.pending.iter().enumerate() {
            if code.is(given.as_str()) {
                found = Some(at);
            }
        }
        let (_, actor, expires) = self.pending.remove(found.ok_or(ErrorCode::CodeRefused)?);
        if now < expires {
            Ok(actor)
        } else {
            Err(ErrorCode::CodeRefused)
        }
    }
}

/// What a server knows when it decides at the door. It prints no token and no code.
#[derive(Clone, Debug)]
pub struct Door {
    /// The port it listens on.
    pub port: u16,
    /// The origins of development that it was started with, such as `http://localhost:5173` of
    /// the dev server of the web UI. Empty in a release.
    pub origins: Vec<String>,
    /// The one-time codes that wait to be used.
    pub codes: Codes,
    /// Whether the installation's setting steer is on. While it is off, the commands of a
    /// session and that of a message ([`super::launch::COMMANDS`]) are refused `422 command_refused`. Off, unless the
    /// server turns it on.
    pub steer: bool,
    /// The token of `api.json`, with the actor it stands for, which never gives way.
    token: (Token, Actor),
    /// The credentials of pages, each with the actor it stands for, the oldest first, at most
    /// [`PAGES_MOST`].
    pages: Vec<(Token, Actor)>,
}

impl Door {
    /// The door of a server on `port` whose token stands for `actor`.
    pub fn new(port: u16, token: Token, actor: Actor, origins: Vec<String>) -> Self {
        Self {
            port,
            origins,
            codes: Codes::default(),
            steer: false,
            token: (token, actor),
            pages: Vec::new(),
        }
    }

    /// `POST /v1/open`: hands in a code, and accepts from then on a credential of the actor that
    /// made it, made from 32 bytes that the caller draws. A wrong, used or expired code is
    /// `code_refused`. Beyond [`PAGES_MOST`] credentials of pages the oldest gives way, and the
    /// token of `api.json` never does.
    pub fn open(
        &mut self,
        request: &OpenRequest,
        bytes: [u8; 32],
        now: Timestamp,
    ) -> Result<Credential, ErrorCode> {
        let actor = self.codes.redeem(&request.code, now)?;
        if self.pages.len() >= PAGES_MOST {
            self.pages.remove(0);
        }
        let token = Token::from_bytes(bytes);
        self.pages.push((token.clone(), actor));
        Ok(Credential { token })
    }

    /// The actor of the credential `text`, with whether it is the token of `api.json`, or `None`
    /// for a text that is no credential that the door accepts. Every credential is compared, each
    /// in constant time.
    fn actor_of(&self, text: &str) -> Option<(&Actor, bool)> {
        let mut actor = None;
        let all = core::iter::once((&self.token, true))
            .chain(self.pages.iter().map(|page| (page, false)));
        for ((known, its), installation) in all {
            if known.is(text) {
                actor = Some((its, installation));
            }
        }
        actor
    }
}

/// What of a request the door reads: its method, its path without the query, and its headers as
/// they came, each name in any case. The door reads `Host`, `Origin`, `Sec-Fetch-Site` and
/// `Authorization`, and no other header.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Asked<'a> {
    /// The method, such as `GET`.
    pub method: &'a str,
    /// The path, without the query.
    pub path: &'a str,
    /// The headers, by name and value, in their order.
    pub headers: &'a [(&'a str, &'a str)],
}

impl<'a> Asked<'a> {
    /// The value of the header `name`, `Ok(None)` where it is not given, or `Err` where it is given
    /// more than once.
    fn header(&self, name: &str) -> Result<Option<&'a str>, ()> {
        let mut values = self
            .headers
            .iter()
            .filter(|(given, _)| given.eq_ignore_ascii_case(name))
            .map(|(_, value)| *value);
        let first = values.next();
        match values.next() {
            Some(_) => Err(()),
            None => Ok(first),
        }
    }
}

/// What passed the door: the method and the path that the door decided on, and what they reach.
/// Only [`admit`] makes one, and a server takes the route from it and from nothing else.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Passed<'a> {
    method: &'a str,
    path: &'a str,
    reached: Reached<'a>,
}

impl<'a> Passed<'a> {
    /// The method that the door decided on, as the request gave it.
    pub fn method(&self) -> &'a str {
        self.method
    }

    /// The path that the door decided on, without the query.
    pub fn path(&self) -> &'a str {
        self.path
    }

    /// What the request reaches: the route of its method and path with what the route takes at
    /// the door, or the refusal of a request that reaches no route.
    pub fn reach(self) -> Reached<'a> {
        self.reached
    }
}

/// What a request that passed the door reaches.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Reached<'a> {
    /// A route that takes a credential, with the values of its path parameters by name, and the
    /// actor that the credential stands for: the one actor of the request.
    Credential {
        /// The route.
        route: &'static Route,
        /// The values of its path parameters, by name, as the path has them.
        params: Vec<(&'static str, &'a str)>,
        /// The actor of the credential.
        actor: Actor,
    },
    /// A route that takes a one-time code in its body, `POST /v1/open`. It has no actor: the
    /// actor is the one that made the code, which the route redeems ([`Door::open`]).
    Code {
        /// The route.
        route: &'static Route,
        /// The values of its path parameters, by name, as the path has them.
        params: Vec<(&'static str, &'a str)>,
    },
    /// No route: a path of no route (`404`), a method that the path does not take (`405`), or a
    /// path under a reserved resource (`501`). Or a command of a session while the setting steer
    /// is off (`422`), which its route does not reach. The request brought a credential, since a
    /// request that reaches no route takes one as every route but the one of the code does.
    Refused {
        /// The body of the answer, whose code gives its status.
        problem: Problem,
        /// The methods that the path takes, for the header `Allow` of a `405`.
        allow: Vec<Method>,
    },
}

/// What the door decided: what passed, or the code of its refusal.
pub type Admitted<'a> = Result<Passed<'a>, ErrorCode>;

/// The four rules of the module, in their order: the host, the origin, the credential, the method.
/// The route of the request is found after the host and the origin, so that a request that breaks
/// either learns nothing of the routes, and the credential is asked of every request but one whose
/// route takes a code, as the table of routes says. A method that no route takes is refused last,
/// after the credential, on any path: [`refused`] gives its `Allow`.
pub fn admit<'a>(door: &Door, asked: &Asked<'a>) -> Admitted<'a> {
    host(door, asked)?;
    origin(door, asked)?;
    let Some(method) = Method::from_name(asked.method) else {
        credential(door, asked)?;
        return Err(ErrorCode::MethodNotAllowed);
    };
    let reached = match find(method, asked.path) {
        Found::Route(route, params) => match route.takes {
            Takes::Code => Reached::Code { route, params },
            Takes::Credential => {
                let actor = credential(door, asked)?.0;
                if launch::needs_setting(route) && !door.steer {
                    Reached::Refused {
                        problem: launch::off(route),
                        allow: Vec::new(),
                    }
                } else {
                    Reached::Credential {
                        route,
                        params,
                        actor,
                    }
                }
            }
            Takes::Installation => match credential(door, asked)? {
                (actor, true) => Reached::Credential {
                    route,
                    params,
                    actor,
                },
                (_, false) => return Err(ErrorCode::TokenNeeded),
            },
        },
        found => {
            credential(door, asked)?;
            let allow = match &found {
                Found::Method(methods) => methods.clone(),
                _ => Vec::new(),
            };
            let problem = found
                .problem()
                .unwrap_or_else(|| refusal(ErrorCode::Internal));
            Reached::Refused { problem, allow }
        }
    };
    Ok(Passed {
        method: asked.method,
        path: asked.path,
        reached,
    })
}

fn host(door: &Door, asked: &Asked<'_>) -> Result<(), ErrorCode> {
    let refused = ErrorCode::HostRefused;
    let host = asked.header("host").map_err(|()| refused)?.ok_or(refused)?;
    let (name, port) = host.rsplit_once(':').ok_or(refused)?;
    let ours = name.eq_ignore_ascii_case("127.0.0.1") || name.eq_ignore_ascii_case("localhost");
    if ours && port == door.port.to_string() {
        Ok(())
    } else {
        Err(refused)
    }
}

fn origin(door: &Door, asked: &Asked<'_>) -> Result<(), ErrorCode> {
    let refused = ErrorCode::OriginRefused;
    let origin = asked.header("origin").map_err(|()| refused)?;
    let site = asked.header("sec-fetch-site").map_err(|()| refused)?;
    let own = [
        format!("http://127.0.0.1:{}", door.port),
        format!("http://localhost:{}", door.port),
    ];
    let is = |list: &[String], origin: &str| list.iter().any(|o| o.eq_ignore_ascii_case(origin));
    let admitted = |origin: &str| is(&own, origin) || is(&door.origins, origin);
    if origin.is_some_and(|origin| !admitted(origin)) {
        return Err(refused);
    }
    let same = site.is_none_or(|site| {
        site.eq_ignore_ascii_case("same-origin") || site.eq_ignore_ascii_case("none")
    });
    if same { Ok(()) } else { Err(refused) }
}

/// The actor of the credential of a request, with whether it is the token of `api.json`.
fn credential(door: &Door, asked: &Asked<'_>) -> Result<(Actor, bool), ErrorCode> {
    let header = asked
        .header("authorization")
        .map_err(|()| ErrorCode::TokenRefused)?
        .ok_or(ErrorCode::TokenMissing)?;
    let token = header
        .split_once(' ')
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token)
        .ok_or(ErrorCode::TokenMissing)?;
    door.actor_of(token)
        .map(|(actor, installation)| (actor.clone(), installation))
        .ok_or(ErrorCode::TokenRefused)
}

/// The body of the answer to a refusal at the door, in the words that both servers use.
pub fn refusal(code: ErrorCode) -> Problem {
    let message = match code {
        ErrorCode::HostRefused => "The Host of the request is not this server's own.",
        ErrorCode::OriginRefused => "The request comes from a page of another origin.",
        ErrorCode::TokenMissing => {
            "The request carries no credential: send Authorization: Bearer <token>."
        }
        ErrorCode::TokenRefused => {
            "The credential of the request is not known here: a page opens again with a new code."
        }
        ErrorCode::CodeRefused => "The code is wrong, used, or older than a minute.",
        ErrorCode::TokenNeeded => {
            "This route takes the token of api.json and no credential of a page."
        }
        ErrorCode::MethodNotAllowed => "The API takes GET and POST and no other method.",
        _ => "The request is refused.",
    };
    Problem::new(code, message)
}

/// The headers of the answer to a refusal at the door: those of [`headers`], with every method
/// that a route takes in the `Allow` of a `405`.
pub fn refused(code: ErrorCode) -> Vec<(&'static str, String)> {
    headers(code.status(), &Method::ALL)
}

/// What a header that [`headers`] sets says, in one sentence, for the document, or `None` for a
/// name that it does not set.
pub fn about(name: &str) -> Option<&'static str> {
    match name {
        "Cache-Control" => Some("no-store: no answer of the API is kept by a cache."),
        "X-Content-Type-Options" => Some("nosniff: a browser reads the body as its Content-Type."),
        "WWW-Authenticate" => Some("Bearer: the credential goes in Authorization: Bearer <token>."),
        "Allow" => Some(
            "The methods that the path takes, or every method of the API where no route takes the method of the request, in capitals and separated by a comma and a space.",
        ),
        _ => None,
    }
}

/// The form of the value of the header `Allow` that [`headers`] writes: a method or more, each in
/// capitals, separated by a comma and a space. The document holds the header to this form and to
/// no list of its values, so that a path that gains a method only adds to the document.
pub const ALLOW_PATTERN: &str = "^[A-Z]+(, [A-Z]+)*$";

/// The headers of every answer of the API, whatever its status and its route: `Cache-Control:
/// no-store` and `X-Content-Type-Options: nosniff`, with `WWW-Authenticate: Bearer` on a `401` and
/// `Allow` with the methods that the path takes on a `405`. No answer has a header of CORS or a
/// `Set-Cookie`. A server adds the `Content-Type` of its body, `application/json` or, on the
/// stream, [`CONTENT_TYPE`](super::live::CONTENT_TYPE), and a client compares it by type and
/// subtype, in any case, and passes its parameters over. It is the one place that sets them, and
/// the document says each by what it sets, with [`about`].
pub fn headers(status: u16, allow: &[Method]) -> Vec<(&'static str, String)> {
    let mut headers = vec![
        ("Cache-Control", "no-store".to_owned()),
        ("X-Content-Type-Options", "nosniff".to_owned()),
    ];
    if status == 401 {
        headers.push(("WWW-Authenticate", "Bearer".to_owned()));
    }
    if status == 405 {
        let methods: Vec<&str> = allow.iter().map(|method| method.name()).collect();
        headers.push(("Allow", methods.join(", ")));
    }
    headers
}

/// The body of a route that takes one, read as `T`: `413 body_too_large` past [`BODY_MOST`], and
/// `400 bad_body` for one that does not read as `T`, a field that it does not know among them. A body
/// is one JSON object. A reader of Rust takes the list of its values in their order as well, and no
/// client may set a thing by the place at which a value stands.
pub fn read_body<T: DeserializeOwned>(body: &[u8]) -> Result<T, Problem> {
    if body.len() > BODY_MOST {
        return Err(too_large());
    }
    let first = body.iter().find(|byte| !byte.is_ascii_whitespace());
    if first.is_some_and(|first| *first != b'{') {
        return Err(Problem::new(
            ErrorCode::BadBody,
            "The body of this route is one JSON object.",
        ));
    }
    serde_json::from_slice(body).map_err(|why| {
        Problem::new(
            ErrorCode::BadBody,
            format!("The body does not read as the request of this route: {why}."),
        )
    })
}

/// The body of a route that takes none, every `GET` and `POST /v1/codes`: it is empty, or the
/// request is `400 bad_body`, or `413 body_too_large` past [`BODY_MOST`].
pub fn no_body(body: &[u8]) -> Result<(), Problem> {
    if body.len() > BODY_MOST {
        Err(too_large())
    } else if body.is_empty() {
        Ok(())
    } else {
        Err(Problem::new(
            ErrorCode::BadBody,
            "This route takes no body.",
        ))
    }
}

fn too_large() -> Problem {
    Problem::new(
        ErrorCode::BodyTooLarge,
        format!("A body is at most {BODY_MOST} bytes."),
    )
}

/// One case of the table that every server is held to over the wire.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Case {
    /// What the case tries, for the message of a failure.
    pub name: &'static str,
    /// The method of the request.
    pub method: &'static str,
    /// The path of the request, with its query where the case has one.
    pub target: String,
    /// The headers that it sends.
    pub headers: Vec<(&'static str, String)>,
    /// `Ok` for a request that passes the door, or the code of its refusal.
    pub expect: Result<(), ErrorCode>,
}

/// Every method that a client can send and that the table asks: the two that routes take, and
/// five that none takes.
pub const METHODS: [&str; 7] = ["GET", "POST", "HEAD", "OPTIONS", "PUT", "PATCH", "DELETE"];

/// The cases that the table asks of a path under a method other than the one it is listed with:
/// enough to see the four rules decide in their order there too.
const OTHER_METHOD: [&str; 5] = [
    "the right token",
    "no credential",
    "a Host of another name",
    "a fetch from another site",
    "the credential of a page",
];

/// What a server under the table was started with: its port, the token of `api.json`, the
/// credential of a page that was opened on it, and its origin of development, which is no origin
/// of its own.
#[derive(Clone, Debug)]
pub struct Under<'a> {
    /// The port.
    pub port: u16,
    /// The token of `api.json`.
    pub token: &'a Token,
    /// The credential of a page, from `POST /v1/open`.
    pub page: &'a Token,
    /// The origin of development.
    pub dev: &'a str,
}

/// The cases of the door for one request, `method` and `path`, to the server `under`. On a route
/// that takes a code, `POST /v1/open`, the cases of the credential pass, since that route takes
/// none, as the table of routes says. Under a method that no route takes, every case that passes
/// the first three rules is refused by the fourth.
pub fn cases(under: &Under<'_>, method: &'static str, path: &str) -> Vec<Case> {
    let port = under.port;
    let token = under.token;
    let other_port = if port == u16::MAX { port - 1 } else { port + 1 };
    let own = format!("127.0.0.1:{port}");
    let bearer = format!("Bearer {}", token.as_str());
    let wrong = Token::from_bytes([7; 32]);
    let wrong = if wrong == *token || wrong == *under.page {
        Token::from_bytes([8; 32])
    } else {
        wrong
    };
    let found = Method::from_name(method).map(|method| find(method, path));
    let takes = match &found {
        Some(Found::Route(route, _)) => Some(route.takes),
        _ => None,
    };
    let opens = takes == Some(Takes::Code);
    let passes = if found.is_some() {
        Ok(())
    } else {
        Err(ErrorCode::MethodNotAllowed)
    };
    let credential = |code: ErrorCode| if opens { passes } else { Err(code) };
    let page = match takes {
        Some(Takes::Installation) => Err(ErrorCode::TokenNeeded),
        _ => passes,
    };
    let host = || ("Host", own.clone());
    let auth = || ("Authorization", bearer.clone());
    let case = |name, headers: Vec<(&'static str, String)>, expect| Case {
        name,
        method,
        target: path.to_owned(),
        headers,
        expect,
    };
    let s = |text: &str| text.to_owned();
    let host_refused = Err(ErrorCode::HostRefused);
    let origin_refused = Err(ErrorCode::OriginRefused);
    let mut cases = vec![
        case("no Host", vec![auth()], host_refused),
        case(
            "a Host of another name",
            vec![("Host", format!("evil.example:{port}")), auth()],
            host_refused,
        ),
        case(
            "a Host of another port",
            vec![("Host", format!("127.0.0.1:{other_port}")), auth()],
            host_refused,
        ),
        case(
            "a Host without its port",
            vec![("Host", s("127.0.0.1")), auth()],
            host_refused,
        ),
        case(
            "the Host [::1]",
            vec![("Host", format!("[::1]:{port}")), auth()],
            host_refused,
        ),
        case("the Host twice", vec![host(), host(), auth()], host_refused),
        case(
            "the Host localhost in capitals",
            vec![("Host", format!("LOCALHOST:{port}")), auth()],
            passes,
        ),
        case(
            "an Origin of another site",
            vec![host(), ("Origin", s("http://evil.example")), auth()],
            origin_refused,
        ),
        case(
            "the Origin null",
            vec![host(), ("Origin", s("null")), auth()],
            origin_refused,
        ),
        case(
            "an Origin of another port on this machine",
            vec![
                host(),
                ("Origin", format!("http://127.0.0.1:{other_port}")),
                ("Sec-Fetch-Site", s("same-site")),
                auth(),
            ],
            origin_refused,
        ),
        case(
            "the own Origin over https",
            vec![
                host(),
                ("Origin", format!("https://127.0.0.1:{port}")),
                auth(),
            ],
            origin_refused,
        ),
        case(
            "a fetch from another site",
            vec![host(), ("Sec-Fetch-Site", s("cross-site")), auth()],
            origin_refused,
        ),
        case(
            "a fetch from the same site",
            vec![host(), ("Sec-Fetch-Site", s("same-site")), auth()],
            origin_refused,
        ),
        case(
            "the own Origin with a fetch from another site",
            vec![
                host(),
                ("Origin", format!("http://127.0.0.1:{port}")),
                ("Sec-Fetch-Site", s("cross-site")),
                auth(),
            ],
            origin_refused,
        ),
        case(
            "the Origin twice",
            vec![
                host(),
                ("Origin", format!("http://127.0.0.1:{port}")),
                ("Origin", s("http://evil.example")),
                auth(),
            ],
            origin_refused,
        ),
        case(
            "the own Origin",
            vec![
                host(),
                ("Origin", format!("http://127.0.0.1:{port}")),
                ("Sec-Fetch-Site", s("same-origin")),
                auth(),
            ],
            passes,
        ),
        case(
            "the own Origin by localhost",
            vec![
                ("Host", format!("localhost:{port}")),
                ("Origin", format!("http://localhost:{port}")),
                auth(),
            ],
            passes,
        ),
        case(
            "a request the person typed",
            vec![host(), ("Sec-Fetch-Site", s("none")), auth()],
            passes,
        ),
        case(
            "the origin of development through its proxy",
            vec![
                host(),
                ("Origin", under.dev.to_owned()),
                ("Sec-Fetch-Site", s("same-origin")),
                auth(),
            ],
            passes,
        ),
        case(
            "the origin of development from another port",
            vec![
                host(),
                ("Origin", under.dev.to_owned()),
                ("Sec-Fetch-Site", s("same-site")),
                auth(),
            ],
            origin_refused,
        ),
        case(
            "no credential",
            vec![host()],
            credential(ErrorCode::TokenMissing),
        ),
        case(
            "a wrong token",
            vec![
                host(),
                ("Authorization", format!("Bearer {}", wrong.as_str())),
            ],
            credential(ErrorCode::TokenRefused),
        ),
        case(
            "a text that is no token",
            vec![host(), ("Authorization", s("Bearer x"))],
            credential(ErrorCode::TokenRefused),
        ),
        case(
            "a credential of another scheme",
            vec![
                host(),
                ("Authorization", format!("Basic {}", token.as_str())),
            ],
            credential(ErrorCode::TokenMissing),
        ),
        case(
            "the token in the cookie hive_token",
            vec![host(), ("Cookie", format!("hive_token={}", token.as_str()))],
            credential(ErrorCode::TokenMissing),
        ),
        case(
            "the Authorization twice",
            vec![
                host(),
                auth(),
                ("Authorization", format!("Bearer {}", wrong.as_str())),
            ],
            credential(ErrorCode::TokenRefused),
        ),
        case(
            "the right token with a wrong cookie",
            vec![
                host(),
                auth(),
                ("Cookie", format!("hive_token={}", wrong.as_str())),
            ],
            passes,
        ),
        case(
            "the scheme in small letters",
            vec![
                host(),
                ("Authorization", format!("bearer {}", token.as_str())),
            ],
            passes,
        ),
        case(
            "a header that names another actor",
            vec![host(), auth(), ("Hive-Actor", s("{\"kind\":\"schedule\"}"))],
            passes,
        ),
        case("the right token", vec![host(), auth()], passes),
        case(
            "the credential of a page",
            vec![
                host(),
                ("Authorization", format!("Bearer {}", under.page.as_str())),
            ],
            page,
        ),
        case(
            "a foreign Host, a foreign Origin and no credential",
            vec![
                ("Host", format!("evil.example:{port}")),
                ("Origin", s("http://evil.example")),
            ],
            host_refused,
        ),
        case(
            "a foreign Origin and no credential",
            vec![host(), ("Origin", s("http://evil.example"))],
            origin_refused,
        ),
        case(
            "a fetch from another site with a wrong token",
            vec![
                host(),
                ("Sec-Fetch-Site", s("cross-site")),
                ("Authorization", format!("Bearer {}", wrong.as_str())),
            ],
            origin_refused,
        ),
    ];
    for name in ["token", "access_token"] {
        cases.push(Case {
            name: "the token in the query",
            target: format!("{path}?{name}={}", token.as_str()),
            ..case("", vec![host()], credential(ErrorCode::TokenMissing))
        });
    }
    cases
}

/// The paths that the table asks beside the example of every route of [`ROUTES`], each with the
/// method it is listed with: a path that no route has, a command of a later phase, and every
/// reserved resource with a path below it.
pub fn other_targets() -> Vec<(&'static str, String)> {
    let mut targets = vec![
        ("GET", "/v1/nothing".to_owned()),
        (
            "POST",
            "/v1/runs/019af463-8f9b-7001-8203-040506070809/stop".to_owned(),
        ),
    ];
    for reserved in Resource::ALL.into_iter().filter(|r| r.reserved()) {
        targets.push(("GET", format!("/v1/{}", reserved.name())));
        targets.push(("POST", format!("/v1/{}/x", reserved.name())));
    }
    targets
}

/// The whole table that both servers run: the cases of [`cases`] on the example of every route of
/// [`ROUTES`] and on [`other_targets`], each under the method it is listed with, so that a refusal
/// is the same on any path; and on each of them, under every other method of [`METHODS`], the
/// cases that show the four rules in their order.
pub fn table(under: &Under<'_>) -> Vec<Case> {
    let mut targets: Vec<(&'static str, String)> = ROUTES
        .iter()
        .map(|route| (route.method.name(), route.example_path()))
        .collect();
    targets.extend(other_targets());
    let mut table = Vec::new();
    for (listed, path) in &targets {
        for method in METHODS {
            let all = cases(under, method, path);
            if method == *listed {
                table.extend(all);
            } else {
                table.extend(
                    all.into_iter()
                        .filter(|case| OTHER_METHOD.contains(&case.name)),
                );
            }
        }
    }
    table
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use hive_core::id::PersonId;

    use super::*;
    use crate::contract::account_order::{OrderBody, SkipBody};
    use crate::contract::budgets::BudgetBody;
    use crate::contract::inbox::{AnswerRequest, ConfirmRulesRequest, DeferRequest};
    use crate::contract::kept_tasks::{ChangeTask, CreateTask, TickLine, UntickLine};
    use crate::contract::launch::{LaunchBody, PromptBody};
    use crate::contract::messages::SendMessage;
    use crate::contract::project_moves::ConfirmMove;
    use crate::contract::proposals::DecideRequest;
    use crate::contract::rotation::{ContinueBody, RotateBody};
    use crate::contract::routes::ROUTES;
    use crate::contract::secrets::{RotatedBody, ScopeBody, StoreBody, UseBody};
    use crate::contract::templates::ConfirmTemplatesRequest;
    use crate::contract::unknown_events::AcceptUnknownRequest;

    const PORT: u16 = 47123;
    const DEV: &str = "http://localhost:5173";

    fn person(n: u8) -> Actor {
        let id: PersonId = format!("019af463-8f9b-7003-8203-0405060708{n:02x}")
            .parse()
            .expect("the id of a person of the test");
        Actor::Person { person: id }
    }

    fn token() -> Token {
        Token::from_bytes([42; 32])
    }

    fn at(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(1_765_000_000_000 + millis).expect("a time of the test")
    }

    /// A door with one page opened on it, and the credential of that page.
    fn door() -> (Door, Token) {
        let mut door = Door::new(PORT, token(), person(1), vec![DEV.to_owned()]);
        let code = door.codes.make(person(1), [11; 32], at(0)).code;
        let page = door
            .open(&OpenRequest { code }, [12; 32], at(1))
            .expect("a code that was just made opens a page")
            .token;
        (door, page)
    }

    fn table_of(page: &Token) -> Vec<Case> {
        table(&Under {
            port: PORT,
            token: &token(),
            page,
            dev: DEV,
        })
    }

    /// The path of a case: its target without the query.
    fn path(case: &Case) -> &str {
        case.target.split('?').next().unwrap_or_default()
    }

    /// The route whose method and example path a request has, read from the table of routes apart
    /// from `find`.
    fn route_of(method: &str, path: &str) -> Option<&'static Route> {
        ROUTES
            .iter()
            .find(|route| route.method.name() == method && route.example_path() == path)
    }

    /// Whether a case asks a route that takes a code.
    fn opens(case: &Case) -> bool {
        route_of(case.method, path(case)).is_some_and(|route| route.takes == Takes::Code)
    }

    /// What `then` makes of what `admit` decides for a case, with the path taken from its target.
    fn decide_then<T>(door: &Door, case: &Case, then: impl FnOnce(Admitted<'_>) -> T) -> T {
        let path = path(case);
        let headers: Vec<(&str, &str)> = case
            .headers
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        then(admit(
            door,
            &Asked {
                method: case.method,
                path,
                headers: &headers,
            },
        ))
    }

    /// Whether `admit` lets a case pass, or the code of its refusal.
    fn decide(door: &Door, case: &Case) -> Result<(), ErrorCode> {
        decide_then(door, case, |admitted| admitted.map(drop))
    }

    #[test]
    fn admit_keeps_every_case_of_the_table_on_every_route() {
        let (door, page) = door();
        let table = table_of(&page);
        assert!(
            table.len() > 30 * ROUTES.len(),
            "the table holds {} cases",
            table.len()
        );
        for case in &table {
            let admitted = decide_then(&door, case, |admitted| format!("{admitted:?}"));
            assert_eq!(
                decide(&door, case),
                case.expect,
                "the case \"{}\" on {} {} is {} by admit where the table says {:?}. The rules of the door are the host, the origin, the credential and the method, in this order, the first that a request breaks deciding: read admit in door.rs",
                case.name,
                case.method,
                case.target,
                admitted,
                case.expect
            );
        }
    }

    #[test]
    fn the_table_asks_every_method_and_every_reserved_name() {
        let (_, page) = door();
        let table = table_of(&page);
        for method in METHODS {
            assert!(
                table.iter().any(|case| case.method == method),
                "the table of door.rs asks no case under {method}: table() takes every method of METHODS"
            );
        }
        for reserved in Resource::ALL.into_iter().filter(|r| r.reserved()) {
            for path in [
                format!("/v1/{}", reserved.name()),
                format!("/v1/{}/x", reserved.name()),
            ] {
                assert!(
                    table.iter().any(|case| case.target == path),
                    "the table of door.rs asks nothing of {path}: other_targets() takes every reserved name and a path below it"
                );
            }
        }
        for code in [
            ErrorCode::HostRefused,
            ErrorCode::OriginRefused,
            ErrorCode::TokenMissing,
            ErrorCode::TokenRefused,
            ErrorCode::TokenNeeded,
            ErrorCode::MethodNotAllowed,
        ] {
            assert!(
                table.iter().any(|case| case.expect == Err(code)),
                "no case of the table of door.rs is refused with {code}"
            );
        }
    }

    #[test]
    fn what_passed_reaches_the_route_of_its_own_request_and_only_a_credential_gives_an_actor() {
        let (door, page) = door();
        let mut reached = [0; 3];
        for case in &table_of(&page) {
            decide_then(&door, case, |admitted| {
                reaches(case, admitted, &mut reached)
            });
        }
        assert!(
            reached.iter().all(|count| *count > 0),
            "the table reaches {reached:?} of the routes of a credential, of a code and of none"
        );
    }

    /// Holds what passed for a case to the route of its own request, and counts what it reached.
    fn reaches(case: &Case, admitted: Admitted<'_>, reached: &mut [u32; 3]) {
        let Ok(passed) = admitted else {
            return;
        };
        assert_eq!(
            (passed.method(), passed.path()),
            (case.method, path(case)),
            "the case \"{}\" passes the door as another request than the one it decided on: admit in door.rs keeps the method and the path of the request in what passed",
            case.name
        );
        let expected = route_of(case.method, path(case));
        match (passed.reach(), expected) {
            (Reached::Credential { route, actor, .. }, Some(expected))
                if route == expected && route.takes != Takes::Code =>
            {
                assert_eq!(actor, person(1), "{}", case.name);
                reached[0] += 1;
            }
            (Reached::Code { route, .. }, Some(expected))
                if route == expected && route.takes == Takes::Code =>
            {
                reached[1] += 1;
            }
            (Reached::Refused { problem, allow }, Some(expected))
                if launch::needs_setting(expected) =>
            {
                assert_eq!(
                    (problem, allow),
                    (launch::off(expected), Vec::new()),
                    "the case \"{}\" on {} {}: a command of a session is refused while the setting steer is off, and the door of the test holds it off",
                    case.name,
                    case.method,
                    case.target
                );
                reached[2] += 1;
            }
            (Reached::Refused { problem, allow }, None) => {
                assert!(
                    matches!(problem.status(), 404 | 405 | 501),
                    "{}: {problem:?}",
                    case.target
                );
                assert_eq!(
                    allow.is_empty(),
                    problem.status() != 405,
                    "{} {}: a 405 names the methods of its path in Allow, and no other refusal names any: {allow:?}",
                    case.method,
                    case.target
                );
                reached[2] += 1;
            }
            (got, expected) => panic!(
                "the case \"{}\" on {} {} reaches {got:?}, where the table of routes leads it to {expected:?}: a route that takes a credential is reached with the actor of the credential and the route that takes a code with no actor, as Route::takes in routes.rs says. Read admit in door.rs",
                case.name, case.method, case.target
            ),
        }
    }

    #[test]
    fn a_command_of_a_session_is_refused_after_the_credential_while_steer_is_off() {
        let (mut door, page) = door();
        let own = format!("127.0.0.1:{PORT}");
        let ask = |door: &Door, path: &str, credential: Option<&Token>| {
            let bearer = credential.map(|token| format!("Bearer {}", token.as_str()));
            let mut headers = vec![("Host", own.as_str())];
            if let Some(bearer) = bearer.as_deref() {
                headers.push(("Authorization", bearer));
            }
            let asked = Asked {
                method: "POST",
                path,
                headers: &headers,
            };
            admit(door, &asked).map(|passed| match passed.reach() {
                Reached::Credential { route, .. } => Ok(route.id),
                Reached::Refused { problem, .. } => Err(problem),
                Reached::Code { .. } => Err(refusal(ErrorCode::Internal)),
            })
        };
        assert!(
            !door.steer,
            "a door holds the setting steer off until its server turns it on"
        );
        for id in launch::COMMANDS {
            let path = route_by_id(id).example_path();
            assert_eq!(
                ask(&door, &path, None),
                Err(ErrorCode::TokenMissing),
                "{id} with no credential: the door asks the credential before the setting"
            );
            for credential in [&token(), &page] {
                assert_eq!(
                    ask(&door, &path, Some(credential)),
                    Ok(Err(launch::off(route_by_id(id)))),
                    "{id} while the setting steer is off"
                );
            }
        }
        assert_eq!(
            ask(&door, "/v1/codes", Some(&token())),
            Ok(Ok("codes.make")),
            "the setting steer holds back a route that is no command of a session"
        );
        door.steer = true;
        for id in launch::COMMANDS {
            let path = route_by_id(id).example_path();
            for credential in [&token(), &page] {
                assert_eq!(
                    ask(&door, &path, Some(credential)),
                    Ok(Ok(*id)),
                    "{id} while the setting steer is on: a page and the token of api.json reach it"
                );
            }
        }
    }

    /// The route of the table with the id `id`.
    fn route_by_id(id: &str) -> &'static Route {
        ROUTES
            .iter()
            .find(|route| route.id == id)
            .unwrap_or_else(|| panic!("{id} is no route of the table"))
    }

    #[test]
    fn only_a_route_that_takes_a_code_passes_without_a_credential() {
        let (door, _) = door();
        let own = format!("127.0.0.1:{PORT}");
        let headers = [("host", own.as_str())];
        let mut codes = Vec::new();
        for route in ROUTES {
            let path = route.example_path();
            let asked = Asked {
                method: route.method.name(),
                path: &path,
                headers: &headers,
            };
            match (route.takes, admit(&door, &asked).map(Passed::reach)) {
                (Takes::Code, Ok(Reached::Code { route: reached, .. })) if reached == route => {
                    codes.push((route.method, route.path));
                }
                (Takes::Credential | Takes::Installation, Err(ErrorCode::TokenMissing)) => {}
                (takes, admitted) => panic!(
                    "{route:?}, which takes {takes:?} at the door, is {admitted:?} by admit for a request with no credential: admit reads what a route takes from the table of routes"
                ),
            }
        }
        assert_eq!(
            codes,
            [(Method::Post, OPEN_PATH)],
            "the routes that take a code in routes.rs are not POST {OPEN_PATH} alone"
        );
        for (method, path) in [
            ("GET", "/v1/open"),
            ("POST", "/v1/open/x"),
            ("POST", "/v1/OPEN"),
            ("post", "/v1/open"),
            ("POST", "/v1/nothing"),
            ("HEAD", "/v1/open"),
        ] {
            let asked = Asked {
                method,
                path,
                headers: &headers,
            };
            assert_eq!(
                admit(&door, &asked),
                Err(ErrorCode::TokenMissing),
                "{method} {path}"
            );
        }
    }

    #[test]
    fn a_method_that_no_route_takes_is_refused_after_the_credential_with_every_method_allowed() {
        let (door, page) = door();
        let own = format!("127.0.0.1:{PORT}");
        let bearer = format!("Bearer {}", token().as_str());
        let paged = format!("Bearer {}", page.as_str());
        for method in ["HEAD", "OPTIONS", "PUT", "PATCH", "DELETE", "get", "post"] {
            let mut paths: Vec<String> = ROUTES.iter().map(Route::example_path).collect();
            paths.extend(other_targets().into_iter().map(|(_, path)| path));
            for path in &paths {
                for credential in [&bearer, &paged] {
                    let headers = [
                        ("Host", own.as_str()),
                        ("Authorization", credential.as_str()),
                    ];
                    let asked = Asked {
                        method,
                        path,
                        headers: &headers,
                    };
                    assert_eq!(
                        admit(&door, &asked),
                        Err(ErrorCode::MethodNotAllowed),
                        "{method} {path} passes the door or is refused otherwise: a method that no route takes is 405 after the credential, on any path, in admit of door.rs"
                    );
                }
            }
        }
        let allow: Vec<(&str, String)> = refused(ErrorCode::MethodNotAllowed)
            .into_iter()
            .filter(|(name, _)| *name == "Allow")
            .collect();
        assert_eq!(
            allow,
            [("Allow", "GET, POST".to_owned())],
            "the 405 of the door does not allow GET, POST: refused() in door.rs gives every method of Method::ALL"
        );
    }

    #[test]
    fn the_codes_and_the_commands_of_the_vault_take_the_token_of_the_api_file_and_never_a_page() {
        let (door, page) = door();
        let own = format!("127.0.0.1:{PORT}");
        let ask_at = |path: &str, credential: &Token| {
            let bearer = format!("Bearer {}", credential.as_str());
            let headers = [("Host", own.as_str()), ("Authorization", bearer.as_str())];
            let asked = Asked {
                method: "POST",
                path,
                headers: &headers,
            };
            admit(&door, &asked).map(|passed| match passed.reach() {
                Reached::Credential { route, .. } => Some(route.id),
                _ => None,
            })
        };
        let ask = |credential: &Token| ask_at("/v1/codes", credential);
        assert_eq!(
            ask_at("/v1/secrets/vault%3Areports-db/scope", &token()),
            Ok(Some("secrets.scope")),
            "the token of api.json does not reach a command of the vault"
        );
        assert_eq!(
            ask_at("/v1/secrets", &page),
            Err(ErrorCode::TokenNeeded),
            "the credential of a page reaches POST /v1/secrets: a page changes no secret, so the commands of the vault take Takes::Installation in routes.rs"
        );
        assert_eq!(
            ask(&token()),
            Ok(Some("codes.make")),
            "the token of api.json does not reach POST /v1/codes"
        );
        assert_eq!(
            ask(&page),
            Err(ErrorCode::TokenNeeded),
            "the credential of a page reaches POST /v1/codes: the route takes Takes::Installation in routes.rs, and admit in door.rs refuses a page there with token_needed"
        );
        let installation: Vec<&str> = ROUTES
            .iter()
            .filter(|route| route.takes == Takes::Installation)
            .map(|route| route.id)
            .collect();
        assert_eq!(
            installation,
            [
                "secrets.store",
                "secrets.rotated",
                "secrets.scope",
                "secrets.remove",
                "secrets.use",
                "unknown-events.accept",
                "codes.make"
            ],
            "the routes that take the token of api.json only are not the commands of the vault, the yes to lost events and codes.make"
        );
    }

    #[test]
    fn the_oldest_page_gives_way_and_the_token_of_the_api_file_never_does() {
        let (mut door, _) = door();
        let own = format!("127.0.0.1:{PORT}");
        let ask = |door: &Door, token: &Token| {
            let bearer = format!("Bearer {}", token.as_str());
            let headers = [("Host", own.as_str()), ("Authorization", bearer.as_str())];
            let asked = Asked {
                method: "GET",
                path: "/v1/actor",
                headers: &headers,
            };
            admit(door, &asked).map(drop)
        };
        let mut pages = Vec::new();
        for n in 0..3 * PAGES_MOST {
            let byte = u8::try_from(n).expect("fewer pages than a byte counts");
            let code = door.codes.make(person(2), [byte; 32], at(0)).code;
            let page = door
                .open(&OpenRequest { code }, [byte.wrapping_add(128); 32], at(1))
                .expect("a code that was just made opens a page");
            pages.push(page.token);
            assert!(
                door.pages.len() <= PAGES_MOST,
                "the door holds {} credentials of pages, more than PAGES_MOST: Door::open in door.rs lets the oldest give way",
                door.pages.len()
            );
            assert_eq!(
                ask(&door, &token()),
                Ok(()),
                "the token of api.json gave way to the credential of a page: it is no credential of a page and never gives way (Door::open in door.rs)"
            );
        }
        let (gone, kept) = pages.split_at(pages.len() - PAGES_MOST);
        for page in gone {
            assert_eq!(
                ask(&door, page),
                Err(ErrorCode::TokenRefused),
                "the credential of a page past PAGES_MOST still passes: the oldest gives way in Door::open of door.rs"
            );
        }
        for page in kept {
            assert_eq!(ask(&door, page), Ok(()));
        }
        assert!(
            refusal(ErrorCode::TokenRefused).message.contains("again"),
            "the refusal of a credential that gave way does not tell the page to open again"
        );
    }

    #[test]
    fn a_refusal_is_the_same_on_any_path() {
        let (door, page) = door();
        let table = table_of(&page);
        for case in table
            .iter()
            .filter(|case| case.target.starts_with("/v1/installation"))
        {
            for other in table
                .iter()
                .filter(|other| other.name == case.name && other.method == case.method)
            {
                if opens(other)
                    || route_of(other.method, path(other))
                        .is_some_and(|route| route.takes == Takes::Installation)
                {
                    continue;
                }
                assert_eq!(
                    decide(&door, other).map(drop),
                    decide(&door, case).map(drop),
                    "the case \"{}\" is decided otherwise on {} than on {}",
                    case.name,
                    other.target,
                    case.target
                );
            }
        }
    }

    #[test]
    fn a_code_lets_a_page_in_once_and_for_a_minute() {
        let (mut door, _) = door();
        let view = door.codes.make(person(2), [1; 32], at(0));
        assert_eq!(view.expires_at, at(60_000));
        let request = OpenRequest { code: view.code };
        let credential = door
            .open(&request, [2; 32], at(59_999))
            .expect("a code of 59 999 ms opens a page");
        assert_eq!(
            door.open(&request, [3; 32], at(59_999)),
            Err(ErrorCode::CodeRefused),
            "a code opens a second page: Codes::redeem in door.rs takes a code out once it is used"
        );
        let own = format!("127.0.0.1:{PORT}");
        let bearer = format!("Bearer {}", credential.token.as_str());
        let headers = [("Host", own.as_str()), ("Authorization", bearer.as_str())];
        let asked = Asked {
            method: "GET",
            path: "/v1/actor",
            headers: &headers,
        };
        let Ok(Reached::Credential { actor, .. }) = admit(&door, &asked).map(Passed::reach) else {
            panic!("the credential of a page does not pass the door");
        };
        assert_eq!(
            actor,
            person(2),
            "the credential of a page stands for the actor that made its code"
        );
        let late = door.codes.make(person(2), [4; 32], at(0));
        let late = OpenRequest { code: late.code };
        assert_eq!(
            door.open(&late, [5; 32], at(60_000)),
            Err(ErrorCode::CodeRefused),
            "a code of a minute opens a page: it lives CODE_LIFETIME_MS and no longer"
        );
        for wrong in [Code::from_bytes([6; 32]), Code::from_bytes([42; 32])] {
            let wrong = OpenRequest { code: wrong };
            assert_eq!(
                door.open(&wrong, [6; 32], at(1)),
                Err(ErrorCode::CodeRefused),
                "a code that the door did not make opens a page"
            );
        }
        assert_eq!(refusal(ErrorCode::CodeRefused).status(), 401);
    }

    #[test]
    fn a_code_of_any_other_form_is_a_code_that_the_server_did_not_make() {
        let (mut door, _) = door();
        let made = door.codes.make(person(1), [7; 32], at(0)).code;
        let forms = [
            ("of another length", made.as_str()[..42].to_owned()),
            ("of another alphabet", format!("{}=", &made.as_str()[..42])),
            ("the empty one", String::new()),
        ];
        for (form, text) in forms {
            let body = serde_json::json!({ "code": text }).to_string();
            let read = read_body::<OpenRequest>(body.as_bytes()).unwrap_or_else(|refused| {
                panic!(
                    "a code {form} is refused as {:?}, where a code reads as any string and is 401 code_refused: the form of a code is the server's own (Code in door.rs)",
                    refused.error
                )
            });
            assert_eq!(
                door.open(&read, [8; 32], at(1)),
                Err(ErrorCode::CodeRefused),
                "a code {form} opens a page, where it is a code that the server did not make"
            );
        }
        let schema = schemars::schema_for!(Code);
        for word in ["pattern", "minLength", "maxLength", "format"] {
            assert!(
                schema.get(word).is_none(),
                "the schema of a code says {word}, where the form of a code is the server's own: {}",
                schema.as_value()
            );
        }
        let read: OpenRequest = read_body(format!(r#"{{"code":"{}"}}"#, made.as_str()).as_bytes())
            .expect("the code that the server made reads as the body of POST /v1/open");
        assert!(
            door.open(&read, [8; 32], at(1)).is_ok(),
            "the code that the server made opens no page after codes of other forms were refused"
        );
    }

    #[test]
    fn the_oldest_code_gives_way_beyond_the_most() {
        let mut codes = Codes::default();
        let first = codes.make(person(1), [0; 32], at(0));
        for n in 1..=CODES_MOST {
            let byte = u8::try_from(n).expect("fewer codes than a byte counts");
            codes.make(person(1), [byte; 32], at(1));
        }
        assert_eq!(codes.pending.len(), CODES_MOST);
        assert_eq!(
            codes.redeem(&first.code, at(2)),
            Err(ErrorCode::CodeRefused),
            "the oldest code did not give way to the code past CODES_MOST"
        );
        let expired = codes.make(person(1), [200; 32], at(70_000));
        assert_eq!(
            codes.pending.len(),
            1,
            "the codes that expired are forgotten"
        );
        assert_eq!(codes.redeem(&expired.code, at(70_001)), Ok(person(1)));
    }

    #[test]
    fn a_token_is_43_characters_of_base64url_and_prints_as_nothing() {
        let counting: [u8; 32] =
            core::array::from_fn(|n| u8::try_from(n).expect("32 bytes count in a byte"));
        assert_eq!(
            Token::from_bytes(counting).as_str(),
            "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8"
        );
        assert_eq!(
            Token::from_bytes([255; 32]).as_str(),
            "__________________________________________8"
        );
        let token = token();
        assert!(token.is(token.as_str()), "a token is not itself");
        assert!(
            !token.is(&token.as_str()[1..]),
            "a token is a text one character shorter"
        );
        assert!(
            !token.is(Token::from_bytes([43; 32]).as_str()),
            "a token is another token"
        );
        assert_eq!(format!("{token:?}"), "Token(..)");
        let code = Code::from_bytes([42; 32]);
        assert_eq!(format!("{code:?}"), "Code(..)");
        assert_eq!(
            format!("{:?}", OpenRequest { code }),
            "OpenRequest { code: Code(..) }",
            "the body of POST /v1/open prints its code"
        );
        let (mut door, page) = door();
        door.codes.make(person(1), [9; 32], at(0));
        let printed = format!("{door:?}");
        assert!(
            !printed.contains(token.as_str())
                && !printed.contains(page.as_str())
                && !printed.contains(Code::from_bytes([9; 32]).as_str()),
            "the door prints a token or a code: {printed}"
        );
        for bad in [
            "",
            "a",
            &"a".repeat(44),
            &format!("{}=", &token.as_str()[..42]),
        ] {
            assert_eq!(Token::try_from(bad.to_owned()), Err(Malformed), "{bad:?}");
        }
        assert_eq!(
            Malformed.to_string(),
            "43 characters of A-Z, a-z, 0-9, - and _"
        );
    }

    #[test]
    fn the_api_file_is_written_as_four_fields_and_read_with_more() {
        let file = ApiFile {
            api: 1,
            port: PORT,
            token: token(),
            proof: ProofKey::from_bytes([0xab; 32]),
        };
        let text = serde_json::to_string(&file).expect("the file api.json is written as JSON");
        assert_eq!(
            text,
            format!(
                r#"{{"api":1,"port":47123,"token":"{}","proof":"{}"}}"#,
                token().as_str(),
                "ab".repeat(32)
            )
        );
        let later = text.replace("{", r#"{"pid":7,"#);
        let read: ApiFile =
            serde_json::from_str(&later).expect("api.json with a field of a later revision reads");
        assert_eq!(read, file);
    }

    #[test]
    fn every_answer_of_every_route_carries_the_headers_of_the_contract() {
        let door_statuses = [401, 403, 405];
        let found_statuses = [404, 405, 501, 413];
        for route in ROUTES {
            let statuses = route
                .errors
                .iter()
                .map(|code| code.status())
                .chain(door_statuses)
                .chain(found_statuses)
                .chain([route.answer.status(), 500]);
            for status in statuses {
                let headers = headers(status, &[route.method]);
                let value = |name: &str| {
                    headers
                        .iter()
                        .find(|(given, _)| given.eq_ignore_ascii_case(name))
                        .map(|(_, value)| value.as_str())
                };
                assert_eq!(
                    value("Cache-Control"),
                    Some("no-store"),
                    "{} {status}",
                    route.id
                );
                assert_eq!(value("X-Content-Type-Options"), Some("nosniff"));
                assert_eq!(value("WWW-Authenticate").is_some(), status == 401);
                if status == 401 {
                    assert_eq!(value("WWW-Authenticate"), Some("Bearer"));
                }
                assert_eq!(
                    value("Allow").is_some(),
                    status == 405,
                    "{} {status}: a 405 and only a 405 has Allow",
                    route.id
                );
                if status == 405 {
                    assert_eq!(value("Allow"), Some(route.method.name()));
                }
                for (name, _) in &headers {
                    assert!(
                        about(name).is_some(),
                        "headers() in door.rs sets {name}, which about() does not say for the document"
                    );
                }
                assert!(
                    headers.iter().all(|(name, _)| {
                        let name = name.to_ascii_lowercase();
                        !name.starts_with("access-control-") && name != "set-cookie"
                    }),
                    "an answer of {} sets a cookie or a header of CORS",
                    route.id
                );
            }
        }
    }

    /// Holds that a body reads as `T`, and that the list of its values, which reads as `T` too, is no
    /// body.
    fn an_object_alone<T: DeserializeOwned>(id: &str, body: &str, list: &str) {
        for body in [body.to_owned(), format!(" \r\n\t{body}\n")] {
            let read = read_body::<T>(body.as_bytes()).map(|_| ());
            assert_eq!(read, Ok(()), "{id}: {body}");
        }
        assert!(serde_json::from_str::<T>(list).is_ok(), "{id}: {list}");
        for list in [list.to_owned(), format!(" \r\n\t{list}")] {
            let refused = read_body::<T>(list.as_bytes()).map(|_| ());
            let refused = refused.map_err(|why| why.error);
            assert_eq!(refused, Err(ErrorCode::BadBody), "{id}: {list}");
        }
    }

    #[test]
    fn the_body_of_every_route_that_takes_one_is_an_object_and_no_list_of_its_values() {
        const ID: &str = "019af463-8f9b-7001-8203-040506070809";
        const AT: &str = "2026-12-06T11:00:00.000Z";
        let every = r#"{"kind":"every"}"#;
        let scope = format!(r#"{{"projects":{every},"roles":{every},"nodes":{every}}}"#);
        let run = format!(r#"{{"kind":"run","run":"{ID}"}}"#);
        let rules = format!("sha256:{}", "0".repeat(64));
        let code = Code::from_bytes([3; 32]);
        let code = code.as_str();
        type Held = fn(&str, &str, &str);
        let line = r#"{"text":"x","by":{"kind":"agent"}}"#;
        let rows: [(&str, Held, String, String); 24] = [
            (
                "agents.rotate",
                an_object_alone::<RotateBody>,
                r#"{"way":"pack"}"#.to_owned(),
                r#"[null,"pack",null,null,null,null]"#.to_owned(),
            ),
            (
                "sessions.launch",
                an_object_alone::<LaunchBody>,
                format!(r#"{{"project":"{ID}","brief":"x"}}"#),
                format!(r#"["{ID}",null,null,"x"]"#),
            ),
            (
                "sessions.prompt",
                an_object_alone::<PromptBody>,
                r#"{"text":"x"}"#.to_owned(),
                r#"["x"]"#.to_owned(),
            ),
            (
                "sessions.continue",
                an_object_alone::<ContinueBody>,
                r#"{"text":"x"}"#.to_owned(),
                r#"["x"]"#.to_owned(),
            ),
            (
                "secrets.store",
                an_object_alone::<StoreBody>,
                format!(
                    r#"{{"handle":"vault:client/reports-db","backend":"file","delivery":"helper","scope":{scope},"guard":"guarded"}}"#
                ),
                format!(r#"["vault:client/reports-db","file","helper",{scope},"guarded"]"#),
            ),
            (
                "secrets.rotated",
                an_object_alone::<RotatedBody>,
                r#"{"guard":"guarded"}"#.to_owned(),
                r#"["guarded"]"#.to_owned(),
            ),
            (
                "secrets.scope",
                an_object_alone::<ScopeBody>,
                format!(r#"{{"scope":{scope}}}"#),
                format!("[{scope}]"),
            ),
            (
                "secrets.use",
                an_object_alone::<UseBody>,
                r#"{"grant":"invented-grant"}"#.to_owned(),
                r#"["invented-grant"]"#.to_owned(),
            ),
            (
                "inbox.rules.confirm",
                an_object_alone::<ConfirmRulesRequest>,
                format!(r#"{{"rules":"{rules}"}}"#),
                format!(r#"["{rules}"]"#),
            ),
            (
                "project-moves.confirm",
                an_object_alone::<ConfirmMove>,
                format!(r#"{{"project":"{ID}","shown":"{rules}","said":"gone"}}"#),
                format!(r#"["{ID}","{rules}","gone"]"#),
            ),
            (
                "templates.confirm",
                an_object_alone::<ConfirmTemplatesRequest>,
                format!(r#"{{"templates":"{rules}","seen":null}}"#),
                format!(r#"["{rules}",null]"#),
            ),
            (
                "unknown-events.accept",
                an_object_alone::<AcceptUnknownRequest>,
                format!(r#"{{"shown":"{rules}"}}"#),
                format!(r#"["{rules}"]"#),
            ),
            (
                "account-order.set",
                an_object_alone::<OrderBody>,
                format!(r#"{{"order":["{ID}"],"seen":["{ID}"]}}"#),
                format!(r#"[["{ID}"],["{ID}"]]"#),
            ),
            (
                "account-order.skip",
                an_object_alone::<SkipBody>,
                format!(r#"{{"account":"{ID}","skipped":true,"until":null}}"#),
                format!(r#"["{ID}",true,null]"#),
            ),
            (
                "kept-tasks.create",
                an_object_alone::<CreateTask>,
                format!(r#"{{"run":"{ID}","title":"x","checklist":[{line}]}}"#),
                format!(r#"["{ID}","x",null,null,[{line}],null]"#),
            ),
            (
                "kept-tasks.change",
                an_object_alone::<ChangeTask>,
                format!(r#"{{"seen":"{ID}","title":"x"}}"#),
                format!(r#"["{ID}","x"]"#),
            ),
            (
                "kept-tasks.tick",
                an_object_alone::<TickLine>,
                format!(r#"{{"seen":"{ID}","evidence":{{"kind":"agent"}}}}"#),
                format!(r#"["{ID}",{{"kind":"agent"}}]"#),
            ),
            (
                "kept-tasks.untick",
                an_object_alone::<UntickLine>,
                format!(r#"{{"tick":"{ID}"}}"#),
                format!(r#"["{ID}"]"#),
            ),
            (
                "messages.send",
                an_object_alone::<SendMessage>,
                format!(r#"{{"to":"{ID}","message":"nudge","text":"x"}}"#),
                format!(r#"["{ID}","nudge","x"]"#),
            ),
            (
                "proposals.decide",
                an_object_alone::<DecideRequest>,
                format!(r#"{{"verdict":"accepted","diff":"{rules}"}}"#),
                format!(r#"["accepted","{rules}"]"#),
            ),
            // The empty list reads as an answer that says nothing, and `[0]` as the first option.
            (
                "inbox.answer",
                an_object_alone::<AnswerRequest>,
                r#"{"choice":0}"#.to_owned(),
                "[0]".to_owned(),
            ),
            (
                "inbox.defer",
                an_object_alone::<DeferRequest>,
                format!(r#"{{"until":"{AT}"}}"#),
                format!(r#"["{AT}"]"#),
            ),
            (
                "budgets.set",
                an_object_alone::<BudgetBody>,
                format!(r#"{{"place":{run},"cap":null,"unit":"money"}}"#),
                format!(r#"[{run},null,"money"]"#),
            ),
            (
                "open.redeem",
                an_object_alone::<OpenRequest>,
                format!(r#"{{"code":"{code}"}}"#),
                format!(r#"["{code}"]"#),
            ),
        ];
        for (id, held, body, list) in &rows {
            held(id, body, list);
        }
        let asked: BTreeSet<&str> = rows.iter().map(|(id, ..)| *id).collect();
        let take: BTreeSet<&str> = ROUTES
            .iter()
            .filter(|route| route.request.is_some())
            .map(|route| route.id)
            .collect();
        assert_eq!(asked, take, "every route that takes a body is asked here");
    }

    #[test]
    fn a_body_reads_as_the_request_of_its_route_or_is_refused() {
        let code = Code::from_bytes([3; 32]);
        let body = format!(r#"{{"code":"{}"}}"#, code.as_str());
        let read: OpenRequest = read_body(body.as_bytes())
            .expect("a code of 43 characters reads as the body of POST /v1/open");
        assert_eq!(read.code, code);
        for bad in [
            &br#"{"code":"abc","actor":{"kind":"person"}}"#[..],
            br#"{"code":null}"#,
            br#"{"code":7}"#,
            b"code=abc",
            b"",
            br#"{}"#,
        ] {
            let refused = read_body::<OpenRequest>(bad).err().unwrap_or_else(|| {
                panic!(
                    "read_body takes {:?} as the body of POST /v1/open, which is no OpenRequest: a request refuses what it does not know (door.rs)",
                    String::from_utf8_lossy(bad)
                )
            });
            assert_eq!(
                refused.error,
                ErrorCode::BadBody,
                "{:?}",
                String::from_utf8_lossy(bad)
            );
            assert_eq!(refused.status(), 400);
        }
        let long = vec![b' '; BODY_MOST + 1];
        let refused =
            read_body::<OpenRequest>(&long).expect_err("a body past BODY_MOST is refused");
        assert_eq!(refused.status(), 413);
        let refused = no_body(&long).expect_err("a body past BODY_MOST is refused");
        assert_eq!(refused.error, ErrorCode::BodyTooLarge);
        assert_eq!(no_body(b""), Ok(()));
        let refused = no_body(b"{}").expect_err("a body where the route takes none is refused");
        assert_eq!(refused.error, ErrorCode::BadBody);
    }

    #[test]
    fn the_routes_of_the_door_are_found() {
        let route = |id| {
            crate::contract::routes::route(id)
                .unwrap_or_else(|| panic!("the route {id} is in the table of routes"))
        };
        assert_eq!(
            find(Method::Post, "/v1/codes"),
            Found::Route(route("codes.make"), vec![])
        );
        assert_eq!(
            find(Method::Post, OPEN_PATH),
            Found::Route(route("open.redeem"), vec![])
        );
        assert_eq!(
            find(Method::Get, OPEN_PATH),
            Found::Method(vec![Method::Post]),
            "there is no GET /v1/open"
        );
        for code in [
            ErrorCode::HostRefused,
            ErrorCode::OriginRefused,
            ErrorCode::TokenMissing,
            ErrorCode::TokenRefused,
            ErrorCode::TokenNeeded,
            ErrorCode::MethodNotAllowed,
            ErrorCode::CodeRefused,
        ] {
            let problem = refusal(code);
            assert_eq!(problem.error, code);
            assert_ne!(
                problem.message, "The request is refused.",
                "refusal() in door.rs has no words of its own for {code}"
            );
        }
    }
}
