//! The key of the hooks of the type `http`: a credential of the daemon that admits the path of a
//! hook alone. Claude Code posts the input of such a hook itself, with the headers that its settings
//! file names, so no shim reads `api.json` for it, and its settings hold the credential across
//! restarts of the daemon. The door of the contract leaves the credential of such a hook to block
//! B12 (the module doc of `door.rs`), and does not know this key: the daemon holds it after the
//! door, as it holds the rules of its own paths there (`paths.rs`).
//!
//! # The file
//!
//! The key is kept in [`FILE`] in the home,
//! `{"key":"...","previous":"..."|null,"turned":"<time>","port":<port>}`: 32 bytes of the system's
//! randomness written as a token is, in 43 characters of base64url, the key that stood before the
//! last turn where one did, when the key was drawn, and the port that the daemon last gave with it
//! (below, The port of the hooks). It is written as
//! every secret of the home is (`home::write_own_file`): beside its place, readable by its owner
//! alone, synced and moved onto its place. It is drawn at the first ask and kept across starts,
//! unlike the token of `api.json`, which every start draws anew. The daemon is its one writer. A
//! file that does not read keeps no key: the start says why, and a hook of the type `http` is
//! refused until setup asks for a key again. Where the home went under the daemon, or another stands at
//! its path, no file is written there and none is removed (`listen/standing.rs`).
//!
//! # The path that gives it
//!
//! `POST /daemon/hook-key` takes the token of `api.json` alone, as `POST /daemon/stop` does
//! (`paths.rs`), and a body of JSON ([`Ask::of`]):
//!
//! - `{}` gives the key, drawn where none is held;
//! - `{"turn":true}` draws a new key, and keeps the one that stood as the previous key;
//! - `{"forget":true}` removes the file: the daemon holds no key, and a hook of the type `http` is
//!   refused until a key is drawn again. Setup forgets the key once no profile of the home sends
//!   its hooks in that form.
//!
//! It answers `200` with `{"key":"..."|null,"port":<port>}`, the port that the daemon listens on.
//! In the order of a route: a method other than `POST` is `405` with `Allow: POST`, a query
//! `400 bad_parameter`, a body of another form `400 bad_body`, and a key that the system gave no
//! randomness for, or a file that it did not write or remove, `500 internal`, and the key that was
//! held stands.
//!
//! # The port of the hooks
//!
//! A hook of the type `http` names the port in its URL, as the answer of the path gave it to setup,
//! and the file keeps the port of the last answer: a `{}` that the daemon answers on another port
//! writes it anew, as a turn does. A start binds that port first, then the port of the start before,
//! and then one drawn (`kept.rs`), so that a daemon that cannot bind the port of the hooks still
//! stays where the web UI and the telemetry of a running session found it. Where the system does not
//! let it bind the port of the hooks, each start says so ([`port_line`]): the hooks go on to that
//! port, to whatever listens there, until `hive setup claude --http --turn-key` writes them again
//! with the port that the daemon took.
//!
//! # What it admits
//!
//! `POST /hooks/<harness>` and nothing else. The door refuses the key as an unknown token,
//! `401 token_refused`, after the host and the origin of the request passed. The daemon then admits
//! the request where its method is `POST`, its path is that of a hook, and its one header
//! `Authorization` is `Bearer` and the key, compared in constant time ([`Keys::judge`]), or the
//! previous key within its grace. On every route, on every other path of the daemon's own and with
//! every other method the door's refusal stands. A request that the key admitted keeps its
//! connection, as one that passed the door with a credential.
//!
//! # The previous key
//!
//! A session of the harness that runs may hold the hooks that it read at its start, and so the key
//! that stood then. The previous key is taken while a session that started before the turn, or at
//! its moment, stands, neither ended nor lost, and for [`GRACE`] at most after the turn. After that
//! it is refused as any other key is, the refusals are counted, and the first is said.
//!
//! # A hook that the key admitted
//!
//! The hub answers it as a hook (`hub.rs`), with three differences. The daemon draws its stamp as
//! the request came whole, from its clock and its randomness, before it waits for the hub
//! (`listen.rs`, The serving), and a request that names a stamp or the
//! process of its harness in a header is refused `400 bad_parameter`: a holder of the key does not
//! choose the ids of its input, and the process of a harness comes from its start, which stays a
//! command. An input that does not read as an object of JSON, one over the bound of a hook, and one
//! that the ingest refuses as it would refuse it again are answered `200` with an empty body, which
//! the harness reads as success, and counted in the file of the counts of the shim
//! (`<home>/spool/<harness>.dropped`, `cli/hook`) under the reason that the shim gives such an
//! input ([`Keys::count`]): the same input gets the same answer again, and an error that the harness
//! shows at each call would help nobody. A wrong or missing key stays `401`: it is a fault of the
//! setup, which the person has to see.
//!
//! The launch of a session by Hive gives it hooks of its own at the points at which a rule can
//! answer, and they run beside those that setup wrote. A command that setup wrote stands down there
//! itself (`cli/hook/launched.rs`), and a hook of the type `http` cannot, since the harness posts it.
//! The hub knows the two inputs of one firing by the ids of the harness and keeps the one that comes
//! first (`twins.rs`). An input of the key without such a twin is kept, whoever started its session.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use hive_api::contract::door::{Token, headers};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::server::Answer;
use hive_core::time::{Duration, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::home::{make_own_folder, read_own, went, write_in_its_home};
use super::kept::Took;
use super::parts::Stands;
use crate::cli::hook::{Dropped, dropped, dropped_file};

/// The name of the file of the key in the home.
pub const FILE: &str = "hook-key.json";

/// The most that the previous key is taken after a turn, in milliseconds: seven days.
pub const GRACE: u64 = 7 * 24 * 60 * 60 * 1000;

/// The most bytes of the file that a start reads.
const FILE_MOST: usize = 4 * 1024;

/// What the file holds.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Held {
    key: Token,
    previous: Option<Token>,
    turned: Timestamp,
    /// The port that the daemon last gave with the key, which the hooks name.
    port: u16,
}

/// What a body of `POST /daemon/hook-key` asks (the module doc, The path that gives it).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    /// The key, drawn where none is held.
    Give,
    /// A new key, the one that stood kept as the previous key.
    Turn,
    /// No key: the file is removed.
    Forget,
}

impl Ask {
    /// What a body asks: an object of JSON with no field but `turn` and `forget`, each a boolean,
    /// at most one of them `true`. `None` for any other body.
    pub fn of(body: &[u8]) -> Option<Self> {
        let Ok(Value::Object(fields)) = serde_json::from_slice::<Value>(body) else {
            return None;
        };
        let mut ask = Self::Give;
        for (name, value) in &fields {
            let said = value.as_bool()?;
            match name.as_str() {
                "turn" if said => ask = Self::Turn,
                "forget" if said => ask = Self::Forget,
                "turn" | "forget" => {}
                _ => return None,
            }
        }
        let both = [("turn", true), ("forget", true)]
            .iter()
            .all(|(name, on)| fields.get(*name).and_then(Value::as_bool) == Some(*on));
        (!both).then_some(ask)
    }
}

/// How [`Keys::judge`] found the credential of a request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Judged {
    /// The key.
    Key,
    /// The previous key, within its grace.
    Previous,
    /// The previous key, after its grace: the door's refusal stands, and the daemon counts it
    /// ([`Keys::refuse_previous`]).
    PreviousAfterGrace,
    /// Neither: the door's refusal stands.
    Refused,
}

/// Why a key was not given.
#[derive(Debug)]
pub enum NotGiven {
    /// The system gave no randomness for a new key.
    NoRandomness,
    /// The file was not written or removed.
    File(io::Error),
}

/// The key of a daemon, its previous key, and the file that keeps them: one for a daemon, which
/// its hub and its socket share.
#[derive(Default)]
pub struct Keys {
    /// The home that holds the file, or `None` for a hub that keeps no file, as one of a test.
    home: Option<PathBuf>,
    /// The key that stands, held for a moment to read or to replace it, never through a write of the
    /// file, so that a judgement of a hook waits for no disk.
    held: Mutex<Option<Held>>,
    /// Held through an ask, with its write of the file, so that one ask follows the other.
    asking: Mutex<()>,
    /// The requests that brought the previous key after its grace.
    refused_previous: AtomicU64,
    /// Whether the home at the path is the daemon's still, which each change of a file there asks. A daemon that
    /// does not serve yet is asked for no key, and its home counts as standing.
    stands: OnceLock<Stands>,
}

impl Keys {
    /// Keys that hold no key and keep no file: a hook of the type `http` is refused until a key is
    /// given.
    pub fn none() -> Self {
        Self::default()
    }

    /// The keys of the home, as its file holds them, and the line that the start says where the
    /// file is there and does not read.
    pub fn load(home: &Path) -> (Self, Option<String>) {
        let path = home.join(FILE);
        let (held, line) = match read_own(&path, FILE_MOST) {
            Ok(bytes) => match serde_json::from_slice::<Held>(&bytes) {
                Ok(held) => (Some(held), None),
                Err(error) => (None, Some(unread(&path, &error.to_string()))),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => (None, None),
            Err(error) => (None, Some(unread(&path, &error.to_string()))),
        };
        let keys = Self {
            home: Some(home.to_path_buf()),
            held: Mutex::new(held),
            asking: Mutex::default(),
            refused_previous: AtomicU64::new(0),
            stands: OnceLock::new(),
        };
        (keys, line)
    }

    /// Changes a file of the home from now on only while `stands` says that the one at the path is the daemon's
    /// still. The first call holds.
    pub fn while_stands(&self, stands: Stands) {
        let _ = self.stands.set(stands);
    }

    /// Whether the home at the path is the daemon's still.
    fn home_stands(&self) -> bool {
        self.stands.get().is_none_or(|stands| stands())
    }

    fn held(&self) -> MutexGuard<'_, Option<Held>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether a key is held.
    pub fn holds(&self) -> bool {
        self.held().is_some()
    }

    /// The port that the hooks of the type `http` name, as the daemon last gave it with the key,
    /// where a key is held (the module doc, The port of the hooks).
    pub fn port(&self) -> Option<u16> {
        self.held().as_ref().map(|held| held.port)
    }

    /// Answers an ask at `at` by a daemon that listens on `port`, a new key drawn from `draw`
    /// where one is needed, and keeps the file: gives the key that stands then, or `None` after a
    /// forget. Where the file is not written, the key that was held stands.
    pub fn give(
        &self,
        ask: Ask,
        at: Timestamp,
        port: u16,
        draw: impl FnOnce() -> Option<[u8; 32]>,
    ) -> Result<Option<Token>, NotGiven> {
        let _asking = self.asking.lock().unwrap_or_else(PoisonError::into_inner);
        let standing = self.held().clone();
        let next = match (ask, standing.as_ref()) {
            (Ask::Give, Some(standing)) if standing.port == port => {
                return Ok(Some(standing.key.clone()));
            }
            // The hooks that setup writes from this answer name the port of the daemon now.
            (Ask::Give, Some(standing)) => Held {
                port,
                ..standing.clone()
            },
            (Ask::Forget, _) => {
                if let Some(home) = &self.home {
                    if !self.home_stands() {
                        return Err(NotGiven::File(went(home)));
                    }
                    forget(home).map_err(NotGiven::File)?;
                }
                *self.held() = None;
                return Ok(None);
            }
            (Ask::Give, None) | (Ask::Turn, None) => Held {
                key: Token::from_bytes(draw().ok_or(NotGiven::NoRandomness)?),
                previous: None,
                turned: at,
                port,
            },
            (Ask::Turn, Some(standing)) => Held {
                key: Token::from_bytes(draw().ok_or(NotGiven::NoRandomness)?),
                previous: Some(standing.key.clone()),
                turned: at,
                port,
            },
        };
        if let Some(home) = &self.home {
            let text = serde_json::to_vec(&next)
                .map_err(|error| NotGiven::File(io::Error::other(error)))?;
            write_in_its_home(home, FILE, &text, &|| self.home_stands()).map_err(NotGiven::File)?;
        }
        let key = next.key.clone();
        *self.held() = Some(next);
        Ok(Some(key))
    }

    /// Judges the credential among `headers` at `at`: the key, the previous key while
    /// `stands_before` says that a session that started before the turn stands and the grace has
    /// not run out, or neither (the module doc, What it admits). Each comparison is in constant
    /// time, and the previous key is compared where the key is not it.
    pub fn judge(
        &self,
        headers: &[(&str, &str)],
        at: Timestamp,
        stands_before: impl FnOnce(Timestamp) -> bool,
    ) -> Judged {
        let Some(given) = bearer(headers) else {
            return Judged::Refused;
        };
        let Some(held) = self.held().clone() else {
            return Judged::Refused;
        };
        if held.key.is(given) {
            return Judged::Key;
        }
        if !held
            .previous
            .as_ref()
            .is_some_and(|previous| previous.is(given))
        {
            return Judged::Refused;
        }
        let within = Duration::from_millis(GRACE)
            .ok()
            .and_then(|grace| held.turned.checked_add(grace))
            .is_some_and(|until| at < until);
        if within && stands_before(held.turned) {
            Judged::Previous
        } else {
            Judged::PreviousAfterGrace
        }
    }

    /// Counts a request that brought the previous key after its grace, and gives the line that
    /// the daemon says at the first.
    pub fn refuse_previous(&self) -> Option<String> {
        let refused = self.refused_previous.fetch_add(1, Ordering::Relaxed) + 1;
        (refused == 1).then(|| {
            "hive daemon: a hook brought the key of the hooks that stood before the last turn, after its grace: it is refused, as is every hook of a session that still sends it, until that session starts again with the settings that setup wrote".to_owned()
        })
    }

    /// The requests that brought the previous key after its grace.
    pub fn refused_previous(&self) -> u64 {
        self.refused_previous.load(Ordering::Relaxed)
    }

    /// The answer to a hook that the key admitted, from the answer of the hub (the module doc, A
    /// hook that the key admitted): `200` with an empty body, and a count, where the input was over
    /// the bound of a hook or the ingest refused it as it would refuse it again; else the answer as
    /// it is.
    pub fn answered(&self, answer: Answer, harness: &str) -> Answer {
        let code = serde_json::from_slice::<Problem>(&answer.body)
            .ok()
            .map(|problem| problem.error);
        let why = match (answer.status, code) {
            (413, _) => Dropped::TooLarge,
            (400, Some(ErrorCode::BadBody)) => Dropped::Refused,
            _ => return answer,
        };
        self.count(harness, why);
        gone_on()
    }

    /// Adds one to the count of `why` in the file of the counts of the inputs of `harness` that
    /// were dropped, as the shim counts them (the module doc of `cli/hook`, What it drops it
    /// counts). A harness whose name is no plain name of a file counts nothing, nor do keys that
    /// keep no file, nor a home that does not take the file or that is not the daemon's any more.
    pub fn count(&self, harness: &str, why: Dropped) {
        let Some(home) = &self.home else {
            return;
        };
        let plain = !harness.is_empty()
            && !harness.starts_with('.')
            && harness
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
        if !plain {
            return;
        }
        let mut counts = dropped(home, harness);
        if let Some(at) = Dropped::ALL.iter().position(|reason| *reason == why) {
            counts[at] = counts[at].saturating_add(1);
        }
        let text: String = Dropped::ALL
            .iter()
            .zip(counts)
            .filter(|(_, count)| *count > 0)
            .map(|(why, count)| format!("{} {count}\n", why.word()))
            .collect();
        let file = dropped_file(home, harness);
        let (Some(folder), Some(name)) = (file.parent(), file.file_name().and_then(OsStr::to_str))
        else {
            return;
        };
        let stands = || self.home_stands();
        if stands() && make_own_folder(home).is_ok() && make_own_folder(folder).is_ok() {
            let _ = write_in_its_home(folder, name, text.as_bytes(), &stands);
        }
    }
}

/// `200` with an empty body: the answer that a harness reads as success.
pub fn gone_on() -> Answer {
    Answer {
        status: 200,
        headers: headers(200, &[]),
        body: Vec::new(),
    }
}

/// The body of the answer to `POST /daemon/hook-key`: the key that stands, or `null`, and the port.
pub fn answer_body(key: Option<&Token>, port: u16) -> Vec<u8> {
    json!({ "key": key.map(Token::as_str), "port": port })
        .to_string()
        .into_bytes()
}

/// The one credential that `Authorization` names among `headers`: the request has that header
/// once, and its scheme is `Bearer` in any case, as the door reads it.
pub fn bearer<'a>(headers: &[(&'a str, &'a str)]) -> Option<&'a str> {
    let mut given = headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("authorization"))
        .map(|(_, value)| *value);
    let (Some(value), None) = (given.next(), given.next()) else {
        return None;
    };
    value
        .split_once(' ')
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token)
}

/// Whether the home holds a key: `hive daemon stop` and `uninstall` say so, since a profile of the
/// home may then send its hooks in the form `http`, which finds no daemon while it is down.
pub fn in_home(home: &Path) -> bool {
    home.join(FILE).is_file()
}

/// Removes the file of the key from the home. A file that is gone already is no error.
pub fn forget(home: &Path) -> io::Result<()> {
    match std::fs::remove_file(home.join(FILE)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// What a stop and an uninstall say where the home holds a key.
pub const DOWN_LINE: &str = "a profile of this home may send its hooks to the daemon in the form http, and nothing keeps them while the daemon is down: each such hook is lost, and on Windows each waits up to its timeout first. `hive setup claude --undo` takes such hooks out";

/// The line that a start says where the home holds a key and the start could not bind `hooks`, the
/// port that the hooks of the type `http` name (the module doc, The port of the hooks): they go on
/// to that port, to whatever listens there.
pub fn port_line(hooks: Option<u16>, took: Took) -> Option<String> {
    let hooks = hooks.filter(|port| *port != 0)?;
    if took == Took::Kept(hooks) {
        return None;
    }
    Some(format!(
        "hive daemon: the port {hooks} that the hooks of the form http of this home are sent to could not be bound; another program may hold it, and then it reads the input of every such hook and the key, and can answer them. Hive listens on {} now. Turn the key and write the hooks again: `hive setup claude --http --turn-key`",
        took.port()
    ))
}

/// The line that a start says where the file of the key does not read.
fn unread(path: &Path, why: &str) -> String {
    format!(
        "hive daemon: {} does not read, so no hook of the form http is admitted until setup asks for a key again: {why}",
        path.display()
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    use hive_api::contract::error::ErrorCode;
    use hive_api::contract::routes::ROUTES;
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::daemon::hub::testing::{Hubbed, code, hub_with};
    use crate::daemon::hub::{Given, Hub, Request};
    use crate::daemon::paths::{EXAMPLES, HOOKS};

    const LOOK: &str = "look at crates/hive/src/daemon/hook_key.rs";

    fn at(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(1_893_484_800_000 + millis).expect("a time")
    }

    fn bearing(token: &str) -> Vec<(&'static str, String)> {
        vec![("Authorization", format!("Bearer {token}"))]
    }

    /// A judgement of a hook waits for no ask under way, which may write the file of the key for as
    /// long as the disk takes: while an ask turns the key, the key that stood is judged at once.
    #[test]
    fn a_judgement_waits_for_no_ask_under_way() {
        let keys = Arc::new(Keys::none());
        let key = (keys.give(Ask::Give, at(0), 7878, || Some([1; 32])))
            .expect("the key is given")
            .expect("a key stands");
        let turned = keys.give(Ask::Turn, at(1), 7878, || {
            let (judging, key) = (Arc::clone(&keys), key.as_str().to_owned());
            let (tell, told) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tell.send(judged(&judging, &key, at(1), true));
            });
            let judged = told.recv_timeout(core::time::Duration::from_secs(30));
            assert_eq!(
                judged,
                Ok(Judged::Key),
                "judged while the ask is under way: {LOOK}"
            );
            Some([2; 32])
        });
        assert!(turned.is_ok_and(|turned| turned.is_some_and(|turned| turned != key)));
    }

    fn judged(keys: &Keys, token: &str, at: Timestamp, stands: bool) -> Judged {
        let headers = bearing(token);
        let headers: Vec<(&str, &str)> = headers
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        keys.judge(&headers, at, |_| stands)
    }

    #[test]
    fn a_body_asks_for_the_key_a_turn_or_its_end() {
        for (body, ask) in [
            ("{}", Some(Ask::Give)),
            (r#"{"turn":false}"#, Some(Ask::Give)),
            (r#"{"turn":true}"#, Some(Ask::Turn)),
            (r#"{"forget":true}"#, Some(Ask::Forget)),
            (r#"{"turn":true,"forget":false}"#, Some(Ask::Turn)),
            (r#"{"turn":true,"forget":true}"#, None),
            (r#"{"turn":"yes"}"#, None),
            (r#"{"other":true}"#, None),
            ("[]", None),
            ("", None),
        ] {
            assert_eq!(Ask::of(body.as_bytes()), ask, "{body}: {LOOK}");
        }
    }

    #[test]
    fn the_credential_is_read_from_one_header_of_the_scheme_bearer() {
        assert_eq!(bearer(&[("authorization", "bearer k")]), Some("k"));
        assert_eq!(bearer(&[("Authorization", "Basic k")]), None);
        assert_eq!(bearer(&[("Authorization", "Bearer")]), None);
        assert_eq!(
            bearer(&[("Authorization", "Bearer k"), ("authorization", "Bearer k")]),
            None,
            "two credentials are none: {LOOK}"
        );
        assert_eq!(bearer(&[]), None);
    }

    /// The key is drawn at the first ask and kept across starts in a file of its owner's alone; a
    /// turn keeps the key that stood as the previous key, and a forget removes the file.
    #[test]
    fn the_key_is_kept_across_starts_turned_and_forgotten() {
        let home = Home::new("hook-key").expect("a home of the test");
        let (keys, line) = Keys::load(home.folder());
        assert!(line.is_none() && !keys.holds(), "{LOOK}");
        let first = keys
            .give(Ask::Give, at(0), 4317, || Some([1; 32]))
            .expect("a key is given")
            .expect("a key stands");
        let again = keys
            .give(Ask::Give, at(1), 4317, || Some([2; 32]))
            .expect("the key is given again")
            .expect("a key stands");
        assert_eq!(first, again, "a second ask draws nothing: {LOOK}");
        assert_eq!(Keys::load(home.folder()).0.port(), Some(4317));
        let moved = keys
            .give(Ask::Give, at(1), 4318, || Some([2; 32]))
            .expect("the key is given on another port")
            .expect("a key stands");
        assert_eq!(moved, first, "an ask on another port draws nothing");
        let (loaded, line) = Keys::load(home.folder());
        assert!(line.is_none(), "{line:?}");
        assert_eq!(
            loaded.port(),
            Some(4318),
            "the file keeps the port of the last answer, which the hooks name: {LOOK}"
        );
        assert_eq!(
            judged(&loaded, first.as_str(), at(2), false),
            Judged::Key,
            "the next start holds the key that the file keeps: {LOOK}"
        );
        let turned = loaded
            .give(Ask::Turn, at(3), 4319, || Some([3; 32]))
            .expect("the key is turned")
            .expect("a key stands");
        assert_ne!(turned, first);
        let (reloaded, _) = Keys::load(home.folder());
        assert_eq!(reloaded.port(), Some(4319), "a turn keeps its port");
        assert_eq!(
            judged(&reloaded, turned.as_str(), at(4), false),
            Judged::Key
        );
        assert_eq!(
            judged(&reloaded, first.as_str(), at(4), true),
            Judged::Previous,
            "the file keeps the previous key and the time of the turn: {LOOK}"
        );
        assert!(matches!(
            reloaded.give(Ask::Turn, at(5), 4319, || None),
            Err(NotGiven::NoRandomness)
        ));
        assert_eq!(
            judged(&reloaded, turned.as_str(), at(6), false),
            Judged::Key,
            "a turn without randomness leaves the key that stood"
        );
        assert_eq!(
            reloaded
                .give(Ask::Forget, at(7), 4319, || None)
                .expect("forgotten"),
            None
        );
        assert!(!in_home(home.folder()) && !reloaded.holds(), "{LOOK}");
        assert_eq!(
            judged(&reloaded, turned.as_str(), at(8), false),
            Judged::Refused
        );
        std::fs::write(home.folder().join(FILE), "{").expect("a file that does not read");
        let (broken, line) = Keys::load(home.folder());
        assert!(
            !broken.holds() && line.is_some_and(|line| line.contains(FILE)),
            "a file that does not read keeps no key, and the start says why: {LOOK}"
        );
    }

    /// The previous key is taken while a session that started before the turn stands, within
    /// seven days, and refused after either; the refusals are counted and the first is said.
    #[test]
    fn the_previous_key_is_taken_within_its_grace_alone() {
        let keys = Keys::none();
        let old = keys
            .give(Ask::Give, at(0), 4317, || Some([1; 32]))
            .expect("given")
            .expect("a key");
        let new = keys
            .give(Ask::Turn, at(10), 4317, || Some([2; 32]))
            .expect("turned")
            .expect("a key");
        let week = i64::try_from(GRACE).expect("the grace fits");
        for (token, when, stands, expected) in [
            (new.as_str(), at(11), false, Judged::Key),
            (old.as_str(), at(11), true, Judged::Previous),
            (old.as_str(), at(10 + week - 1), true, Judged::Previous),
            (
                old.as_str(),
                at(10 + week),
                true,
                Judged::PreviousAfterGrace,
            ),
            (old.as_str(), at(11), false, Judged::PreviousAfterGrace),
            (
                "a-key-that-nobody-gave-0000000000000000000",
                at(11),
                true,
                Judged::Refused,
            ),
        ] {
            assert_eq!(
                judged(&keys, token, when, stands),
                expected,
                "{when}, a session before the turn standing: {stands}: {LOOK}"
            );
        }
        assert!(
            keys.refuse_previous().is_some(),
            "the first refusal is said"
        );
        assert!(keys.refuse_previous().is_none(), "and no later one");
        assert_eq!(keys.refused_previous(), 2);
    }

    /// What another daemon wrote into its own file.
    const OF_ANOTHER: &str = "the key of another daemon";

    /// The files of a home by their paths in it, with what each holds.
    fn files_of(home: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        let mut folders = vec![home.to_owned()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(&folder).expect("the folder lists") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                let held = fs::read(&path).expect("the file reads");
                let name = path.strip_prefix(home).expect("a path of the home");
                files.insert(name.to_owned(), held);
            }
        }
        files
    }

    /// Whether an ask at a later time was answered with a key or with none, and not refused for the file.
    fn answered(keys: &Keys, ask: Ask, port: u16) -> bool {
        let given = keys.give(ask, at(1), port, || Some([2; 32]));
        assert!(matches!(given, Ok(_) | Err(NotGiven::File(_))), "{LOOK}");
        given.is_ok()
    }

    /// The home goes at each look that a change of a file takes at it, and at some of them another stands at its
    /// path: no file is made or removed there, the key that was held stands, and what went keeps its files.
    #[test]
    fn no_file_of_a_home_that_went_is_written_or_removed() {
        type Act = fn(&Keys) -> bool;
        let acts: [(&str, Act, usize); 4] = [
            ("a turn", |keys| answered(keys, Ask::Turn, 4317), 2),
            ("another port", |keys| answered(keys, Ask::Give, 4318), 2),
            ("a forget", |keys| answered(keys, Ask::Forget, 4317), 1),
            (
                "a count",
                |keys| {
                    keys.count("claude-code", Dropped::Unread);
                    true
                },
                3,
            ),
        ];
        for (name, act, looks) in acts {
            for (stood, another) in (0..=looks).flat_map(|stood| [(stood, false), (stood, true)]) {
                let case =
                    format!("{name}, at look {stood} of {looks}, another: {another}: {LOOK}");
                let test = Home::new("hook-went").expect("a home of the test");
                let (home, away) = (test.folder().join("home"), test.folder().join("away"));
                fs::create_dir(&home).expect("the home of the daemon");
                let (keys, _) = Keys::load(&home);
                let key = (keys.give(Ask::Give, at(0), 4317, || Some([1; 32]))).expect("a key");
                let key = key.expect("the key is given");
                keys.count("claude-code", Dropped::Unread);
                let before = files_of(&home);
                assert_eq!(before.len(), 2, "the key and the count: {case}");
                let looked = Arc::new(AtomicUsize::new(0));
                let (seen, from, to) = (Arc::clone(&looked), home.clone(), away.clone());
                keys.while_stands(Arc::new(move || {
                    let look = seen.fetch_add(1, Ordering::SeqCst);
                    if look == stood {
                        fs::rename(&from, &to).expect("the home goes");
                        if another {
                            fs::create_dir(&from).expect("another home");
                            fs::write(from.join(FILE), OF_ANOTHER).expect("its file");
                        }
                    }
                    look < stood
                }));
                let acted = act(&keys);
                if stood == looks {
                    assert_eq!(looked.load(Ordering::SeqCst), looks, "{case}");
                    assert!(acted && files_of(&home) != before, "{case}");
                    continue;
                }
                assert!(looked.load(Ordering::SeqCst) > stood, "{case}");
                assert!(!acted || name == "a count", "{case}");
                let bearer = format!("Bearer {}", key.as_str());
                let judged = keys.judge(&[("Authorization", &bearer)], at(1), |_| false);
                assert_eq!(judged, Judged::Key, "the key that was held stands: {case}");
                assert_eq!(keys.port(), Some(4317), "{case}");
                if another {
                    let its_own = BTreeMap::from([(PathBuf::from(FILE), OF_ANOTHER.into())]);
                    assert_eq!(files_of(&home), its_own, "{case}");
                } else {
                    assert!(!home.exists(), "nothing is made at the path: {case}");
                }
                let mut left = files_of(&away);
                left.retain(|path, _| path.extension().is_none_or(|ending| ending != "new"));
                assert_eq!(left, before, "{case}");
            }
        }
    }

    #[test]
    fn a_dropped_input_is_counted_as_the_shim_counts_it() {
        let home = Home::new("hook-count").expect("a home of the test");
        let (keys, _) = Keys::load(home.folder());
        keys.count("claude-code", Dropped::Unread);
        keys.count("claude-code", Dropped::Unread);
        keys.count("claude-code", Dropped::TooLarge);
        keys.count("../elsewhere", Dropped::Unread);
        assert_eq!(
            dropped(home.folder(), "claude-code"),
            [1, 2, 0, 0, 0, 0],
            "{LOOK}"
        );
        Keys::none().count("claude-code", Dropped::Refused);
    }

    /// What the hub answers to an input that does not fit or that the ingest refuses as it would
    /// refuse it again is success to the harness, and counted; every other answer stands.
    #[test]
    fn an_input_that_the_hub_drops_is_answered_with_success_and_counted() {
        let home = Home::new("hook-answered").expect("a home of the test");
        let (keys, _) = Keys::load(home.folder());
        for (code, counted) in [
            (ErrorCode::BodyTooLarge, Some(0)),
            (ErrorCode::BadBody, Some(2)),
            (ErrorCode::BadParameter, None),
            (ErrorCode::TokenRefused, None),
            (ErrorCode::Internal, None),
            (ErrorCode::Busy, None),
        ] {
            let before = dropped(home.folder(), "claude-code");
            let refused = hive_api::server::refuse(code);
            let status = refused.status;
            let answer = keys.answered(refused, "claude-code");
            let after = dropped(home.folder(), "claude-code");
            match counted {
                Some(at) => {
                    assert_eq!(
                        (answer.status, answer.body.len()),
                        (200, 0),
                        "{code:?}: {LOOK}"
                    );
                    assert_eq!(after[at], before[at] + 1, "{code:?} is counted: {LOOK}");
                }
                None => {
                    assert_eq!(answer.status, status, "{code:?} stands: {LOOK}");
                    assert_eq!(after, before, "{code:?} is not counted");
                }
            }
        }
    }

    #[test]
    fn a_start_says_that_it_could_not_bind_the_port_of_the_hooks() {
        let line = port_line(Some(20_000), Took::Drawn(20_001));
        assert!(
            line.as_ref()
                .is_some_and(|line| line.contains("20000") && line.contains("20001")),
            "{line:?}: {LOOK}"
        );
        assert_eq!(port_line(Some(20_000), Took::Kept(20_000)), None);
        assert_eq!(port_line(None, Took::Drawn(20_001)), None);
        assert_eq!(port_line(Some(0), Took::Picked(20_001)), None);
    }

    /// A hub whose key of the hooks keeps its file in `home`, or no file.
    fn keyed(home: Option<&Path>) -> Hubbed {
        let keys = home.map(|home| Arc::new(Keys::load(home).0));
        hub_with(7, move |parts, token| {
            Hub::with(
                parts,
                Given {
                    token: Some(token),
                    hook_keys: keys,
                    ..Given::default()
                },
            )
        })
    }

    /// The key that `POST /daemon/hook-key` gives, with `body`.
    fn asked(hubbed: &mut Hubbed, bearer: &str, body: &str) -> (u16, Value) {
        let answer = hubbed.ask("POST", "/daemon/hook-key", bearer, &[], body.as_bytes());
        let value = serde_json::from_slice(&answer.body).unwrap_or(Value::Null);
        (answer.status, value)
    }

    fn start_of(session: &str) -> Vec<u8> {
        format!(
            r#"{{"hook_event_name":"SessionStart","session_id":"{session}","cwd":"/work/shop","source":"startup"}}"#
        )
        .into_bytes()
    }

    fn end_of(session: &str) -> Vec<u8> {
        format!(
            r#"{{"hook_event_name":"SessionEnd","session_id":"{session}","cwd":"/work/shop","reason":"other"}}"#
        )
        .into_bytes()
    }

    /// With the key, `POST /hooks/claude-code` passes. Every route of the contract, every path of
    /// the daemon's own but that one, and every method but `POST` on it are answered with the key
    /// as with a token that nobody gave: the door's refusal stands. A wrong key is `401`.
    #[test]
    fn the_key_admits_the_post_of_a_hook_alone() {
        let mut hubbed = keyed(None);
        let token = hubbed.token.clone();
        let (status, given) = asked(&mut hubbed, &token, "{}");
        assert_eq!(status, 200, "{given}");
        assert_eq!(given["port"], 4317);
        let key = format!("Bearer {}", given["key"].as_str().expect("a key"));
        let nobody = format!("Bearer {}", Token::from_bytes([99; 32]).as_str());
        let hook = format!("{HOOKS}claude-code");
        let answer = hubbed.ask("POST", &hook, &key, &[], &start_of("one"));
        assert_eq!(
            (answer.status, answer.body.as_slice()),
            (200, &b""[..]),
            "the key admits the post of a hook: {LOOK}"
        );
        let answer = hubbed.ask("POST", &hook, &nobody, &[], &start_of("two"));
        assert_eq!(
            (answer.status, code(&answer)),
            (401, Some(ErrorCode::TokenRefused)),
            "a wrong key is refused"
        );
        let mut asked: Vec<(String, String)> = ROUTES
            .iter()
            .map(|route| (route.method.name().to_owned(), route.example_path()))
            .collect();
        asked.extend(
            EXAMPLES
                .iter()
                .filter(|(method, path)| !(*method == "POST" && path.starts_with(HOOKS)))
                .map(|(method, path)| ((*method).to_owned(), (*path).to_owned())),
        );
        for method in ["GET", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", "BREW"] {
            asked.push((method.to_owned(), hook.clone()));
        }
        asked.push(("POST".to_owned(), format!("{HOOKS}another-harness")));
        let mut differ = Vec::new();
        for (method, path) in &asked {
            let body = start_of("three");
            let with_key = hubbed.ask(method, path, &key, &[], &body);
            let with_nobody = hubbed.ask(method, path, &nobody, &[], &body);
            let seen = |answer: &hive_api::server::Answer| (answer.status, code(answer));
            if path.ends_with("another-harness") {
                // A harness that no adapter reads: the key admits the path, and the hub finds no
                // adapter.
                assert_eq!(seen(&with_key), (404, Some(ErrorCode::NotFound)));
                continue;
            }
            if seen(&with_key) != seen(&with_nobody) {
                differ.push(format!(
                    "{method} {path}: {:?} with the key, {:?} with a token that nobody gave",
                    seen(&with_key),
                    seen(&with_nobody)
                ));
            }
        }
        assert!(
            differ.is_empty(),
            "the key admits nothing but the post of a hook, and these were answered otherwise: {differ:#?}: {LOOK}"
        );
        // The key is held after the door: a head that the door refuses for its host or its origin
        // is refused so with the key.
        let other_port = format!("127.0.0.1:{}", 4318);
        let own = "127.0.0.1:4317";
        let key_only = key.as_str();
        for (case, headers, refused) in [
            (
                "a Host of another name",
                vec![("Host", "rebound.test:4317")],
                ErrorCode::HostRefused,
            ),
            (
                "a Host of another port",
                vec![("Host", other_port.as_str())],
                ErrorCode::HostRefused,
            ),
            (
                "an Origin of another site",
                vec![("Host", own), ("Origin", "http://page.test")],
                ErrorCode::OriginRefused,
            ),
            (
                "a fetch from another site",
                vec![("Host", own), ("Sec-Fetch-Site", "cross-site")],
                ErrorCode::OriginRefused,
            ),
        ] {
            let mut headers = headers;
            headers.push(("Authorization", key_only));
            let body = start_of("four");
            let answer = hubbed.hub.handle(&Request {
                method: "POST",
                path: &hook,
                query: "",
                headers: &headers,
                body: &body,
            });
            assert_eq!(
                (answer.status, code(&answer)),
                (403, Some(refused)),
                "{case}: {LOOK}"
            );
        }
    }

    /// A hook that the key admitted names no stamp and no process of its harness; an input that
    /// does not read and one over the bound are answered with nothing, and counted.
    #[test]
    fn a_hook_of_the_key_names_no_ids_and_is_answered_where_its_input_does_not_read() {
        let home = Home::new("hook-key-hub").expect("a home of the test");
        let mut hubbed = keyed(Some(home.folder()));
        let token = hubbed.token.clone();
        let (_, given) = asked(&mut hubbed, &token, "{}");
        assert!(in_home(home.folder()), "the key is kept in the home");
        let key = format!("Bearer {}", given["key"].as_str().expect("a key"));
        let hook = format!("{HOOKS}claude-code");
        for header in [
            (
                "Hive-Stamp",
                "1893484800000.0123456789abcdef0123456789abcdef",
            ),
            ("Hive-Harness-Process", "4242"),
        ] {
            let answer = hubbed.ask("POST", &hook, &key, &[header], &start_of("one"));
            assert_eq!(
                (answer.status, code(&answer)),
                (400, Some(ErrorCode::BadParameter)),
                "{header:?}: {LOOK}"
            );
        }
        for body in [&b"not json"[..], b"[1]", b""] {
            let answer = hubbed.ask("POST", &hook, &key, &[], body);
            assert_eq!(
                (answer.status, answer.body.len()),
                (200, 0),
                "{body:?}: {LOOK}"
            );
        }
        let large = vec![b' '; crate::daemon::hub::HOOK_MOST + 1];
        let answer = hubbed.ask("POST", &hook, &key, &[], &large);
        assert_eq!((answer.status, answer.body.len()), (200, 0), "{LOOK}");
        assert_eq!(
            dropped(home.folder(), "claude-code"),
            [1, 3, 0, 0, 0, 0],
            "each is counted as the shim counts it: {LOOK}"
        );
        hubbed.ask("POST", &hook, &token, &[], b"not json");
        assert_eq!(
            dropped(home.folder(), "claude-code"),
            [1, 3, 0, 0, 0, 0],
            "a hook with the token of api.json is answered as before, and the daemon counts nothing of it"
        );
    }

    /// A turn keeps the previous key for a session begun before it, until that session ends.
    #[test]
    fn a_turn_keeps_the_previous_key_for_a_session_begun_before_it() {
        let mut hubbed = keyed(None);
        let token = hubbed.token.clone();
        let (_, given) = asked(&mut hubbed, &token, "{}");
        let old = format!("Bearer {}", given["key"].as_str().expect("a key"));
        let hook = format!("{HOOKS}claude-code");
        let answer = hubbed.ask("POST", &hook, &old, &[], &start_of("before"));
        assert_eq!(answer.status, 200);
        let (status, turned) = asked(&mut hubbed, &token, r#"{"turn":true}"#);
        assert_eq!(status, 200, "{turned}");
        let new = format!("Bearer {}", turned["key"].as_str().expect("a key"));
        assert_ne!(new, old);
        let answer = hubbed.ask("POST", &hook, &old, &[], &end_of("before"));
        assert_eq!(
            answer.status, 200,
            "the session begun before the turn still sends the previous key: {LOOK}"
        );
        let answer = hubbed.ask("POST", &hook, &old, &[], &start_of("after"));
        assert_eq!(
            (answer.status, code(&answer)),
            (401, Some(ErrorCode::TokenRefused)),
            "no session begun before the turn stands, and the previous key is refused: {LOOK}"
        );
        let answer = hubbed.ask("POST", &hook, &new, &[], &start_of("after"));
        assert_eq!(answer.status, 200);
        let (status, forgotten) = asked(&mut hubbed, &token, r#"{"forget":true}"#);
        assert_eq!((status, &forgotten["key"]), (200, &Value::Null));
        let answer = hubbed.ask("POST", &hook, &new, &[], &end_of("after"));
        assert_eq!(answer.status, 401, "a forgotten key admits nothing");
        let page = hubbed.page.clone();
        assert_eq!(
            asked(&mut hubbed, &page, "{}").0,
            403,
            "the key is given for the token of api.json alone"
        );
        assert_eq!(asked(&mut hubbed, &token, "[]").0, 400);
    }
}
