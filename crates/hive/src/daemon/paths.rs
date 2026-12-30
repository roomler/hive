//! The paths of the daemon's own, outside `/v1`: no route of the document, and no client of the API
//! asks them (the module doc of `door.rs`).
//!
//! - `POST /hooks/<harness>` takes the token of `api.json`, or the key of the hooks of the type
//!   `http` (`hook_key.rs`), and the hub answers it with the adapter of the harness.
//! - `POST /statusline/<harness>` takes the token of `api.json`, and the hub answers it with the
//!   adapter of the harness, as a hook.
//! - `POST /telemetry/<harness>/v1/<signal>` takes the token of `api.json`, and the receiver of the
//!   harness answers it (`telemetry.rs`).
//! - `POST /daemon/stop` takes the token of `api.json`, and the stop answers it.
//! - `POST /daemon/hook-key` takes the token of `api.json`, and gives, draws or turns the key of
//!   the hooks of the type `http`, or forgets it (`hook_key.rs`).
//! - `POST /daemon/code` takes the token of `api.json`, and says whether a page handed in a one-time
//!   code (`opened.rs`).
//! - `GET /daemon/steer` takes the token of `api.json`, and says how the setting steer stands.
//!   `POST /daemon/steer/on` and `POST /daemon/steer/off` take it as well, from the person alone, and
//!   turn it (`steered.rs`).
//! - `POST /daemon/over` takes it as well, from the person alone, who says that a session is over of which nobody
//!   knows a process, and `GET /daemon/over` lists those sessions (`hub/over.rs`).
//! - `GET /`, `GET /ui/<path>` and `GET /assets/<file>` take nothing, and the web UI answers them
//!   (`ui.rs`).
//!
//! A status line is what the harness feeds its status line, which `hive statusline` posts as it
//! came (block B12). The hub hands it to the adapter as an input of the source `status_line`, reads
//! nothing of it, and answers it as it answers a hook of the harness. The shim keeps no status line
//! in its spool: one that was not taken is gone, and the next one stands for it.
//!
//! Every request passes [`admit`](hive_api::contract::door::admit) first, whatever its path, and
//! the door's refusal is its answer: no layer answers before it.
//!
//! - **The token of `api.json` alone.** A path that takes the token takes it as a route of
//!   [`Takes::Installation`](hive_api::contract::routes::Takes) does: a request that passed the
//!   door with the credential of a page is answered `403 token_needed` ([`installation_only`]).
//!   The door does not know these paths, so the daemon holds the rule after it, with the token
//!   that it drew, in constant time (the note of B07 on #14). A hub that the daemon gave no token
//!   refuses every such path, whatever its credential. The hub of the walking skeleton, made
//!   without a token of its own (`Hub::new`), takes the token of its door, as the door judges it
//!   for a route that takes the token of `api.json` alone.
//! - **The pages take no credential** (the decision on #5). The door's rules run in their order,
//!   the host, the origin, the credential and the method, so a request that the door refuses for
//!   its credential alone, `401 token_missing`, has passed the host and the origin. A request to a
//!   page that passed the door, or was refused for that reason alone, is answered with the page
//!   where it is a `GET`, and `405 method_not_allowed` with `Allow: GET` where it is not. One more
//!   request is answered with a page: a person who opens a document of the web UI from elsewhere,
//!   by the file of `hive open` or by a link, whose origin the door refuses (`ui.rs`, A page that
//!   is opened from elsewhere). One that the door refused for any other reason is answered as the
//!   door said. So a script, a frame and a form of another site, and a name rebound to the loopback
//!   address, get no page.
//! - **The key of the hooks on the path of a hook alone.** The door refuses the key of the hooks as
//!   an unknown token, `401 token_refused`. Where the request is a `POST` to the path of a hook
//!   and its credential is that key, the daemon admits it after the door (`hook_key.rs`, What it
//!   admits). On every other path and route, and with every other method, the door's refusal
//!   stands.
//! - **Nothing else.** A path outside `/v1` that the list above does not name is what the door made
//!   of it: `404` once the door passed it. The paths near the routes that the check of the test kit
//!   asks, such as `/v2/runs` or `/V1/RUNS`, are no page.

use hive_api::contract::door::Token;
use hive_api::contract::error::ErrorCode;

/// The prefix of the path of a hook.
pub const HOOKS: &str = "/hooks/";

/// The prefix of the path of a status line.
pub const STATUS_LINE: &str = "/statusline/";

/// The prefix of the paths of telemetry.
pub const TELEMETRY: &str = "/telemetry/";

/// The path of the stop.
pub const STOP: &str = "/daemon/stop";

/// The path that gives the key of the hooks of the type `http`.
pub const HOOK_KEY: &str = "/daemon/hook-key";

/// The path that says whether a one-time code was used.
pub const CODE: &str = "/daemon/code";

/// The path that says how the setting steer stands.
pub const STEER: &str = "/daemon/steer";

/// The path that turns the setting steer on.
pub const STEER_ON: &str = "/daemon/steer/on";

/// The path that turns the setting steer off.
pub const STEER_OFF: &str = "/daemon/steer/off";

/// The path on which the person says that a session is over.
pub const OVER: &str = "/daemon/over";

/// One request of each kind of path of the daemon's own, by its method and its path: what a test of
/// the door asks beside every route of the document, so that the door holds every path that the
/// daemon answers. A test holds the list to every kind of [`Own`].
pub const EXAMPLES: &[(&str, &str)] = &[
    ("POST", "/hooks/claude-code"),
    ("POST", "/statusline/claude-code"),
    ("POST", "/telemetry/claude-code/v1/logs"),
    ("POST", STOP),
    ("POST", HOOK_KEY),
    ("POST", CODE),
    ("GET", STEER),
    ("POST", STEER_ON),
    ("POST", STEER_OFF),
    ("POST", OVER),
    ("GET", "/"),
    ("GET", "/ui/runs"),
    ("GET", "/assets/index.js"),
];

/// A path of the daemon's own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Own<'a> {
    /// The hook of a harness.
    Hook {
        /// The name of the harness.
        harness: &'a str,
    },
    /// The status line of a harness, which the hub takes as a hook, of the source `status_line`.
    StatusLine {
        /// The name of the harness.
        harness: &'a str,
    },
    /// A signal of telemetry of a harness.
    Telemetry {
        /// The name of the harness.
        harness: &'a str,
        /// The signal: `logs`, `metrics` or `traces`.
        signal: &'a str,
    },
    /// The stop.
    Stop,
    /// The key of the hooks of the type `http`.
    HookKey,
    /// Whether a one-time code was used.
    Code,
    /// The setting steer.
    Steer {
        /// What the path turns it to, or `None` for the one that says how it stands.
        turn: Option<bool>,
    },
    /// The word of the person that a session is over.
    Over,
    /// A page of the web UI.
    Page {
        /// The path, as it came.
        path: &'a str,
    },
}

impl<'a> Own<'a> {
    /// The path of the daemon's own that `path` is, without its query, or `None`.
    pub fn of(path: &'a str) -> Option<Self> {
        if let Some(harness) = path.strip_prefix(HOOKS) {
            return Some(Self::Hook { harness });
        }
        if let Some(harness) = path.strip_prefix(STATUS_LINE) {
            return Some(Self::StatusLine { harness });
        }
        if let Some(rest) = path.strip_prefix(TELEMETRY) {
            let (harness, signal) = rest.split_once("/v1/")?;
            return Some(Self::Telemetry { harness, signal });
        }
        if path == STOP {
            return Some(Self::Stop);
        }
        if path == HOOK_KEY {
            return Some(Self::HookKey);
        }
        if path == CODE {
            return Some(Self::Code);
        }
        if path == OVER {
            return Some(Self::Over);
        }
        for (steer, turn) in [
            (STEER, None),
            (STEER_ON, Some(true)),
            (STEER_OFF, Some(false)),
        ] {
            if path == steer {
                return Some(Self::Steer { turn });
            }
        }
        if path == "/" || path.starts_with("/ui/") || path.starts_with("/assets/") {
            return Some(Self::Page { path });
        }
        None
    }

    /// Whether the path takes the token of `api.json` alone.
    pub fn takes_the_token(&self) -> bool {
        !matches!(self, Self::Page { .. })
    }
}

/// The rule of a path that takes the token of `api.json` alone, after the door: the credential of
/// the request, which the door accepted, is `token`, or the answer is `403 token_needed`.
pub fn installation_only(headers: &[(&str, &str)], token: &Token) -> Result<(), ErrorCode> {
    // Read as the door reads it: the scheme in any case, then the token.
    let given = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))
        .and_then(|(_, value)| value.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token);
    match given {
        Some(text) if token.is(text) => Ok(()),
        _ => Err(ErrorCode::TokenNeeded),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::hub::testing::{Hubbed, code, hub_with};
    use crate::daemon::hub::{Given, Hub};

    /// The kind of each path of the daemon's own, by an exhaustive match: a kind added to [`Own`]
    /// fails to build here until it has a place, and so an example in [`EXAMPLES`].
    fn kind(own: Own<'_>) -> usize {
        match own {
            Own::Hook { .. } => 0,
            Own::Telemetry { .. } => 1,
            Own::Stop => 2,
            Own::Page { .. } => 3,
            Own::StatusLine { .. } => 4,
            Own::HookKey => 5,
            Own::Code => 6,
            Own::Steer { turn: None } => 7,
            Own::Steer { turn: Some(true) } => 8,
            Own::Steer { turn: Some(false) } => 9,
            Own::Over => 10,
        }
    }

    /// The kinds of [`kind`].
    const KINDS: usize = 11;

    #[test]
    fn every_kind_of_path_of_the_daemons_own_has_an_example() {
        let mut seen = [false; KINDS];
        for (method, path) in EXAMPLES {
            let own = Own::of(path).unwrap_or_else(|| panic!("{method} {path} is no own path"));
            seen[kind(own)] = true;
            let reads = matches!(own, Own::Page { .. } | Own::Steer { turn: None });
            assert_eq!(
                *method,
                if reads { "GET" } else { "POST" },
                "{path} is asked with the method that it takes"
            );
        }
        assert_eq!(seen, [true; KINDS], "each kind of own path has an example");
    }

    /// The answer to `method path` with `bearer`, and for a `POST` the input of a start of a
    /// session as its body.
    fn ask(
        hubbed: &mut Hubbed,
        method: &str,
        path: &str,
        bearer: &str,
    ) -> hive_api::server::Answer {
        let body: &[u8] = if method == "POST" {
            br#"{"hook_event_name":"SessionStart","session_id":"one","cwd":"/work/shop","source":"startup"}"#
        } else {
            b""
        };
        hubbed.ask(method, path, bearer, &[], body)
    }

    /// The paths of [`EXAMPLES`] that take the token.
    fn taking_the_token() -> impl Iterator<Item = (&'static str, &'static str)> {
        EXAMPLES
            .iter()
            .copied()
            .filter(|(_, path)| Own::of(path).is_some_and(|own| own.takes_the_token()))
    }

    #[test]
    fn the_credential_of_a_page_is_refused_on_every_path_that_takes_the_token() {
        let hubs: [(&str, Hubbed); 3] = [
            (
                "the daemon's hub, given the token of api.json",
                hub_with(7, |parts, token| {
                    Hub::with(
                        parts,
                        Given {
                            token: Some(token),
                            ..Given::default()
                        },
                    )
                }),
            ),
            (
                "the hub of the walking skeleton, given nothing",
                hub_with(7, |parts, _| Hub::new(parts)),
            ),
            (
                "a hub given no token",
                hub_with(7, |parts, _| Hub::with(parts, Given::default())),
            ),
        ];
        for (which, mut hubbed) in hubs {
            for (method, path) in taking_the_token() {
                let page = hubbed.page.clone();
                let answer = ask(&mut hubbed, method, path, &page);
                assert_eq!(
                    (answer.status, code(&answer)),
                    (403, Some(ErrorCode::TokenNeeded)),
                    "{which}: {method} {path} with the credential of a page"
                );
                let token = hubbed.token.clone();
                let answer = ask(&mut hubbed, method, path, &token);
                if which == "a hub given no token" {
                    assert_eq!(
                        (answer.status, code(&answer)),
                        (403, Some(ErrorCode::TokenNeeded)),
                        "{which} refuses {method} {path} whatever its credential"
                    );
                } else {
                    assert!(
                        !matches!(answer.status, 401 | 403),
                        "{which}: {method} {path} with the token of api.json passes: {} {:?}",
                        answer.status,
                        code(&answer)
                    );
                }
            }
            // A route of the API takes the credential of a page as the door says.
            let page = hubbed.page.clone();
            let answer = ask(&mut hubbed, "GET", "/v1/installation", &page);
            assert_eq!(
                answer.status, 200,
                "{which}: a route takes the credential of a page"
            );
        }
    }

    #[test]
    fn the_paths_near_the_routes_are_no_page() {
        for path in ["/v2/runs", "/V1/RUNS", "/v1//runs", "/v1/runs/", "/uix"] {
            assert_eq!(Own::of(path), None, "{path}");
        }
    }

    #[test]
    fn a_hook_names_its_harness() {
        assert_eq!(
            Own::of("/hooks/claude-code"),
            Some(Own::Hook {
                harness: "claude-code"
            })
        );
    }

    #[test]
    fn a_hook_and_a_status_line_are_told_apart_and_a_path_that_begins_like_one_is_neither() {
        assert_eq!(
            Own::of("/statusline/claude-code"),
            Some(Own::StatusLine {
                harness: "claude-code"
            })
        );
        assert_ne!(
            Own::of("/statusline/claude-code"),
            Own::of("/hooks/claude-code")
        );
        for path in [
            "/statusline",
            "/statuslines/claude-code",
            "/statusline-claude-code",
            "/status-line/claude-code",
            "/StatusLine/claude-code",
            "/hooks",
            "/hooksx/claude-code",
            "/hook/claude-code",
            "/v1/statusline/claude-code",
        ] {
            assert_eq!(Own::of(path), None, "{path}");
        }
    }
}
