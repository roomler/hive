//! The list of background sessions of Claude Code as JSON: which sessions the harness's supervisor
//! holds, which of them wait, and for what (block B13).
//!
//! `claude agents --json` prints the sessions that are live, and the background sessions that work
//! or wait even where their process has ended, as one array. A session that the person stops
//! leaves it; `--all`, which the daemon does not ask for, keeps such a session with its state and
//! without `pid` and `status`. Each entry names its folder (`cwd`),
//! its `kind`, `interactive` or `background`, and its start (`startedAt`, in milliseconds of Unix
//! time), and, where they are set, the full id of its session (`sessionId`), its short id (`id`),
//! its state (`state`), its process (`pid`), what that process does (`status`) and what it waits
//! for (`waitingFor`). The files of the supervisor are no stable surface, so they are never read.
//!
//! The list writes no event. It answers two questions of the daemon:
//!
//! - **Is a session held?** The supervisor stops the process of a background session that has
//!   finished its turn and waited unattached for about an hour, and the session goes on when the
//!   person attaches or replies. Its process is gone, and it has not ended: the watch of processes
//!   asks [`Listing::holds`] before it writes the end `lost`.
//! - **What does a session wait for?** [`Entry::waiting_for`], which the daemon shows beside the
//!   state that the events give, and which names what no hook says: a request of the sandbox, a
//!   request of a worker, and a dialog that is open.
//!
//! A reader never panics, whatever the bytes: [`read`] is what the nightly fuzzing lane of block
//! B23 runs. A word that the reader does not know is kept as [`State::Other`], [`Status::Other`]
//! or [`WaitingFor::Other`], and an entry that does not read is counted and passed over.
//!
//! An entry reads where it is an object and each field that the reader takes holds what it should:
//! text for `sessionId`, `kind`, `state`, `status` and `waitingFor`, a whole number for
//! `startedAt`, and a whole number that names a process for `pid`. A field that is missing or
//! `null` is not set. A field of another type is a shape that the reader does not know, so the
//! entry is not guessed at: it is counted in [`Listing::unread`]. The folder and the short id are
//! never read, so the list keeps no place of the machine.

use hive_core::id::ExternalId;
use serde_json::{Map, Value};

/// What the harness lists.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Listing {
    /// The entries that read, in their order.
    pub entries: Vec<Entry>,
    /// The entries that did not read.
    pub unread: u64,
}

impl Listing {
    /// Whether the supervisor holds the session of this id of the harness, in any state but
    /// `stopped` and `failed`. It answers only on the list of `claude agents --json` without
    /// `--all`, which the daemon reads and which leaves a session that the person stopped: in
    /// `--all` such a session keeps the state it had, `done` among them, without `pid` and
    /// `status`, and would read as held (decision D22 of block B13). The command of the daemon
    /// never asks for `--all`.
    pub fn holds(&self, session: &ExternalId) -> bool {
        self.entries.iter().any(|entry| {
            entry.session.as_ref() == Some(session)
                && !matches!(entry.state, Some(State::Stopped | State::Failed))
        })
    }
}

/// One session of the list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    /// `sessionId`: the harness's id of the session, where it is set.
    pub session: Option<ExternalId>,
    /// Whether `kind` is `background`.
    pub background: bool,
    /// `startedAt`, in milliseconds of Unix time.
    pub started_ms: Option<i64>,
    /// `state`, of a background session.
    pub state: Option<State>,
    /// `pid`, while the process lives.
    pub pid: Option<u32>,
    /// `status`, while the process lives.
    pub status: Option<Status>,
    /// `waitingFor`, where `status` is `waiting`.
    pub waiting_for: Option<WaitingFor>,
}

/// `state`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum State {
    /// `working`.
    Working,
    /// `blocked`: it waits for the person.
    Blocked,
    /// `done`: its turn finished and it waits for the next prompt.
    Done,
    /// `failed`.
    Failed,
    /// `stopped`.
    Stopped,
    /// A word that the reader does not know.
    Other(String),
}

impl State {
    /// The state of a word of the list.
    pub fn of(word: &str) -> Self {
        match word {
            "working" => Self::Working,
            "blocked" => Self::Blocked,
            "done" => Self::Done,
            "failed" => Self::Failed,
            "stopped" => Self::Stopped,
            other => Self::Other(other.to_owned()),
        }
    }
}

/// `status`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Status {
    /// `busy`.
    Busy,
    /// `waiting`.
    Waiting,
    /// `idle`.
    Idle,
    /// A word that the reader does not know.
    Other(String),
}

impl Status {
    /// The status of a word of the list.
    pub fn of(word: &str) -> Self {
        match word {
            "busy" => Self::Busy,
            "waiting" => Self::Waiting,
            "idle" => Self::Idle,
            other => Self::Other(other.to_owned()),
        }
    }
}

/// `waitingFor`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum WaitingFor {
    /// `permission prompt`.
    Permission,
    /// `input needed`: a question of the agent or of a server of tools.
    Input,
    /// `sandbox request`.
    Sandbox,
    /// `worker request`.
    Worker,
    /// `dialog open`.
    Dialog,
    /// A phrase that the reader does not know.
    Other(String),
}

impl WaitingFor {
    /// What a session waits for, from a phrase of the list.
    pub fn of(phrase: &str) -> Self {
        match phrase {
            "permission prompt" => Self::Permission,
            "input needed" => Self::Input,
            "sandbox request" => Self::Sandbox,
            "worker request" => Self::Worker,
            "dialog open" => Self::Dialog,
            other => Self::Other(other.to_owned()),
        }
    }
}

/// Why the output is no list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotAList {
    /// It is no JSON array.
    NotAnArray,
}

/// Reads the output of `claude agents --json`. It never panics.
pub fn read(bytes: &[u8]) -> Result<Listing, NotAList> {
    let Ok(Value::Array(items)) = serde_json::from_slice::<Value>(bytes) else {
        return Err(NotAList::NotAnArray);
    };
    let mut listing = Listing::default();
    for item in &items {
        match item.as_object().and_then(entry) {
            Some(entry) => listing.entries.push(entry),
            None => listing.unread = listing.unread.saturating_add(1),
        }
    }
    Ok(listing)
}

/// One entry, or `None` where a field that the reader takes holds what it should not.
fn entry(fields: &Map<String, Value>) -> Option<Entry> {
    let text = |name: &str| match fields.get(name) {
        None | Some(Value::Null) => Some(None),
        Some(Value::String(text)) => Some(Some(text.as_str())),
        Some(_) => None,
    };
    let whole = |name: &str| match fields.get(name) {
        None | Some(Value::Null) => Some(None),
        Some(Value::Number(number)) => number.as_i64().map(Some),
        Some(_) => None,
    };
    let session = match text("sessionId")? {
        Some(id) => Some(ExternalId::from_reported(id).ok()?),
        None => None,
    };
    let pid = match whole("pid")? {
        Some(pid) => Some(u32::try_from(pid).ok()?),
        None => None,
    };
    Some(Entry {
        session,
        background: text("kind")? == Some("background"),
        started_ms: whole("startedAt")?,
        state: text("state")?.map(State::of),
        pid,
        status: text("status")?.map(Status::of),
        waiting_for: text("waitingFor")?.map(WaitingFor::of),
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use proptest::prelude::*;

    use super::*;

    fn id(text: &str) -> ExternalId {
        ExternalId::from_reported(text).unwrap()
    }

    #[test]
    fn an_empty_list_holds_no_session() {
        let listing = read(b"[]\n").unwrap();
        let session = ExternalId::from_reported("00a0000a-0000-0000-0a0a-0a0a000a000b").unwrap();
        assert!(!listing.holds(&session));
    }

    #[test]
    fn a_stopped_session_is_not_held() {
        let listing = read(
            br#"[
              {"cwd":"/w/one","kind":"background","startedAt":1765000000000,"sessionId":"s-working","id":"a1","state":"working","pid":4100,"status":"busy"},
              {"cwd":"/w/two","kind":"background","startedAt":1765000000001,"sessionId":"s-done","id":"a2","state":"done"},
              {"cwd":"/w/three","kind":"background","startedAt":1765000000002,"sessionId":"s-stopped","id":"a3","state":"stopped"},
              {"cwd":"/w/four","kind":"background","startedAt":1765000000003,"sessionId":"s-failed","id":"a4","state":"failed"},
              {"cwd":"/w/five","kind":"interactive","startedAt":1765000000004,"sessionId":"s-live","pid":4200,"status":"waiting","waitingFor":"permission prompt"}
            ]"#,
        )
        .unwrap();
        assert_eq!(listing.unread, 0);
        assert!(listing.holds(&id("s-working")));
        assert!(
            listing.holds(&id("s-done")),
            "a session whose turn is done waits for the next prompt, and its supervisor holds it"
        );
        assert!(!listing.holds(&id("s-stopped")));
        assert!(!listing.holds(&id("s-failed")));
        assert!(
            listing.holds(&id("s-live")),
            "an interactive session that the list names is held"
        );
        assert!(!listing.holds(&id("s-unlisted")));
        let live = &listing.entries[4];
        assert!(!live.background);
        assert_eq!(live.status, Some(Status::Waiting));
        assert_eq!(live.waiting_for, Some(WaitingFor::Permission));
        assert_eq!(live.pid, Some(4200));
        assert_eq!(listing.entries[0].started_ms, Some(1_765_000_000_000));
    }

    #[test]
    fn an_unknown_word_is_kept() {
        let listing = read(
            br#"[{"kind":"background","sessionId":"s-1","state":"dreaming","status":"humming","waitingFor":"a sign"}]"#,
        )
        .unwrap();
        let entry = &listing.entries[0];
        assert_eq!(entry.state, Some(State::Other("dreaming".to_owned())));
        assert_eq!(entry.status, Some(Status::Other("humming".to_owned())));
        assert_eq!(
            entry.waiting_for,
            Some(WaitingFor::Other("a sign".to_owned()))
        );
        assert!(
            listing.holds(&id("s-1")),
            "a state that the reader does not know is no end"
        );
    }

    #[test]
    fn an_entry_of_another_shape_is_counted_and_passed_over() {
        let listing = read(
            br#"[
              {"sessionId":"s-1","pid":"4100"},
              {"sessionId":"s-2","pid":-1},
              {"sessionId":"s-3","startedAt":1.5},
              {"sessionId":7},
              {"sessionId":""},
              {"sessionId":"s-4","state":["working"]},
              "s-5",
              null,
              {"sessionId":"s-6","pid":null,"state":null,"cwd":7,"id":false}
            ]"#,
        )
        .unwrap();
        assert_eq!(listing.unread, 8);
        assert_eq!(listing.entries.len(), 1);
        assert_eq!(listing.entries[0].session, Some(id("s-6")));
        assert_eq!(listing.entries[0].pid, None);
        assert!(!listing.holds(&id("s-1")));
    }

    #[test]
    fn what_is_no_array_is_refused() {
        for bytes in [
            &b""[..],
            b"{}",
            b"null",
            b"[",
            b"\xff[]",
            b"[] []",
            b"\"[]\"",
        ] {
            assert_eq!(read(bytes), Err(NotAList::NotAnArray), "{bytes:?}");
        }
        assert_eq!(read(b" \r\n[ ]\r\n").unwrap(), Listing::default());
    }

    /// What the reader gives for each list of the fixtures, by its path under
    /// `fixtures/background/`. The lists of a release are the scrubbed output of `claude agents
    /// --json` and of `claude agents --json --all`, taken in each state of two sessions started in
    /// the background. The lists of 2.1.347 were scrubbed before the scrubber of the test kit could
    /// keep a phrase of a harness, so those taken while blocked hold an invented word for
    /// `permission prompt`; those of 2.1.354 hold the phrase, as does the list made by hand from the
    /// harness's words.
    const READ: &[(&str, &str)] = &[
        (
            "by-hand/blocked-all",
            "session=000000a0-00aa-0aa0-aaa0-0000aa0abbe1 background=true started=true state=Some(Blocked) pid=true status=Some(Waiting) waiting_for=Some(Permission)\n\
             session=000000a0-00aa-0aa0-aaa0-0000aa0abbe2 background=true started=true state=Some(Stopped) pid=false status=None waiting_for=None\n\
             unread=0\n",
        ),
        ("release-2.1.347/b1-background-before", "unread=0\n"),
        (
            "release-2.1.347/b1-background-blocked",
            "session=000000a0-00aa-0aa0-aaa0-0000aa0abbe8 background=true started=true state=Some(Blocked) pid=true status=Some(Waiting) waiting_for=Some(Other(\"juniper\"))\n\
             unread=0\n",
        ),
        (
            "release-2.1.347/b1-background-blocked-all",
            "session=000000a0-00aa-0aa0-aaa0-0000aa0abbe8 background=true started=true state=Some(Blocked) pid=true status=Some(Waiting) waiting_for=Some(Other(\"juniper\"))\n\
             unread=0\n",
        ),
        ("release-2.1.347/b1-background-stopped", "unread=0\n"),
        (
            "release-2.1.347/b1-background-stopped-all",
            "session=000000a0-00aa-0aa0-aaa0-0000aa0abbe8 background=true started=true state=Some(Stopped) pid=false status=None waiting_for=None\n\
             unread=0\n",
        ),
        (
            "release-2.1.347/b1-background-working",
            "session=000000a0-00aa-0aa0-aaa0-0000aa0abbe8 background=true started=true state=Some(Working) pid=true status=Some(Busy) waiting_for=None\n\
             unread=0\n",
        ),
        (
            "release-2.1.347/b1-background-working-all",
            "session=000000a0-00aa-0aa0-aaa0-0000aa0abbe8 background=true started=true state=Some(Working) pid=true status=Some(Busy) waiting_for=None\n\
             unread=0\n",
        ),
        (
            "release-2.1.347/b2-background-done-after-rm-all",
            "unread=0\n",
        ),
        (
            "release-2.1.347/b2-background-done-done",
            "session=0aa0aaa0-0aa0-00a0-a0aa-0a0aaaaa1cc9 background=true started=true state=Some(Done) pid=true status=Some(Idle) waiting_for=None\n\
             unread=0\n",
        ),
        (
            "release-2.1.347/b2-background-done-done-all",
            "session=000000a0-00aa-0aa0-aaa0-0000aa0abbe8 background=true started=true state=Some(Stopped) pid=false status=None waiting_for=None\n\
             session=0aa0aaa0-0aa0-00a0-a0aa-0a0aaaaa1cc9 background=true started=true state=Some(Done) pid=true status=Some(Idle) waiting_for=None\n\
             unread=0\n",
        ),
        ("release-2.1.347/b2-background-done-stopped", "unread=0\n"),
        (
            "release-2.1.347/b2-background-done-stopped-all",
            "session=000000a0-00aa-0aa0-aaa0-0000aa0abbe8 background=true started=true state=Some(Stopped) pid=false status=None waiting_for=None\n\
             session=0aa0aaa0-0aa0-00a0-a0aa-0a0aaaaa1cc9 background=true started=true state=Some(Done) pid=false status=None waiting_for=None\n\
             unread=0\n",
        ),
        ("release-2.1.354/b1-background-before", "unread=0\n"),
        (
            "release-2.1.354/b1-background-blocked",
            "session=aaa00a0a-a000-0000-0000-00aaa00a0851 background=true started=true state=Some(Blocked) pid=true status=Some(Waiting) waiting_for=Some(Permission)\n\
             unread=0\n",
        ),
        (
            "release-2.1.354/b1-background-blocked-all",
            "session=aaa00a0a-a000-0000-0000-00aaa00a0851 background=true started=true state=Some(Blocked) pid=true status=Some(Waiting) waiting_for=Some(Permission)\n\
             unread=0\n",
        ),
        (
            "release-2.1.354/b1-background-stopped",
            "session=0000000a-0000-0a0a-a0aa-aa00aaa0cd0a background=true started=true state=Some(Done) pid=true status=Some(Idle) waiting_for=None\n\
             unread=0\n",
        ),
        (
            "release-2.1.354/b1-background-stopped-all",
            "session=aaa00a0a-a000-0000-0000-00aaa00a0851 background=true started=true state=Some(Stopped) pid=false status=None waiting_for=None\n\
             session=0000000a-0000-0a0a-a0aa-aa00aaa0cd0a background=true started=true state=Some(Done) pid=true status=Some(Idle) waiting_for=None\n\
             unread=0\n",
        ),
        (
            "release-2.1.354/b1-background-working",
            "session=aaa00a0a-a000-0000-0000-00aaa00a0851 background=true started=true state=Some(Working) pid=true status=Some(Busy) waiting_for=None\n\
             unread=0\n",
        ),
        (
            "release-2.1.354/b1-background-working-all",
            "session=aaa00a0a-a000-0000-0000-00aaa00a0851 background=true started=true state=Some(Working) pid=true status=Some(Busy) waiting_for=None\n\
             unread=0\n",
        ),
        (
            "release-2.1.354/b2-background-done-after-rm-all",
            "unread=0\n",
        ),
        (
            "release-2.1.354/b2-background-done-done",
            "session=aaa00a0a-a000-0000-0000-00aaa00a0851 background=true started=true state=Some(Blocked) pid=true status=Some(Waiting) waiting_for=Some(Permission)\n\
             session=0000000a-0000-0a0a-a0aa-aa00aaa0cd0a background=true started=true state=Some(Done) pid=true status=Some(Idle) waiting_for=None\n\
             unread=0\n",
        ),
        (
            "release-2.1.354/b2-background-done-done-all",
            "session=aaa00a0a-a000-0000-0000-00aaa00a0851 background=true started=true state=Some(Blocked) pid=true status=Some(Waiting) waiting_for=Some(Permission)\n\
             session=0000000a-0000-0a0a-a0aa-aa00aaa0cd0a background=true started=true state=Some(Done) pid=true status=Some(Idle) waiting_for=None\n\
             unread=0\n",
        ),
        ("release-2.1.354/b2-background-done-stopped", "unread=0\n"),
        (
            "release-2.1.354/b2-background-done-stopped-all",
            "session=aaa00a0a-a000-0000-0000-00aaa00a0851 background=true started=true state=Some(Stopped) pid=false status=None waiting_for=None\n\
             session=0000000a-0000-0a0a-a0aa-aa00aaa0cd0a background=true started=true state=Some(Done) pid=false status=None waiting_for=None\n\
             unread=0\n",
        ),
    ];

    /// The lists of the fixtures: each JSON file under `fixtures/background/` but the record of
    /// the scrubber, by its path from there with `/` and without its ending, and where it lies.
    fn recorded() -> Vec<(String, PathBuf)> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures")
            .join("background");
        let mut found = Vec::new();
        let mut folders = vec![root.clone()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|ending| ending == "json")
                    && path.file_name().is_some_and(|name| name != "scrubbed.json")
                {
                    let named = path
                        .strip_prefix(&root)
                        .unwrap()
                        .with_extension("")
                        .components()
                        .map(|part| part.as_os_str().to_str().unwrap().to_owned())
                        .collect::<Vec<_>>()
                        .join("/");
                    found.push((named, path));
                }
            }
        }
        found.sort();
        found
    }

    /// What the reader gives for a list, one line for each entry, with no value of the machine:
    /// whether the process and the start are set, and not what they are.
    fn shown(listing: &Listing) -> String {
        let mut shown = String::new();
        for entry in &listing.entries {
            shown.push_str(&format!(
                "session={} background={} started={} state={:?} pid={} status={:?} waiting_for={:?}\n",
                entry.session.as_ref().map_or("-", ExternalId::as_str),
                entry.background,
                entry.started_ms.is_some(),
                entry.state,
                entry.pid.is_some(),
                entry.status,
                entry.waiting_for,
            ));
        }
        shown.push_str(&format!("unread={}\n", listing.unread));
        shown
    }

    #[test]
    fn the_recorded_lists_read_to_their_entries() {
        let lists = recorded();
        let named: Vec<&str> = lists.iter().map(|(named, _)| named.as_str()).collect();
        let expected: Vec<&str> = READ.iter().map(|(named, _)| *named).collect();
        assert_eq!(
            named, expected,
            "each list of the fixtures has what it reads to"
        );
        for ((named, path), (_, read_to)) in lists.iter().zip(READ) {
            let listing = read(&std::fs::read(path).unwrap())
                .unwrap_or_else(|why| panic!("{named}: {why:?}"));
            assert_eq!(shown(&listing), *read_to, "{named}");
        }
    }

    /// The list without `--all` leaves a session that the person stopped, and holds a session
    /// that works, waits or is done. The recording of 2.1.354 started its second session before it
    /// stopped the first.
    #[test]
    fn a_session_stopped_leaves_the_list_and_one_that_waits_is_held() {
        let lists: std::collections::BTreeMap<String, Listing> = recorded()
            .into_iter()
            .map(|(named, path)| (named, read(&std::fs::read(path).unwrap()).unwrap()))
            .collect();
        for (release, first, second) in [
            (
                "release-2.1.347",
                id("000000a0-00aa-0aa0-aaa0-0000aa0abbe8"),
                id("0aa0aaa0-0aa0-00a0-a0aa-0a0aaaaa1cc9"),
            ),
            (
                "release-2.1.354",
                id("aaa00a0a-a000-0000-0000-00aaa00a0851"),
                id("0000000a-0000-0a0a-a0aa-aa00aaa0cd0a"),
            ),
        ] {
            for (named, session, held) in [
                ("b1-background-working", &first, true),
                ("b1-background-blocked", &first, true),
                ("b1-background-stopped", &first, false),
                ("b2-background-done-done", &second, true),
                ("b2-background-done-stopped", &second, false),
            ] {
                let listing = &lists[&format!("{release}/{named}")];
                assert_eq!(listing.holds(session), held, "{release}/{named}");
            }
        }
        let by_hand = &lists["by-hand/blocked-all"];
        assert_eq!(
            by_hand.entries[0].waiting_for,
            Some(WaitingFor::Permission),
            "the harness's phrase reads as a request of a permission"
        );
        assert!(!by_hand.holds(&id("000000a0-00aa-0aa0-aaa0-0000aa0abbe2")));
    }

    /// A value of a field of the list, and whether the reader takes it in the field that it is
    /// drawn for.
    #[derive(Clone, Debug)]
    enum Drawn {
        Text(String),
        Whole(i64),
        Fraction,
        Truth(bool),
        Null,
        Nested,
    }

    impl Drawn {
        fn json(&self) -> String {
            match self {
                Self::Text(text) => serde_json::to_string(text).unwrap(),
                Self::Whole(whole) => whole.to_string(),
                Self::Fraction => "1.5".to_owned(),
                Self::Truth(truth) => truth.to_string(),
                Self::Null => "null".to_owned(),
                Self::Nested => "[{\"state\":\"working\"}]".to_owned(),
            }
        }

        /// Whether the reader takes this value in the field `name`.
        fn reads_in(&self, name: &str) -> bool {
            match (name, self) {
                (_, Self::Null) => true,
                ("sessionId", Self::Text(text)) => ExternalId::from_reported(text).is_ok(),
                ("kind" | "state" | "status" | "waitingFor", Self::Text(_)) => true,
                ("startedAt", Self::Whole(_)) => true,
                ("pid", Self::Whole(whole)) => u32::try_from(*whole).is_ok(),
                (
                    "sessionId" | "kind" | "state" | "status" | "waitingFor" | "startedAt" | "pid",
                    _,
                ) => false,
                _ => true,
            }
        }
    }

    fn drawn() -> impl Strategy<Value = Drawn> {
        prop_oneof![
            prop::sample::select(vec![
                "",
                "s-1",
                "background",
                "interactive",
                "working",
                "stopped",
                "waiting",
                "dialog open",
                "é",
                "\u{0}",
            ])
            .prop_map(|text| Drawn::Text(text.to_owned())),
            prop_oneof![
                any::<i64>(),
                Just(0i64),
                Just(-1),
                Just(i64::from(u32::MAX)),
                Just(i64::from(u32::MAX) + 1)
            ]
            .prop_map(Drawn::Whole),
            Just(Drawn::Fraction),
            any::<bool>().prop_map(Drawn::Truth),
            Just(Drawn::Null),
            Just(Drawn::Nested),
        ]
    }

    /// An item of the list: an object of drawn fields, or another value.
    fn item() -> impl Strategy<Value = (String, bool)> {
        let name = prop::sample::select(vec![
            "sessionId",
            "kind",
            "startedAt",
            "state",
            "pid",
            "status",
            "waitingFor",
            "cwd",
            "id",
        ]);
        prop_oneof![
            4 => prop::collection::btree_map(name, drawn(), 0..9).prop_map(|fields| {
                let reads = fields.iter().all(|(name, value)| value.reads_in(name));
                let body: Vec<String> = fields
                    .iter()
                    .map(|(name, value)| format!("\"{name}\":{}", value.json()))
                    .collect();
                (format!("{{{}}}", body.join(",")), reads)
            }),
            1 => drawn().prop_map(|value| (value.json(), false)),
        ]
    }

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        #[test]
        fn a_list_of_any_bytes_reads_or_is_refused(
            bytes in prop::collection::vec(any::<u8>(), 0..64),
            items in prop::collection::vec(item(), 0..8),
        ) {
            let refused = !serde_json::from_slice::<Value>(&bytes)
                .is_ok_and(|value| value.is_array());
            prop_assert_eq!(read(&bytes).is_err(), refused);
            let list = format!(
                "[{}]",
                items.iter().map(|(item, _)| item.as_str()).collect::<Vec<_>>().join(",")
            );
            let listing = read(list.as_bytes()).unwrap();
            let reads = items.iter().filter(|(_, reads)| *reads).count();
            prop_assert_eq!(listing.entries.len(), reads, "{}", list);
            prop_assert_eq!(listing.unread, (items.len() - reads) as u64);
        }
    }
}
