//! An allowed file through the hub, with checkouts on the disk: the question in the inbox, the yes of the person, and
//! what the sessions of several checkouts are given then. Nothing in the files is a secret.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hive_adapter::HarnessVersion;
use hive_api::server::read::World;
use hive_claude::adapter::ClaudeCode;
use hive_core::clock::Clock as _;
use hive_core::id::RANDOM_BYTES;
use hive_core::spine::{Project, ProjectFields};
use hive_registry::file::Disk;
use hive_registry::kinds::sanitizer::{AllowedFile, InForce};
use hive_rules::contract::{Ask, Point, Subject, Through, Typed};
use hive_rules::sanitizer::rules::Guards;
use hive_store::contract::Writer as _;
use hive_store::ingest::{self, places};
use hive_store::projections::tree::Tree;
use serde_json::{Value, json};

use super::*;
use crate::cli::hook::HARNESS_VERSION;
use crate::daemon::defined::Watching;
use crate::daemon::hub::asked::WITHIN as ASKS_WITHIN;
use crate::daemon::hub::testing::{Hubbed, hub_with};
use crate::daemon::hub::{Given, Hub, first_world};
use crate::daemon::ruled::Launches;
use crate::daemon::stamp::STAMP;
use crate::enforce::NoSpawns;
use crate::rules::daemon::Rules;
use crate::rules::making::{Definitions, NoProfiles};
use crate::sanitizer::consent::{self, Asking, YES};
use crate::sanitizer::guards::{Beside, HomeGuards};
use crate::sanitizer::stands::tests::leads;

/// The time at which a test begins, in milliseconds since the epoch.
const T0: i64 = 1_893_484_800_000;

/// A release that the adapter was tested against, with which every session was launched.
const TESTED: &str = "2.1.346";

/// The file of the checkout `shop`.
const FILE_OF: &str = "shop/.env.test";

/// The home launched each session that it is asked about.
struct Every;

impl Launches for Every {
    fn version(&self, _: &str, _: &str) -> Option<HarnessVersion> {
        Some(HarnessVersion::from_reported(TESTED).expect("a version"))
    }
}

/// Three checkouts beside each other on the disk, and a hub whose sessions run in them:
///
/// - `shop`, whose `.hive/project.toml` declares the project, with the folder `app` and the checkout `parts` within it;
/// - `copy`, whose `.hive/project.toml` declares the same id.
struct Checkouts {
    home: Home,
    _beside: Home,
    /// The folder of the checkouts, to which no link leads.
    all: PathBuf,
    hubbed: Hubbed,
    clock: Arc<SimulatedClock>,
    /// The hooks and the commands so far.
    n: u8,
}

/// The project that the checkouts declare.
fn project() -> ProjectId {
    ProjectId::new(at(7), [0x61; RANDOM_BYTES])
}

fn text(path: &Path) -> &str {
    path.to_str().expect("a text")
}

/// Writes `text` into the file `name` below `top`, with the folders that it needs.
fn write(top: &Path, name: &str, text: &str) {
    let file = name
        .split('/')
        .fold(top.to_owned(), |at, name| at.join(name));
    fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
    fs::write(file, text).expect("a file");
}

impl Checkouts {
    fn new(word: &str) -> Self {
        let home = Home::new(word).expect("a home");
        AllowKey::made(home.folder(), &SeededEntropy::new(7)).expect("a key");
        let beside = Home::new(&format!("{word}-beside")).expect("a folder");
        let led = fs::canonicalize(beside.folder()).expect("it is there");
        let all = PathBuf::from(text(&led).trim_start_matches(r"\\?\"));
        let declares = format!("id = \"{}\"\nname = \"shop\"\n", project());
        for top in ["shop", "copy"] {
            write(&all, &format!("{top}/.git/HEAD"), "ref: refs/heads/main\n");
            write(&all, &format!("{top}/.hive/project.toml"), &declares);
            write(&all, &format!("{top}/.env.test"), "PORT=1");
        }
        write(&all, "shop/app/readme.txt", "an app");
        // A submodule has a file in the place of the folder.
        write(&all, "shop/parts/.git", "gitdir: ../.git/modules/parts\n");
        write(&all, "shop/parts/.env.test", "PORT=2");
        Self::started((home, beside, all), (Vec::new(), 0), None)
    }

    /// The daemon of the home starts again over its log, each text of it as `with` gives it, while the file allows
    /// `entries`.
    fn again(self, entries: &[AllowedFile], with: impl Fn(String) -> String) -> Self {
        let texts = self.hubbed.texts().into_iter().map(with).collect();
        let on_the_disk = (self.home, self._beside, self.all);
        Self::started(on_the_disk, (texts, self.n), Some(files::of(entries)))
    }

    /// A hub over the log `texts`, after `n` hooks and commands. The sanitizer has the file `first` before it, as in the
    /// daemon.
    fn started(
        (home, beside, all): (Home, Home, PathBuf),
        (texts, n): (Vec<String>, u8),
        first: Option<InForce>,
    ) -> Self {
        let (sanitizer, told, clock) = guarding();
        told.stands_in(home.folder());
        sanitizer.ready();
        clock.set(at(T0 + i64::from(n) * 1_000));
        let clock = Arc::new(clock);
        if let Some(first) = first {
            sanitizer.adds(first);
        }
        let guards = Arc::new(HomeGuards::new(sanitizer.clone()));
        let (rules, _) = Rules::start_guarded(
            home.folder(),
            Ok(Definitions::default()),
            Arc::new(NoProfiles),
            false,
            Arc::new(NoSpawns),
            Some(Arc::clone(&guards) as Arc<dyn Guards>),
        )
        .expect("the asker starts");
        let shop = Project::new(ProjectFields {
            id: project(),
            name: "shop".parse().expect("a name"),
            parent: None,
            sealed: false,
        });
        let world = World {
            projects: vec![(None, vec![shop.expect("a project")])],
            ..first_world()
        };
        let (moves, guard) = (Arc::clone(&clock), sanitizer);
        let of_the_home = home.folder().join("of-the-registry");
        let mut hubbed = hub_with(7, move |mut parts, token| {
            parts.adapters = vec![Arc::new(ClaudeCode::observing())];
            parts.clock = Arc::clone(&moves) as _;
            parts.door.steer = true;
            parts.store.append(texts).expect("the store takes the log");
            let ids = ingest::Home {
                node: parts.installation.node,
                person: parts.installation.person,
                unfiled: parts.ingest.home().unfiled,
            };
            let mut hub = Hub::with(
                parts,
                Given {
                    token: Some(token),
                    guard: Some(guard),
                    guards: Some(guards),
                    world,
                    ..Given::default()
                },
            );
            let watching = Watching::load(
                &of_the_home,
                ids,
                moves,
                Arc::new(Disk),
                Arc::new(places::Disk),
                None,
            );
            hub.resolve_on(Arc::new(places::Disk));
            hub.watch_checkouts(watching.checkouts(None));
            hub
        });
        hubbed.hub.ruled_by(Arc::new(rules), ASKS_WITHIN);
        hubbed.hub.launched_by(Arc::new(Every));
        Self {
            home,
            _beside: beside,
            all,
            hubbed,
            clock,
            n,
        }
    }

    /// The path of `name` below the folder of the checkouts.
    fn at(&self, name: &str) -> PathBuf {
        name.split('/')
            .fold(self.all.clone(), |at, name| at.join(name))
    }

    fn next(&mut self) -> u8 {
        self.n += 1;
        self.clock
            .advance(Duration::from_millis(1_000).expect("a second"));
        self.n
    }

    /// The session `session` gives a hook with `more`, in which it says that it works in `cwd`: the answer.
    fn hook(&mut self, session: &str, cwd: &Path, mut more: Value) -> String {
        let n = self.next();
        let now = self.clock.now().unix_millis();
        let stamp = format!("{now}.{}", format!("{n:02x}").repeat(16));
        more["session_id"] = json!(session);
        more["cwd"] = json!(text(cwd));
        let token = self.hubbed.token.clone();
        let headers = [(STAMP, stamp.as_str()), (HARNESS_VERSION, TESTED)];
        let body = more.to_string().into_bytes();
        let answer = (self.hubbed).ask("POST", "/hooks/claude-code", &token, &headers, &body);
        assert_eq!(answer.status, 200, "{answer:?}");
        String::from_utf8_lossy(&answer.body).into_owned()
    }

    /// The session `session` starts in the folder `name`.
    fn starts(&mut self, session: &str, name: &str) {
        let starts = json!({ "hook_event_name": "SessionStart", "source": "startup" });
        self.hook(session, &self.at(name), starts);
    }

    /// Whether the session, which says that it works in the folder `cwd`, is given the file `file` by its tool that reads.
    fn reads(&mut self, session: &str, cwd: &str, file: &str) -> bool {
        let call = json!({
            "hook_event_name": "PreToolUse",
            "tool_name": "Read",
            "tool_use_id": format!("call-{}", self.n),
            "tool_input": { "file_path": text(&self.at(file)) },
        });
        !self
            .hook(session, &self.at(cwd), call)
            .contains(r#""deny""#)
    }

    /// The entry of the file `name`, at `line`.
    fn entry(&self, name: &str, line: u32) -> AllowedFile {
        AllowedFile {
            path: text(&self.at(name)).parse().expect("a path"),
            project: project(),
            at: at(T0 - 60_000),
            note: "the settings of the tests".to_owned(),
            line,
        }
    }

    /// The file of the home allows `entries`, and one tick of the inbox passes.
    fn allows(&mut self, entries: &[AllowedFile]) {
        self.hubbed.hub.define_sanitizer(files::of(entries));
        self.ticks();
    }

    fn ticks(&mut self) {
        if let Some(waiting) = self.hubbed.hub.fall_due() {
            self.hubbed.hub.fell_due(waiting.kept_now());
        }
    }

    /// The person gives `choice` to the question about `entry`, and one tick passes.
    fn answers(&mut self, entry: &AllowedFile, choice: u32) {
        let key = AllowKey::of(self.home.folder())
            .expect("it reads")
            .expect("a key");
        let item = Asking::of(entry.clone(), &key, &Spent::default()).item;
        let command = format!("019af463-8f9b-7000-8000-0000000000{:02x}", self.next());
        let token = self.hubbed.token.clone();
        let path = format!("/v1/inbox/{item}/answer");
        let body = json!({ "choice": choice }).to_string().into_bytes();
        let headers = [("Hive-Command", command.as_str())];
        let answer = self.hubbed.ask("POST", &path, &token, &headers, &body);
        assert_eq!(answer.status, 202, "{answer:?}");
        self.ticks();
    }

    /// The events of the log of the kind `kind`.
    fn of_kind(&self, kind: &str) -> Vec<Value> {
        let texts = self.hubbed.texts();
        let events = texts.iter().map(|text| serde_json::from_str::<Value>(text));
        let events = events.map(|event| event.expect("an event reads"));
        events.filter(|event| event["kind"] == kind).collect()
    }
}

/// The way of the word: the entry of the file raises one question, the yes of the person gives the sessions the file, the
/// log records it once and never says which file, and the word ends with the entry.
#[test]
fn a_file_is_given_from_the_yes_in_the_inbox_until_its_entry_goes() {
    let mut checkouts = Checkouts::new("hub-yes");
    checkouts.starts("one", "shop");
    assert!(!checkouts.reads("one", "shop", FILE_OF));
    let entry = checkouts.entry(FILE_OF, 3);
    checkouts.allows(std::slice::from_ref(&entry));
    let raised = checkouts.of_kind("needs_you.raised");
    assert_eq!(raised.len(), 1, "{raised:?}");
    assert!(
        !checkouts.reads("one", "shop", FILE_OF),
        "the entry is no yes"
    );
    checkouts.answers(&entry, YES);
    assert!(checkouts.reads("one", "shop", FILE_OF));
    let said = checkouts.of_kind("secret.file_allowed");
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(
        said[0]["data"],
        json!({ "project": project(), "answered": raised[0]["data"]["id"] })
    );
    assert_eq!(said[0]["actor"]["kind"], "person");
    checkouts.allows(&[]);
    assert!(!checkouts.reads("one", "shop", FILE_OF));
    let ended = checkouts.of_kind("secret.allowance_ended");
    assert_eq!(ended.len(), 1, "{ended:?}");
    assert_eq!(ended[0]["data"]["allowed"], said[0]["id"]);
    // It comes back as it was: the yes is spent, and the person is asked again.
    checkouts.allows(std::slice::from_ref(&entry));
    assert!(!checkouts.reads("one", "shop", FILE_OF));
    assert_eq!(checkouts.of_kind("needs_you.raised").len(), 2);
    // A no gives nothing.
    let mut other = Checkouts::new("hub-no");
    other.starts("one", "shop");
    let entry = other.entry(FILE_OF, 3);
    other.allows(std::slice::from_ref(&entry));
    other.answers(&entry, 1);
    assert!(!other.reads("one", "shop", FILE_OF));
    assert_eq!(other.of_kind("secret.file_allowed"), Vec::<Value>::new());
}

/// The file is for the sessions that were started in its own checkout. A repository says itself which project it is, and
/// where a session says that it works now is no place that counts.
#[test]
fn a_file_is_given_to_the_sessions_of_its_own_checkout_alone() {
    const SHOP: &str = "shop/.env.test";
    const PARTS: &str = "shop/parts/.env.test";
    let mut checkouts = Checkouts::new("hub-places");
    let entries = [checkouts.entry(SHOP, 3), checkouts.entry(PARTS, 9)];
    checkouts.allows(&entries);
    for entry in &entries {
        checkouts.answers(entry, YES);
    }
    for (session, folder) in [
        ("top", "shop"),
        ("app", "shop/app"),
        ("copy", "copy"),
        ("parts", "shop/parts"),
        ("gone", "shop/was-there"),
    ] {
        checkouts.starts(session, folder);
    }
    let runs = checkouts.of_kind("run.started");
    let of_the_project = runs
        .iter()
        .filter(|run| run["data"]["project"] == json!(project()));
    assert!(
        of_the_project.count() >= 3,
        "the copy counts as the project: {runs:?}"
    );
    for (session, cwd, file, is_given, why) in [
        ("top", "shop", SHOP, true, "its own checkout"),
        ("app", "shop/app", SHOP, true, "a folder of the checkout"),
        (
            "copy",
            "copy",
            SHOP,
            false,
            "a checkout that declares the same id",
        ),
        (
            "copy",
            "copy",
            "copy/.env.test",
            false,
            "its own file, which nobody allowed",
        ),
        (
            "parts",
            "shop/parts",
            SHOP,
            false,
            "a checkout within the checkout",
        ),
        ("top", "shop", PARTS, false, "a file of the checkout within"),
        (
            "gone",
            "shop/was-there",
            SHOP,
            false,
            "a folder that was not found",
        ),
        // The folder in which the session works now does not count, either way.
        (
            "copy",
            "shop",
            SHOP,
            false,
            "it was started elsewhere and says that it moved here",
        ),
        (
            "top",
            "copy",
            SHOP,
            true,
            "it was started here and says that it moved away",
        ),
    ] {
        assert_eq!(
            checkouts.reads(session, cwd, file),
            is_given,
            "{session}, {why}"
        );
    }
}

/// Hive records the checkout of a folder once, as it first sees a session there. Where the folder becomes a checkout of its
/// own later, a session in it is of that one, and is given no file of the checkout around it.
#[test]
fn a_folder_that_became_a_checkout_of_its_own_gives_nothing_of_the_one_around_it() {
    let mut checkouts = Checkouts::new("hub-became");
    let entry = checkouts.entry(FILE_OF, 3);
    checkouts.allows(std::slice::from_ref(&entry));
    checkouts.answers(&entry, YES);
    checkouts.starts("one", "shop/app");
    checkouts.starts("two", "shop");
    assert!(checkouts.reads("one", "shop/app", FILE_OF));
    write(
        &checkouts.all,
        "shop/app/.git/HEAD",
        "ref: refs/heads/main\n",
    );
    checkouts.starts("three", "shop/app");
    for (session, folder, is_given) in [
        ("three", "shop/app", false),
        ("one", "shop/app", false),
        ("two", "shop", true),
    ] {
        assert_eq!(
            checkouts.reads(session, folder, FILE_OF),
            is_given,
            "{session}"
        );
    }
}

/// A session is of the checkout in which it was started. Where that one is taken away and a link to the checkout of the file
/// is put there, neither the session nor a new one in that place is given the file.
#[test]
fn a_link_in_the_place_of_a_checkout_gives_nothing_of_the_one_it_leads_to() {
    let mut checkouts = Checkouts::new("hub-top-led");
    let entry = checkouts.entry(FILE_OF, 3);
    checkouts.allows(std::slice::from_ref(&entry));
    checkouts.answers(&entry, YES);
    write(&checkouts.all, "copy/app/readme.txt", "an app");
    checkouts.starts("top", "copy");
    checkouts.starts("app", "copy/app");
    let refused = |checkouts: &mut Checkouts| {
        for (session, folder) in [("top", "copy"), ("app", "copy/app")] {
            assert!(!checkouts.reads(session, folder, FILE_OF), "{session}");
        }
    };
    refused(&mut checkouts);
    let copy = checkouts.at("copy");
    fs::rename(&copy, checkouts.at("moved")).expect("it moves");
    leads(&copy, &checkouts.at("shop"));
    refused(&mut checkouts);
    checkouts.starts("shop", "shop");
    assert!(checkouts.reads("shop", "shop", FILE_OF));
}

/// A project can lie in a folder that is in no checkout. Then the file is given to the sessions that were started in the folder
/// of the file or above it, up to the next project.
#[test]
fn a_file_in_no_checkout_is_given_to_the_sessions_of_its_folder() {
    const LOOSE: &str = "loose/.env.test";
    let mut checkouts = Checkouts::new("hub-loose");
    let declares = format!("id = \"{}\"\nname = \"shop\"\n", project());
    write(&checkouts.all, "loose/.hive/project.toml", &declares);
    write(&checkouts.all, "loose/app/readme.txt", "an app");
    write(&checkouts.all, LOOSE, "PORT=4");
    let entry = checkouts.entry(LOOSE, 3);
    checkouts.allows(std::slice::from_ref(&entry));
    checkouts.answers(&entry, YES);
    for (session, folder, is_given) in [
        ("top", "loose", true),
        ("app", "loose/app", false),
        ("shop", "shop", false),
    ] {
        checkouts.starts(session, folder);
        assert_eq!(
            checkouts.reads(session, folder, LOOSE),
            is_given,
            "{session}"
        );
    }
}

/// Hive can place a session that runs, and the place that it decided last is the one that counts. The session is given the
/// file of that place, and no more that of the one in which it was started.
#[test]
fn the_place_that_hive_decided_last_counts() {
    let mut checkouts = Checkouts::new("hub-placed");
    let entry = checkouts.entry(FILE_OF, 3);
    checkouts.allows(std::slice::from_ref(&entry));
    checkouts.answers(&entry, YES);
    checkouts.starts("other", "copy");
    checkouts.starts("one", "shop");
    assert!(checkouts.reads("one", "shop", FILE_OF));
    let recorded = checkouts.of_kind("workspace.recorded");
    let workspace = |name: &str| {
        let folder = json!(text(&checkouts.at(name)));
        let mut recorded = recorded.iter();
        let one = recorded.find(|one| one["data"]["folder"] == folder);
        one.expect("a record")["data"]["workspace"].clone()
    };
    let (shop, copy) = (workspace("shop"), workspace("copy"));
    let starts = checkouts.of_kind("session.started");
    let start = starts.iter().find(|one| one["data"]["workspace"] == shop);
    let start = start.expect("a start").clone();
    for (n, workspace, is_given) in [
        (1, &shop, true),
        (2, &copy, false),
        // One of which no record says where it is.
        (3, &json!("019af463-8f9b-7000-8000-0000000000bb"), false),
        (4, &shop, true),
    ] {
        let decided = json!({
            "id": format!("019af463-8f9b-7000-8000-0000000001{n:02x}"), "at": checkouts.clock.now(), "node": start["node"],
            "source": "hive", "run": start["run"], "agent": start["agent"], "session": start["session"], "turn": null,
            "actor": null, "version": 1, "kind": "placement.decided",
            "data": { "level": "enforce", "placement": {
                "harness": "claude-code", "node": start["node"], "workspace": workspace, "tier": "fast",
                "model": "haiku-5.5", "effort": null, "account": null, "reason": {
                    "harness": null, "tier": { "kind": "rule", "rule": "texts", "project": null },
                    "downgraded_from": null, "account": null, "node": null, "workspace": null,
                },
            } },
        });
        let grown = checkouts.hubbed.hub.grow(vec![decided.to_string()]);
        grown.expect("the log grows");
        assert_eq!(checkouts.reads("one", "shop", FILE_OF), is_given, "{n}");
    }
}

/// Letters of two scripts can look alike, so a folder can look like the checkout and be another one. A yes to the file in
/// it opens neither the file of the checkout nor, for a session of the checkout, the one in the folder.
#[test]
fn a_folder_that_only_looks_like_the_checkout_gives_nothing() {
    // The first letter is one of Cyrillic.
    const LIKE: &str = "\u{455}hop/.env.test";
    let mut checkouts = Checkouts::new("hub-like");
    write(&checkouts.all, LIKE, "PORT=3");
    let entry = checkouts.entry(LIKE, 3);
    let key = AllowKey::of(checkouts.home.folder());
    let key = key.expect("it reads").expect("a key");
    let asked = consent::question(&Asking::of(&entry, &key, &Spent::default()));
    assert!(asked.contains("letters beyond a to z, U+0455"), "{asked}");
    assert!(asked.contains(&project().to_string()), "{asked}");
    checkouts.allows(std::slice::from_ref(&entry));
    checkouts.answers(&entry, YES);
    assert_eq!(checkouts.of_kind("secret.file_allowed").len(), 1);
    checkouts.starts("one", "shop");
    checkouts.starts("two", "\u{455}hop");
    for (session, cwd, file) in [
        ("one", "shop", FILE_OF),
        ("one", "shop", LIKE),
        ("two", "\u{455}hop", LIKE),
        ("two", "\u{455}hop", FILE_OF),
    ] {
        assert!(!checkouts.reads(session, cwd, file), "{session} {file}");
    }
}

/// A yes holds over a start of the daemon, and so does the place of the session. A folder that Hive did not find as the
/// session started is one of which the harness alone says where it is, so it opens nothing.
#[test]
fn a_yes_holds_over_a_start_and_a_folder_that_did_not_resolve_is_no_place() {
    let mut checkouts = Checkouts::new("hub-again");
    let entry = checkouts.entry(FILE_OF, 3);
    checkouts.allows(std::slice::from_ref(&entry));
    checkouts.answers(&entry, YES);
    checkouts.starts("one", "shop");
    assert!(checkouts.reads("one", "shop", FILE_OF));
    let entries = std::slice::from_ref(&entry);
    let mut checkouts = checkouts.again(entries, |text| text);
    assert!(checkouts.reads("one", "shop", FILE_OF));
    assert_eq!(checkouts.of_kind("secret.file_allowed").len(), 1);
    let mut checkouts = checkouts.again(entries, |text| {
        let mut event = serde_json::from_str::<Value>(&text).expect("an event reads");
        if event["kind"] != "workspace.recorded" {
            return text;
        }
        for name in ["resolved", "source", "checkout", "repository"] {
            event["data"][name] = Value::Null;
        }
        event.to_string()
    });
    let places = checkouts.of_kind("workspace.recorded");
    assert_eq!(places[0]["data"]["resolved"], Value::Null, "{places:?}");
    assert!(!checkouts.reads("one", "shop", FILE_OF));
}

/// The entry of a file that goes while no daemon runs takes its yes with it, as that of a text does. The log has the yes by a
/// kind of its own, so the next daemon knows it, and where the entry comes back the person is asked anew.
#[test]
fn a_yes_to_a_file_ends_where_its_entry_went_while_no_daemon_ran() {
    let mut checkouts = Checkouts::new("hub-away");
    let entry = checkouts.entry(FILE_OF, 3);
    checkouts.allows(std::slice::from_ref(&entry));
    checkouts.answers(&entry, YES);
    checkouts.starts("one", "shop");
    let mut checkouts = checkouts.again(&[], |text| text);
    checkouts.ticks();
    assert_eq!(checkouts.of_kind("secret.allowance_ended").len(), 1);
    checkouts.allows(std::slice::from_ref(&entry));
    assert!(!checkouts.reads("one", "shop", FILE_OF));
    assert_eq!(checkouts.of_kind("needs_you.raised").len(), 2);
    assert_eq!(checkouts.of_kind("secret.file_allowed").len(), 1);
}

/// A session of which the tree holds no start is in no project and at no place.
#[test]
fn a_session_whose_place_was_never_recorded_is_nowhere() {
    let subject = Subject::Prompt {
        text: "go".to_owned(),
        typed: Typed::Person,
    };
    let mut ask = Ask::new(
        Point::PromptSubmitted,
        Through::Hook,
        at(T0),
        NodeId::new(at(T0), [3; RANDOM_BYTES]),
        subject,
    );
    ask.session = Some(hive_core::id::SessionId::new(at(T0), [4; RANDOM_BYTES]));
    ask.run = Some(hive_core::id::RunId::new(at(T0), [5; RANDOM_BYTES]));
    assert_eq!(Beside::of(&Tree::default(), &ask, None).project, None);
}
