//! A look through the API: what every [`Kind::Look`](super::words::Kind::Look) command does
//! before its own work, and how it asks.
//!
//! The dispatcher of the command line (`cli::run_with`) opens the look before the command runs,
//! and gives it to the command in `Call::look`, so the steps below are the same for every look and
//! a command writes only its own asks:
//!
//! 1. It finds the daemon of the home through `api.json` ([`super::client::Client::find_started`]).
//!    One that says that it starts is waited for, up to ten seconds, and the look then says how far
//!    the start is (the module doc of [`super::client`], The wait). The home is `HIVE_HOME` where it is set, as a command line of a live play of the test kit has it
//!    (B06's note), and the person's own home otherwise.
//! 2. It asks `GET /v1/installation` first, whose type holds no closed list and no record of
//!    `hive-core`, and holds `api.major` and `api.revision` against its own (B05's note):
//!    - another major is [`Fault::Version`], code 5, before anything else is asked;
//!    - a later revision is said once on the standard error ([`Look::newer`]), and the command
//!      goes on: an answer that then does not read is [`Fault::Unread`] with the code 5, since
//!      the daemon is newer;
//!    - an earlier revision goes on, and a resource that the daemon does not serve is code 5.
//! 3. Where `--project` is given, it asks `GET /v1/projects` and turns the words into ids by the
//!    one rule of the cockpit and the command line, the cockpit's own ([`narrow::resolve`]). A
//!    word that names no project is code 2, as a word that names nothing (B11's D21).
//! 4. Each request of the command names `project=<ids>` last, on every route that takes it
//!    ([`Look::target`]), the live stream among them.
//!
//! A run that a command line names is named by its id or by its name ([`Look::run`]): a name is
//! the newest run that holds it, among the projects of the look, and a name that no run holds is
//! said by the command, which ends with 4. A session is named by its id, by the characters of it that the
//! surfaces show, or by the name of its run ([`named`]).
//!
//! An answer is read twice: as the type of its route, for the text, and as a JSON value, for
//! `--json`, which prints the answer as the daemon gave it, with every name that a later revision
//! added ([`Got`]). A connection that closed before its answer is a request that was not served,
//! and a read is asked once more (B05's note). A refused token, and an answer that does not carry
//! the proof of the key of `api.json`, are asked once more by the client where it reads `api.json`
//! again and the file names another port, token or key now: a daemon that started again since has
//! a new token and a new key, and may keep its port. An answer whose proof does not hold under the
//! file that was used, where the file read again is the same or does not read, or under the file
//! read again, comes from a server that is not the daemon of the home, and the look ends with 3. A
//! refused token whose answer carries the proof ends with 1, where the file read again is the same
//! or does not read, as where the daemon refuses the token of the file read again (the module doc
//! of [`super::client`], The proof).
//!
//! The command line reads no clock for a figure: a figure that runs to now runs to the `at` of the
//! answer. The one reading of a clock is the deadline of a request (the module doc of
//! [`super::client`], The wait).
//!
//! A command that is no look of the table finds the daemon itself. [`started`] is its one door: it
//! waits for a daemon that starts as the dispatcher does, before the command asks the person or sends
//! anything, and gives a client that waits for no start after that.
//!
//! A look that shows what the cockpit shows makes the cockpit's page of its answers ([`cockpit`]),
//! so that a figure, a name and a state read alike on both.

pub mod cockpit;
#[cfg(test)]
pub mod fake;
pub mod named;
#[cfg(test)]
pub mod starts;

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::query::ProjectSet;
use hive_api::contract::resource::Resource;
use hive_api::contract::routes::route;
use hive_api::contract::views::{ApiVersion, Installation, ProjectPage, ProjectView, RunPage};
use hive_api::contract::{MAJOR, REVISION};
use hive_core::id::RunId;
use hive_tui::narrow::{self, NotAProject};
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::client::{Api, Client, NoPort, NotTheDaemon, NothingListens, Silent, Starts, within};
use super::code::Code;
use super::out::text::printable;
use crate::daemon::home::NotOwn;
use crate::daemon::starting::{self, Step};

/// The first words of the message of a daemon that starts (`daemon/listen/front.rs`). It is said as it
/// is: the daemon refused nothing that would not pass in a moment.
const STARTS: &str = "Hive starts";

/// Why a look did not get its answer.
#[derive(Debug)]
pub enum Fault {
    /// No daemon of the home answers: no `api.json`, nothing at its port. Code 3.
    NoDaemon {
        /// The home, or an empty path where `api.json` was read and nothing listens at its port.
        home: PathBuf,
    },
    /// The server at the port of `api.json` is not the daemon of the home. Code 3.
    NotTheDaemon {
        /// The port.
        port: u16,
    },
    /// The lock of the home says that its daemon runs, and no port of its `api.json` took a
    /// connect within the wait of the request ([`NoPort`]), as where it is still starting.
    /// Code 3: no daemon answers.
    NoPort {
        /// The wait.
        wait: Duration,
    },
    /// The daemon of the home still starts, and wrote no `api.json` within the wait of a look
    /// ([`Starts`]). Code 3: no daemon answers.
    Starts {
        /// How far the start is.
        step: Step,
    },
    /// The `api.json` of the home is not the user's own. Code 1.
    NotOwn {
        /// The home.
        home: PathBuf,
        /// Why, in the words of `daemon/home.rs`.
        why: String,
    },
    /// The daemon refused: its status and its problem. The code is [`Code::of`] its error code.
    Refused {
        /// The status.
        status: u16,
        /// The problem.
        problem: Problem,
    },
    /// The daemon speaks another major version of the API. Code 5.
    Version {
        /// The version of the daemon.
        daemon: ApiVersion,
    },
    /// An answer that does not read as the type of its route. Code 5 where the daemon is of a
    /// later revision, else 1.
    Unread {
        /// The route, as `runs.list`.
        route: &'static str,
        /// Whether the daemon is of a later revision.
        newer: bool,
    },
    /// A word of `--project` that names no project. Code 2.
    NotAProject(String),
    /// The daemon took the request and gave no whole answer within the wait of the request
    /// ([`Silent`]). Code 1: starting the daemon is no help where its port is held.
    Silent {
        /// The port.
        port: u16,
        /// The wait.
        wait: Duration,
    },
    /// Any other failure of the connection. Code 1.
    Io(io::Error),
}

impl Fault {
    /// The code that the command ends with.
    pub fn code(&self) -> Code {
        match self {
            Self::NoDaemon { .. }
            | Self::NotTheDaemon { .. }
            | Self::NoPort { .. }
            | Self::Starts { .. } => Code::NoDaemon,
            Self::Refused { problem, .. } => Code::of(problem.error),
            Self::Version { .. } | Self::Unread { newer: true, .. } => Code::Version,
            Self::NotAProject(_) => Code::Words,
            Self::NotOwn { .. }
            | Self::Unread { newer: false, .. }
            | Self::Silent { .. }
            | Self::Io(_) => Code::Failed,
        }
    }

    /// The sentence that the command writes on the standard error, after `hive <command>: `. What
    /// came from outside the binary, a path, a word, a message of the daemon or of the system, is
    /// written printable.
    pub fn sentence(&self) -> String {
        match self {
            Self::NoDaemon { home } if home.as_os_str().is_empty() => {
                "No daemon answers at the port of the api.json of this home: start it with hive daemon start."
                    .to_owned()
            }
            Self::NoDaemon { home } => format!(
                "No daemon runs in the home {}: start it with hive daemon start.",
                printable(&home.display().to_string())
            ),
            Self::NotTheDaemon { port } => format!(
                "The server at 127.0.0.1:{port} is not the daemon of this home: its answer does not carry the proof of api.json."
            ),
            Self::NoPort { wait } => format!(
                "The daemon of this home runs, and opened no port within {}.",
                within(*wait)
            ),
            Self::Starts { step } => format!("{STARTS}: {step}. Ask again in a moment."),
            Self::NotOwn { home, why } => format!(
                "The api.json of {} is not this user's own: {}.",
                printable(&home.display().to_string()),
                printable(why)
            ),
            Self::Refused {
                status: 503,
                problem,
            } if problem.error == ErrorCode::Busy && problem.message.starts_with(STARTS) => {
                printable(&problem.message).into_owned()
            }
            Self::Refused { status, problem } => format!(
                "The daemon refused with {status} {}: {}",
                problem.error,
                printable(&problem.message)
            ),
            Self::Version { daemon } => format!(
                "The daemon speaks version {} of the API, and this build speaks version {MAJOR}: run the hive of the daemon's version.",
                daemon.major
            ),
            Self::Unread { route, newer: true } => format!(
                "The answer of {route} does not read: the daemon is of a later revision of the API than this build."
            ),
            Self::Unread {
                route,
                newer: false,
            } => format!("The answer of {route} does not read."),
            Self::NotAProject(word) => format!(
                "--project names \"{}\", which is no project of this home.",
                printable(word)
            ),
            Self::Silent { port, wait } => format!(
                "The daemon at 127.0.0.1:{port} did not answer within {}.",
                within(*wait)
            ),
            Self::Io(error) => format!(
                "The daemon could not be asked: {}.",
                printable(&error.to_string())
            ),
        }
    }
}

/// An answer, as its type and as the value that `--json` prints.
#[derive(Clone, Debug)]
pub struct Got<T> {
    /// The answer, as the type of its route.
    pub typed: T,
    /// The answer, as the daemon gave it.
    pub raw: Value,
}

/// A look: the daemon found, its installation read, and the projects resolved.
pub struct Look<'a> {
    api: &'a dyn Api,
    /// The installation, as `GET /v1/installation` gave it.
    pub installation: Got<Installation>,
    /// The projects of `--project`, resolved to ids, or `None` for every project.
    pub projects: Option<ProjectSet>,
    /// The projects as `GET /v1/projects` gave them, where `--project` was given.
    pub tree: Vec<ProjectView>,
}

impl<'a> Look<'a> {
    /// Opens a look on `api`: the installation first, then the projects of `words`, where given.
    pub fn open(api: &'a dyn Api, projects: Option<&str>) -> Result<Self, Fault> {
        let route = "installation.get";
        let raw = value_of(api, route, "/v1/installation", false)?;
        let major = raw
            .pointer("/api/major")
            .and_then(Value::as_u64)
            .and_then(|major| u32::try_from(major).ok());
        let revision = raw
            .pointer("/api/revision")
            .and_then(Value::as_u64)
            .and_then(|revision| u32::try_from(revision).ok())
            .unwrap_or(0);
        match major {
            Some(MAJOR) => {}
            Some(major) => {
                return Err(Fault::Version {
                    daemon: ApiVersion { major, revision },
                });
            }
            None => {
                return Err(Fault::Unread {
                    route,
                    newer: false,
                });
            }
        }
        let newer = revision > REVISION;
        let typed = serde_json::from_value::<Installation>(raw.clone())
            .map_err(|_| Fault::Unread { route, newer })?;
        let mut look = Self {
            api,
            installation: Got { typed, raw },
            projects: None,
            tree: Vec::new(),
        };
        if let Some(words) = projects {
            let page: Got<ProjectPage> = look.get("projects.list", "/v1/projects", &[])?;
            let set = narrow::resolve(words, &page.typed.items)
                .map_err(|NotAProject(word)| Fault::NotAProject(word))?;
            look.tree = page.typed.items;
            look.projects = (!set.0.is_empty()).then_some(set);
        }
        Ok(look)
    }

    /// The sentence to say once on the standard error where the daemon is of a later revision of
    /// the API than this build, or `None`.
    pub fn newer(&self) -> Option<String> {
        let ApiVersion { major, revision } = self.installation.typed.api;
        (revision > REVISION).then(|| {
            format!(
                "The daemon speaks revision {major}.{revision} of the API, and this build {MAJOR}.{REVISION}: what the later revision adds is not shown."
            )
        })
    }

    /// Asks the route `route` at `path` with `params`, `project=<ids>` added last where the route
    /// takes it ([`Look::target`]), and reads the answer as `T`.
    pub fn get<T: DeserializeOwned>(
        &self,
        route: &'static str,
        path: &str,
        params: &[(&str, String)],
    ) -> Result<Got<T>, Fault> {
        let raw = self.ask(route, &self.target(route, path, params))?;
        let typed = serde_json::from_value::<T>(raw.clone()).map_err(|_| Fault::Unread {
            route,
            newer: self.is_newer(),
        })?;
        Ok(Got { typed, raw })
    }

    /// The run that `word` names: the run of that id, or else the newest run that holds that name
    /// among the projects of the look (`runs.list?name=<word>`), since one run of a project at most
    /// holds a name; or `None` where no run holds it. A word that is no name of a run is refused by
    /// the daemon, with the code 2.
    pub fn run(&self, word: &str) -> Result<Option<RunId>, Fault> {
        if let Ok(run) = word.parse::<RunId>() {
            return Ok(Some(run));
        }
        let named: Got<RunPage> = self.get(
            "runs.list",
            "/v1/runs",
            &[("name", word.to_owned()), ("limit", "1".to_owned())],
        )?;
        Ok(named.typed.items.first().map(|view| view.run.id))
    }

    /// The target of the route `route` at `path` with `params`, and `project=<ids>` last where the
    /// route takes it: each name and value written as a query writes it. A request that the client
    /// does not ask, as the live stream, is made to it.
    pub fn target(&self, route: &str, path: &str, params: &[(&str, String)]) -> String {
        let mut pairs: Vec<(&str, &str)> = params
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        let project = self.projects.as_ref().and_then(narrow::query);
        if let Some(project) = &project
            && takes_project(route)
        {
            pairs.push(("project", project));
        }
        let mut target = path.to_owned();
        for (at, (name, value)) in pairs.iter().enumerate() {
            target.push(if at == 0 { '?' } else { '&' });
            target.push_str(&encoded(name));
            target.push('=');
            target.push_str(&encoded(value));
        }
        target
    }

    /// Asks `target`, a path of the route `route` with its query written already, and gives the
    /// body of its answer as a JSON value: the way of the cockpit's loader, which writes its own
    /// targets ([`cockpit`]).
    pub fn ask(&self, route: &'static str, target: &str) -> Result<Value, Fault> {
        value_of(self.api, route, target, self.is_newer())
    }

    /// Whether the daemon serves `resource`, as its installation says: a route of a resource that
    /// it does not serve yet is answered `501 not_built`.
    pub fn serves(&self, resource: Resource) -> bool {
        self.installation.typed.serves.contains(&resource)
    }

    /// Whether the daemon is of a later revision of the API than this build.
    pub fn is_newer(&self) -> bool {
        self.installation.typed.api.revision > REVISION
    }
}

/// Whether the route of `id` takes the parameter `project`.
fn takes_project(id: &str) -> bool {
    route(id).is_some_and(|route| {
        route
            .query
            .params
            .iter()
            .any(|param| param.name == "project")
    })
}

/// A name or a value of a query, with every byte but a letter, a digit, `-`, `.`, `_`, `~` and
/// `,` written as `%XX`. The comma stays, since it parts the values of a list.
fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b',') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Asks `target` and gives the body of a success as a JSON value, asking once more where the
/// connection closed before its answer.
fn value_of(api: &dyn Api, route: &'static str, target: &str, newer: bool) -> Result<Value, Fault> {
    let answered = match api.get(target) {
        Err(error) if closed_early(&error) => api.get(target),
        answered => answered,
    }
    .map_err(|error| asked(&error))?;
    if answered.status != 200 {
        return Err(match serde_json::from_slice::<Problem>(&answered.body) {
            Ok(problem) => Fault::Refused {
                status: answered.status,
                problem,
            },
            Err(_) => Fault::Unread { route, newer },
        });
    }
    serde_json::from_slice(&answered.body).map_err(|_| Fault::Unread { route, newer })
}

/// Whether `error` says that the connection closed before its answer: the request was not served,
/// and may be asked again.
fn closed_early(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::UnexpectedEof
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
    )
}

/// The fault of a request that got no answer.
fn asked(error: &io::Error) -> Fault {
    if let Some(NotTheDaemon { port }) = NotTheDaemon::of(error) {
        return Fault::NotTheDaemon { port };
    }
    if let Some(Silent { port, wait }) = Silent::of(error) {
        return Fault::Silent { port, wait };
    }
    if let Some(NoPort { wait }) = NoPort::of(error) {
        return Fault::NoPort { wait };
    }
    if NothingListens::of(error).is_some() {
        return Fault::NoDaemon {
            home: PathBuf::new(),
        };
    }
    Fault::Io(io::Error::new(error.kind(), error.to_string()))
}

/// The daemon of `home` for a command that finds it itself, once it serves: one that says that it starts is
/// waited for as a look waits for it, up to ten seconds in all (the module doc of [`super::client`], The
/// wait). It sends nothing but the question whether the start is over, and that only while one goes on.
/// The client waits for no start after it ([`Client::waits_no_more`]), so a command asks the person behind
/// this door, and what they said is not held back until a daemon has started.
///
/// # Errors
///
/// The fault of a look: how far the start is, where it goes on, and that no daemon runs, where none does or
/// the one that started ended.
pub fn started(home: &Path) -> Result<Client, Fault> {
    let find = |found_by: fn(&Path) -> io::Result<Client>| {
        found_by(home).map_err(|error| found(home, &error))
    };
    let mut client = find(Client::find_started)?;
    if starting::word(home).is_some() {
        // The front of a daemon that starts answers every request that it does.
        value_of(&client, "installation.get", "/v1/installation", false)
            .map_err(|fault| of_a_start(fault, home))?;
        // The file that was read first may be that of the daemon before, at another port.
        client = find(Client::find)?;
    }
    Ok(client.waits_no_more())
}

/// `fault`, of the daemon of `home`. One that opened no port starts where its word says so: an `api.json` that
/// an earlier daemon left names a port that this one does not hold yet.
fn of_a_start(fault: Fault, home: &Path) -> Fault {
    match (fault, starting::word(home)) {
        (Fault::NoPort { .. }, Some(word)) => Fault::Starts { step: word.step },
        (fault, _) => fault,
    }
}

/// The fault of a home whose daemon could not be found, from the error of reading its `api.json`:
/// a file that is not there is no daemon, and a file that is not the user's own names none of
/// theirs.
pub fn found(home: &Path, error: &io::Error) -> Fault {
    if let Some(why) = NotOwn::of(error) {
        return Fault::NotOwn {
            home: home.to_owned(),
            why: why.to_string(),
        };
    }
    if let Some(Starts { step }) = Starts::of(error) {
        return Fault::Starts { step };
    }
    if error.kind() == io::ErrorKind::NotFound {
        return Fault::NoDaemon {
            home: home.to_owned(),
        };
    }
    Fault::Io(io::Error::new(error.kind(), error.to_string()))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;

    use hive_api::contract::views::RunPage;
    use serde_json::json;

    use super::*;
    use crate::cli::client::Answered;

    const NODE: &str = "019af463-8f9b-7001-8203-040506070809";
    const PERSON: &str = "019af463-8f9b-7002-8203-040506070809";
    const MEDIA: &str = "019af463-8f9b-7003-8203-040506070809";
    const CLIPS: &str = "019af463-8f9b-7004-8203-040506070809";

    /// A daemon of a test: it answers each request with the next answer given, and records what
    /// was asked.
    struct Daemon {
        answers: RefCell<VecDeque<io::Result<Answered>>>,
        asked: RefCell<Vec<String>>,
    }

    impl Daemon {
        fn new(answers: Vec<io::Result<Answered>>) -> Self {
            Self {
                answers: RefCell::new(answers.into()),
                asked: RefCell::new(Vec::new()),
            }
        }

        fn asked(&self) -> Vec<String> {
            self.asked.borrow().clone()
        }
    }

    impl Api for Daemon {
        fn get(&self, target: &str) -> io::Result<Answered> {
            self.asked.borrow_mut().push(target.to_owned());
            self.answers
                .borrow_mut()
                .pop_front()
                .unwrap_or_else(|| Err(io::Error::other("the test gave no more answers")))
        }
    }

    fn ok(value: &Value) -> io::Result<Answered> {
        Ok(Answered {
            status: 200,
            body: value.to_string().into_bytes(),
        })
    }

    fn installation(major: u32, revision: u32) -> Value {
        json!({
            "api": {"major": major, "revision": revision},
            "build": "0.1.0",
            "node": NODE,
            "person": PERSON,
            "zone": "UTC",
            "serves": ["installation", "projects", "runs"],
            "reserved": [],
        })
    }

    fn page(items: Value) -> Value {
        json!({
            "cursor": "store.1",
            "at": "2030-01-07T08:00:00.000Z",
            "narrowed": null,
            "items": items,
            "next": null,
        })
    }

    fn projects() -> Value {
        page(json!([
            {"project": {"id": MEDIA, "name": "media", "parent": null, "sealed": false}, "path": "media"},
            {"project": {"id": CLIPS, "name": "clips", "parent": MEDIA, "sealed": false}, "path": "media/clips"},
        ]))
    }

    #[test]
    fn look_reads_the_installation_first() {
        let daemon = Daemon::new(vec![
            ok(&installation(MAJOR, REVISION)),
            ok(&projects()),
            ok(&page(json!([]))),
        ]);
        let look = Look::open(&daemon, Some("media/clips")).expect("the look opens");
        let _: Got<RunPage> = look
            .get("runs.list", "/v1/runs", &[("ended", "false".to_owned())])
            .expect("the runs read");
        assert_eq!(
            daemon.asked(),
            [
                "/v1/installation".to_owned(),
                "/v1/projects".to_owned(),
                format!("/v1/runs?ended=false&project={CLIPS}"),
            ],
            "the installation first, then the projects, and project=<ids> last on a route that takes it"
        );
        assert_eq!(look.newer(), None);
    }

    #[test]
    fn a_run_given_by_its_id_asks_nothing_and_a_target_names_the_projects_last() {
        let daemon = Daemon::new(vec![ok(&installation(MAJOR, REVISION)), ok(&projects())]);
        let look = Look::open(&daemon, Some("media")).expect("the look opens");
        let run: RunId = NODE.parse().expect("an id reads as the id of a run");
        assert_eq!(look.run(NODE).expect("an id names its run"), Some(run));
        assert_eq!(
            daemon.asked().len(),
            2,
            "an id is no name, and asks nothing"
        );
        assert_eq!(
            look.target(
                "events.live",
                "/v1/events/live",
                &[("kind", "turn started".to_owned())]
            ),
            format!("/v1/events/live?kind=turn%20started&project={MEDIA}"),
            "the stream is narrowed as every route that takes projects"
        );
        assert_eq!(
            look.target("runs.tree", "/v1/runs/x/tree", &[]),
            "/v1/runs/x/tree",
            "a route that takes no projects is not narrowed"
        );
    }

    #[test]
    fn another_major_ends_with_5_before_anything_else_is_asked() {
        // An installation of a later major may read in no other way: only its version is read.
        let daemon = Daemon::new(vec![ok(
            &json!({"api": {"major": MAJOR + 1, "revision": 0}}),
        )]);
        let fault = Look::open(&daemon, Some("media"))
            .err()
            .expect("another major is no look");
        assert!(matches!(fault, Fault::Version { .. }), "{fault:?}");
        assert_eq!(fault.code(), Code::Version);
        assert_eq!(
            daemon.asked(),
            ["/v1/installation"],
            "nothing else is asked"
        );
        assert!(
            fault.sentence().contains(&format!("version {}", MAJOR + 1)),
            "{}",
            fault.sentence()
        );
    }

    #[test]
    fn a_daemon_that_starts_is_said_to_start_and_not_to_refuse() {
        let step = Step::Reads { read: 40, of: 1800 };
        // As the front of a start words it (`daemon/listen/front.rs`).
        let says = format!("Hive starts: {step}. Ask again in a moment.");
        let busy = |message: &str| Answered {
            status: 503,
            body: json!({"error": "busy", "message": message, "parameter": null, "cursor": null})
                .to_string()
                .into_bytes(),
        };
        let fault = |answered| {
            Look::open(&Daemon::new(vec![Ok(answered)]), None)
                .err()
                .expect("a busy daemon is no look")
        };
        let starts = fault(busy(&says));
        assert_eq!(
            (starts.sentence(), starts.code()),
            (says.clone(), Code::Failed)
        );
        let refuses = fault(busy("Too many streams."));
        assert_eq!(
            refuses.sentence(),
            "The daemon refused with 503 busy: Too many streams."
        );
        // No `api.json` came within the wait.
        let error = io::Error::new(io::ErrorKind::NotFound, Starts { step });
        let none = found(Path::new("home"), &error);
        assert_eq!((none.sentence(), none.code()), (says, Code::NoDaemon));
    }

    #[test]
    fn a_later_revision_is_said_once_and_the_command_goes_on() {
        let mut newer = installation(MAJOR, REVISION + 1);
        newer["added_later"] = json!(true);
        let mut runs = page(json!([]));
        runs["added_later"] = json!(1);
        let daemon = Daemon::new(vec![ok(&newer), ok(&runs), ok(&json!({"items": 7}))]);
        let look = Look::open(&daemon, None).expect("a later revision goes on");
        assert!(
            look.newer()
                .is_some_and(|said| said.contains(&format!("{MAJOR}.{}", REVISION + 1))),
            "{:?}",
            look.newer()
        );
        let got: Got<RunPage> = look
            .get("runs.list", "/v1/runs", &[])
            .expect("an answer with a name of a later revision reads");
        assert_eq!(
            got.raw["added_later"],
            json!(1),
            "--json prints it as it came"
        );
        let fault = look
            .get::<RunPage>("runs.list", "/v1/runs", &[])
            .expect_err("an answer that does not read");
        assert!(
            matches!(
                fault,
                Fault::Unread {
                    route: "runs.list",
                    newer: true
                }
            ),
            "{fault:?}"
        );
        assert_eq!(
            fault.code(),
            Code::Version,
            "the daemon is newer than this build"
        );
    }

    #[test]
    fn an_answer_that_does_not_read_from_a_daemon_of_this_revision_ends_with_1() {
        let daemon = Daemon::new(vec![ok(&installation(MAJOR, REVISION)), ok(&json!([]))]);
        let look = Look::open(&daemon, None).expect("the look opens");
        let fault = look
            .get::<RunPage>("runs.list", "/v1/runs", &[])
            .expect_err("an answer that does not read");
        assert_eq!(fault.code(), Code::Failed, "{fault:?}");
    }

    #[test]
    fn a_project_that_is_no_project_ends_with_2() {
        let daemon = Daemon::new(vec![ok(&installation(MAJOR, REVISION)), ok(&projects())]);
        let fault = Look::open(&daemon, Some("media, books\u{1b}[2J"))
            .err()
            .expect("books is no project");
        assert_eq!(fault.code(), Code::Words);
        assert!(
            !fault.sentence().contains('\u{1b}'),
            "the word is said printable: {}",
            fault.sentence()
        );
        let daemon = Daemon::new(vec![ok(&installation(MAJOR, REVISION)), ok(&projects())]);
        let look = Look::open(&daemon, Some(&format!("media,{CLIPS},"))).expect("paths and ids");
        assert_eq!(
            look.projects.map(|set| set.0.len()),
            Some(2),
            "a path and an id each name one project, and an empty word is passed over"
        );
    }

    #[test]
    fn a_read_is_asked_again_once_when_the_connection_closed_before_its_answer() {
        let closed = || {
            Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the connection closed before its answer",
            ))
        };
        let daemon = Daemon::new(vec![
            closed(),
            ok(&installation(MAJOR, REVISION)),
            closed(),
            ok(&page(json!([]))),
            closed(),
            closed(),
        ]);
        let look = Look::open(&daemon, None).expect("the second ask is answered");
        let _: Got<RunPage> = look
            .get("runs.list", "/v1/runs", &[])
            .expect("the second ask is answered");
        let fault = look
            .get::<RunPage>("runs.list", "/v1/runs", &[])
            .expect_err("a read is asked again once, and no more");
        assert_eq!(fault.code(), Code::Failed, "{fault:?}");
        assert_eq!(daemon.asked().len(), 6, "two asks for each read");
    }

    #[test]
    fn a_daemon_that_runs_and_opened_no_port_ends_with_3_and_says_so() {
        let wait = Duration::from_secs(10);
        let daemon = Daemon::new(vec![Err(io::Error::new(
            io::ErrorKind::TimedOut,
            NoPort { wait },
        ))]);
        let fault = Look::open(&daemon, None)
            .err()
            .expect("no port took a connect");
        assert_eq!(fault.code(), Code::NoDaemon, "{fault:?}");
        assert_eq!(
            fault.sentence(),
            "The daemon of this home runs, and opened no port within 10 s."
        );
    }

    /// `hive daemon` alone serves in the window in which it is typed and ends with it, so a sentence that
    /// names it names the word after it too.
    #[test]
    fn no_sentence_names_the_daemon_that_ends_with_its_window_as_the_way_to_start_one() {
        let wait = Duration::from_secs(10);
        let home = || PathBuf::from("home");
        let none = [PathBuf::new(), home()].map(|home| Fault::NoDaemon { home }.sentence());
        for said in &none {
            assert!(
                said.starts_with("No daemon ")
                    && said.ends_with(": start it with hive daemon start."),
                "{said}"
            );
        }
        let others = [
            Fault::NotTheDaemon { port: 9 },
            Fault::NoPort { wait },
            Fault::Starts { step: Step::Opens },
            Fault::NotOwn {
                home: home(),
                why: "others may write it".to_owned(),
            },
            Fault::Refused {
                status: 500,
                problem: serde_json::from_value(json!({
                    "error": "internal", "message": "said by the test", "parameter": null, "cursor": null,
                }))
                .expect("a problem"),
            },
            Fault::Version {
                daemon: ApiVersion {
                    major: MAJOR + 1,
                    revision: 0,
                },
            },
            Fault::Unread {
                route: "runs.list",
                newer: true,
            },
            Fault::Unread {
                route: "runs.list",
                newer: false,
            },
            Fault::NotAProject("media".to_owned()),
            Fault::Silent { port: 9, wait },
            Fault::Io(io::Error::other("the pipe broke")),
        ];
        for said in none.into_iter().chain(others.iter().map(Fault::sentence)) {
            for after in said.split(" hive daemon").skip(1) {
                let word = after.split_whitespace().next().unwrap_or_default();
                assert!(
                    ["start", "restart"].contains(&word.trim_end_matches('.')),
                    "{said}"
                );
            }
        }
    }

    #[test]
    fn a_refusal_has_the_code_of_its_error_and_says_its_message_printable() {
        let daemon = Daemon::new(vec![
            ok(&installation(MAJOR, REVISION)),
            Ok(Answered {
                status: 404,
                body: json!({"error": "not_found", "message": "No run\u{1b}[2J has this id.", "parameter": null, "cursor": null})
                    .to_string()
                    .into_bytes(),
            }),
        ]);
        let look = Look::open(&daemon, None).expect("the look opens");
        let fault = look
            .get::<RunPage>("runs.get", "/v1/runs/x", &[])
            .expect_err("refused");
        assert_eq!(fault.code(), Code::NotThere);
        assert!(!fault.sentence().contains('\u{1b}'), "{}", fault.sentence());
    }

    #[test]
    fn a_query_writes_what_is_no_plain_word_as_its_escape() {
        assert_eq!(encoded("tier,day"), "tier,day");
        assert_eq!(encoded("a b&c=d/é"), "a%20b%26c%3Dd%2F%C3%A9");
    }
}
