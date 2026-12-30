//! Where a confirmed rule answers, over folders on the disk: in the projects and the folders that the
//! person saw, and in no other that a session can make look like one of them.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::slice::from_ref;
use std::sync::mpsc;

use hive_api::contract::inbox::{ConfirmRulesRequest, DeclaredRules};
use hive_core::id::RANDOM_BYTES;
use hive_core::place::links::Stands;
use hive_core::place::{Folder, System};
use hive_orch::inbox::confirm::list::spelled;
use hive_registry::file::Root;
use hive_store::ingest::Seen as SeenSession;
use hive_store::ingest::places::{Disk, Resolution, Resolve};
use serde_json::json;

use super::confirmed::{ASKS, CONFIRM, RULES, confirms, declared, in_force, restarted, settles};
use super::served::{command, get, send};
use super::*;
use crate::daemon::diagnostics::{Diagnostics, Queue};
use crate::daemon::hub::Ready;
use crate::daemon::inbox::Looked;
use crate::daemon::inbox::confirmed::Declares;
use crate::daemon::inbox::place;
use crate::daemon::inbox::sender::UNASKED;
use crate::daemon::placing::laid::{Laid, MOST_UNDER_WAY};
use crate::daemon::ruled::AskedBefore;

/// The folders of a case: a home, and checkouts beside it.
pub(super) struct Work {
    _home: Home,
    at: PathBuf,
}

impl Work {
    fn new(name: &str) -> Self {
        let home = Home::new(name).expect("a home of the test");
        let at = place::real(&Disk, home.folder()).expect("a folder of the test");
        Self { _home: home, at }
    }

    /// The path of `path`, whose names are joined by `/`.
    pub(super) fn path(&self, path: &str) -> PathBuf {
        (path.split('/')).fold(self.at.clone(), |at, name| at.join(name))
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.path(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
        std::fs::write(path, text).expect("a file of the test");
    }

    /// Writes the project file of the folder `folder`, which gives the project `id`.
    pub(super) fn project(&self, folder: &str, id: ProjectId, more: &str) {
        let text = format!("id = \"{id}\"\n{more}");
        self.write(&format!("{folder}/.hive/project.toml"), &text);
    }

    /// Writes both links of the git worktree `folder` of the repository of `shop`.
    fn worktree(&self, folder: &str) {
        self.worktree_of("shop/.git", folder);
    }

    /// The same of the repository in `common`.
    pub(super) fn worktree_of(&self, common: &str, folder: &str) {
        let name = folder.rsplit('/').next().expect("a name");
        let kept = format!("{common}/worktrees/{name}");
        let link = format!("gitdir: {}\n", self.path(&kept).display());
        self.write(&format!("{folder}/.git"), &link);
        self.write(&format!("{kept}/commondir"), "../..\n");
        let back = self.path(folder).join(".git");
        self.write(&format!("{kept}/gitdir"), &format!("{}\n", back.display()));
    }

    fn remove(&self, folder: &str) {
        std::fs::remove_dir_all(self.path(folder)).expect("a folder is removed");
    }

    /// What the files declare where the installation's own file says `own`, and the registry holds the
    /// checkouts beside the home but for `without`.
    fn declares(&self, own: &str, without: &[&str]) -> Arc<Declares> {
        self.declares_on(&Disk, own, without)
    }

    /// The same, where the disk is `places`.
    fn declares_on(&self, places: &dyn Resolve, own: &str, without: &[&str]) -> Arc<Declares> {
        self.write("home/inbox.toml", own);
        let mut roots = vec![Root::Home(self.path("home"))];
        let beside = std::fs::read_dir(&self.at).expect("the folder is read");
        let mut names: Vec<String> = beside
            .map(|one| {
                one.expect("a folder")
                    .file_name()
                    .into_string()
                    .expect("a name")
            })
            .filter(|name| name != "home")
            .collect();
        names.sort_unstable();
        for name in names {
            for checkout in [name.clone(), format!("{name}/part")] {
                let is_left_out = without
                    .iter()
                    .any(|one| Path::new(&checkout).starts_with(one));
                if !is_left_out && self.path(&checkout).join(".hive").is_dir() {
                    roots.push(Root::Repository(self.path(&checkout)));
                }
            }
        }
        let kinds = hive_registry::kinds::every();
        let snapshot = hive_registry::registry::load(&kinds, &roots, &hive_registry::file::Disk);
        let unfiled = ProjectId::new(Timestamp::MIN, [0; RANDOM_BYTES]);
        Arc::new(Declares::of(&snapshot, unfiled, places))
    }
}

/// The project `n` of a case, beside the one of its run.
fn project(n: u8) -> ProjectId {
    ProjectId::new(Timestamp::MIN, [n; RANDOM_BYTES])
}

/// A hub with the setting on, with a session that Hive launched, whose run is filed to the project of
/// the checkout `shop`, and whose files declare `RULES`.
pub(super) struct Case {
    pub(super) hubbed: Hubbed,
    pub(super) clock: Arc<SimulatedClock>,
    pub(super) work: Arc<Work>,
    pub(super) project: ProjectId,
    turn: Value,
    asked: u8,
    /// What the hub says, and what it said so far.
    says: Queue,
    said: String,
}

impl Case {
    pub(super) fn new(name: &str) -> Self {
        let (mut hubbed, clock) = hubbed(true, Some(Arc::new(Clean)));
        post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
        post(&mut hubbed, 1, 2, "UserPromptSubmit", r#","prompt":"Go.""#);
        let turn = of_kind(&hubbed, "turn.started").pop().expect("a turn");
        let launched = launch_of(&turn, clock.now());
        hubbed.hub.grow(vec![launched]).expect("the log grows");
        let project = super::super::tree_of(&hubbed.hub.projections()).runs()[0].project;
        let work = Work::new(name);
        std::fs::create_dir_all(work.path("shop/.git")).expect("a repository");
        std::fs::create_dir_all(work.path("shop/src")).expect("a folder");
        work.project("shop", project, "name = \"shop\"\n");
        let (diagnostics, says) = Diagnostics::new();
        hubbed.hub.diagnostics = diagnostics;
        let mut case = Self {
            hubbed,
            clock,
            work: Arc::new(work),
            project,
            turn,
            asked: 10,
            says,
            said: String::new(),
        };
        case.looks();
        case
    }

    /// What the files declare now, where the installation's own says `own`.
    pub(super) fn files(&self, own: &str) -> Arc<Declares> {
        self.work.declares(own, &[])
    }

    /// The hub is given what the files declare now, and what lapsed is written.
    pub(super) fn looks(&mut self) {
        let files = self.files(RULES);
        self.hubbed.hub.define_standing(files);
        settles(&mut self.hubbed);
    }

    /// A question of the session with a recommendation, asked in the folder `folder` of the case.
    pub(super) fn asks(&mut self, folder: &str) -> NeedsYouId {
        let folder = self.work.path(folder);
        self.asks_in(Some(folder), &["run", "agent", "session", "turn"])
    }

    /// The same in `folder`, where it is known, with the members `place` of the place of the session.
    fn asks_in(&mut self, folder: Option<PathBuf>, place: &[&str]) -> NeedsYouId {
        self.asked += 1;
        let kind = NeedsYouKind::Question {};
        let (hubbed, clock) = (&mut self.hubbed, &self.clock);
        let (text, item) = recommending_as(kind, hubbed, clock, None, None, self.asked);
        let mut asked: Value = serde_json::from_str(&text).expect("an event reads");
        for id in ["run", "agent", "session", "turn"] {
            let is_known = place.contains(&id);
            asked[id] = is_known.then(|| self.turn[id].clone()).into();
        }
        hubbed.hub.grow(vec![asked.to_string()]).expect("it grows");
        // No hook of this build raises an item that a rule may take, so the case says that one did.
        let raised = Raised {
            item,
            at: clock.now(),
            folder,
        };
        let followers = hubbed.hub.projections();
        let inbox = super::super::one_of::<Inbox>(&followers);
        hubbed.hub.standing.raised(vec![raised], inbox);
        item
    }

    /// Whether a rule took `item` once its wait passed.
    pub(super) fn is_taken(&mut self, item: NeedsYouId) -> bool {
        self.clock.advance(ms(45 * 60_000));
        if let Some(waiting) = self.hubbed.hub.fall_due() {
            self.hubbed.hub.fell_due(waiting.kept_now());
        }
        matches!(stands(&self.hubbed, item), State::Taken(_))
    }

    /// Whether a rule takes what is asked in `folder`.
    fn answers(&mut self, folder: &str) -> bool {
        let item = self.asks(folder);
        self.is_taken(item)
    }

    /// A daemon that starts over the log, the store and the files of the case.
    pub(super) fn restarted(&self, own: &str) -> Self {
        self.restarted_without(own, &[])
    }

    /// The same, whose registry does not hold the checkouts `without` yet.
    pub(super) fn restarted_without(&self, own: &str, without: &[&str]) -> Self {
        let files = self.work.declares(own, without);
        let body = self.hubbed.hub.confirming.now().confirmed_text();
        let later = ms(1_000 + self.clock.now().unix_millis().unsigned_abs() - T0);
        let (mut hubbed, clock) = restarted(&self.hubbed, later, body.as_deref(), files);
        let (diagnostics, says) = Diagnostics::new();
        hubbed.hub.diagnostics = diagnostics;
        Self {
            hubbed,
            clock,
            work: Arc::clone(&self.work),
            project: self.project,
            turn: self.turn.clone(),
            asked: self.asked,
            says,
            said: String::new(),
        }
    }

    /// What the hub said so far.
    fn said(&mut self) -> &str {
        self.said.push_str(&self.says.taken());
        &self.said
    }
}

#[test]
fn a_rule_answers_in_the_folders_that_the_person_saw_and_where_the_daemon_knows_the_place() {
    let mut case = Case::new("folders-seen");
    confirms(&mut case.hubbed, 1);
    assert!(case.answers("shop/src"));
    // A session that works through a link works in the folder to which it leads.
    place::tests::link(&case.work.path("shop"), &case.work.path("by-a-link"));
    assert!(case.answers("by-a-link/src"));
    std::fs::create_dir_all(case.work.path("beside")).expect("a folder");
    assert!(!case.answers("beside"), "a folder of no project");
    // The inbox names the rule that takes an item, and none where the person is asked.
    let named = |case: &mut Case, folder: &str| {
        let item = case.asks(folder);
        let (status, body) = get(&mut case.hubbed, &format!("/v1/inbox/{item}"));
        assert_eq!(status, 200, "{body}");
        body["item"]["rule_takes"]["rule"]
            .as_str()
            .map(str::to_owned)
    };
    assert_eq!(named(&mut case, "shop").as_deref(), Some("half-an-hour"));
    assert_eq!(named(&mut case, "beside"), None);
    assert!(!case.answers("nowhere"), "a folder that is not there");

    let whole = ["run", "agent", "session", "turn"];
    let shop = case.work.path("shop");
    let unknown = case.asks_in(None, &whole);
    assert!(!case.is_taken(unknown), "nobody said where it was asked");
    let no_session = case.asks_in(Some(shop.clone()), &["run"]);
    assert!(!case.is_taken(no_session));
    let no_run = case.asks_in(Some(shop), &[]);
    assert!(!case.is_taken(no_run));
}

/// Whoever can write in a folder of their own writes the id of a confirmed project into it.
#[test]
fn a_folder_elsewhere_that_gives_the_id_of_a_confirmed_project_asks() {
    let mut case = Case::new("folders-id");
    confirms(&mut case.hubbed, 1);
    case.work
        .project("elsewhere", case.project, "name = \"shop\"\n");
    // Before the daemon read the file, no project is known there.
    assert!(!case.answers("elsewhere"));
    case.looks();
    assert!(
        !case.answers("elsewhere"),
        "a session takes the confirmed rules into a folder of its own by the id of a project"
    );
    assert!(case.answers("shop"), "the project of that id is not hurt");
    let shown = declared(&mut case.hubbed);
    let folders = &shown.projects[0].says.folders;
    assert_eq!(folders.len(), 2, "the person sees the new folder");
    confirms(&mut case.hubbed, 2);
    assert!(case.answers("elsewhere"), "the person confirmed it");
}

#[test]
fn a_project_whose_file_drops_or_changes_its_parent_asks() {
    let mut case = Case::new("folders-parent");
    let run = case.project;
    case.work.project("shop", project(1), "name = \"top\"\n");
    let under = "name = \"part\"\nparent = \"top\"\n";
    case.work.project("shop/part", run, under);
    case.looks();
    confirms(&mut case.hubbed, 1);
    assert!(case.answers("shop/part"));
    assert!(!case.answers("shop"), "the run is of the other project");
    // The person may have moved it, and a session could bring the old file back.
    for (n, other) in [
        (2, "name = \"part\"\n"),
        (3, "name = \"part\"\nparent = \"gone\"\n"),
        (4, "name = \"another\"\nparent = \"top\"\n"),
    ] {
        case.work.project("shop/part", run, other);
        case.looks();
        assert!(!case.answers("shop/part"), "{other}");
        case.work.project("shop/part", run, under);
        case.looks();
        assert!(
            !case.answers("shop/part"),
            "a project that was moved is answered again by its old file: {other}"
        );
        confirms(&mut case.hubbed, n);
        assert!(case.answers("shop/part"), "the person confirmed it anew");
    }
}

/// The person deletes a project that is kept in the home, or its folder is on a disk that is not there.
#[test]
fn a_project_that_only_went_asks_and_is_answered_once_it_is_back() {
    let mut case = Case::new("folders-went");
    let run = case.project;
    case.work
        .project("shop", run, "name = \"shop\"\nparent = \"top\"\n");
    let kept = format!("id = \"{}\"\n", project(1));
    case.work.write("home/projects/top/project.toml", &kept);
    case.looks();
    confirms(&mut case.hubbed, 1);
    assert!(case.answers("shop"));
    let folder = "home/projects/top";
    let file = case.work.path("home/projects/top/project.toml");
    for unread in [false, true] {
        if unread {
            // The home keeps it, and it has no folder of its own that could stop it.
            case.work
                .write("home/projects/top/inbox.toml", "[[rule]]\nname = 1\n");
        } else {
            std::fs::remove_file(&file).expect("the file goes");
        }
        case.looks();
        assert!(
            !case.answers("shop"),
            "a file above does not read: {unread}"
        );
        assert!(of_kind(&case.hubbed, "needs_you.rules_lapsed").is_empty());
        if unread {
            let shown = declared(&mut case.hubbed);
            let top = shown.projects.iter().find(|one| one.says.path == "top");
            let named = top.and_then(|top| top.not_loaded.clone()).expect("a file");
            assert!(named.ends_with("inbox.toml"), "{named}");
        }
        case.work.remove(folder);
        case.work.write("home/projects/top/project.toml", &kept);
        case.looks();
        assert!(case.answers("shop"), "it is back as it was confirmed");
    }
}

/// A session takes away the file of a project that lies in the folder of another one. The person was
/// shown both, also where no rule holds in the inner one.
#[test]
fn a_project_inside_a_confirmed_folder_asks_once_its_file_is_gone() {
    let mut case = Case::new("folders-inner");
    case.work
        .project("shop/part", project(2), "name = \"part\"\n");
    case.work.write("shop/part/src/main", "");
    let only = r#"
[[rule]]
name = "half-an-hour"
projects = ["shop"]
recommended = { kinds = ["question"], after = "30m" }
"#;
    let files = case.files(only);
    case.hubbed.hub.define_standing(files);
    confirms(&mut case.hubbed, 1);
    let shown = declared(&mut case.hubbed);
    let paths = shown.projects.iter().map(|one| one.says.path.as_str());
    assert_eq!(paths.collect::<Vec<_>>(), ["part", "shop"]);
    assert!(case.answers("shop/src") && !case.answers("shop/part/src"));
    case.work.remove("shop/part/.hive");
    let files = case.files(only);
    case.hubbed.hub.define_standing(files);
    settles(&mut case.hubbed);
    assert!(
        !case.answers("shop/part/src"),
        "a rule of the project around it answers in a folder whose file a session took away"
    );
    assert!(case.answers("shop/src"));
}

/// The run was filed to the project of its folder as it started. Since then the folder came to
/// another project, which the person confirmed as well.
#[test]
fn a_run_that_was_filed_under_another_state_of_the_files_asks() {
    let mut case = Case::new("folders-filed");
    case.work
        .project("shop/part", project(2), "name = \"part\"\n");
    case.looks();
    confirms(&mut case.hubbed, 1);
    assert!(case.answers("shop"));
    assert!(
        !case.answers("shop/part"),
        "a rule answers by the project of the run in a folder of another one"
    );
    // The file of the folder goes, and it falls to the project around it, which is that of the run.
    case.work.remove("shop/part/.hive");
    std::fs::create_dir_all(case.work.path("shop/part")).expect("a folder");
    assert!(!case.answers("shop/part"));
    case.looks();
    assert!(
        !case.answers("shop/part"),
        "it was confirmed as another one"
    );
}

/// A session deletes the project file of a folder, and the next confirmation gives the folder to the project
/// around it, so the person is told before.
#[test]
fn a_folder_that_the_next_confirmation_takes_from_its_project_is_told_with_where_it_goes() {
    let mut case = Case::new("folders-fall");
    for (folder, id, name) in [("shop/part", 1, "part"), ("beside", 2, "beside")] {
        let name = format!("name = \"{name}\"\n");
        case.work.project(folder, project(id), &name);
    }
    case.looks();
    let falls = |case: &mut Case| -> Vec<(PathBuf, String, Option<String>)> {
        let falls = declared(&mut case.hubbed).falls.into_iter();
        let told = falls.map(|one| {
            let to = one.to.map(|to| to.path);
            (PathBuf::from(one.folder), one.from.path, to)
        });
        told.collect()
    };
    assert_eq!(falls(&mut case), [], "nobody confirmed any rules");
    confirms(&mut case.hubbed, 1);
    assert_eq!(falls(&mut case), []);

    for folder in ["shop/part", "beside"] {
        case.work.remove(&format!("{folder}/.hive"));
    }
    case.looks();
    let path = |case: &Case, folder: &str| spelled(&case.work.path(folder)).expect("a path");
    let told = |case: &Case, to: Option<&str>| {
        let to = to.map(str::to_owned);
        [
            (path(case, "beside"), "beside".to_owned(), None),
            (path(case, "shop/part"), "part".to_owned(), to),
        ]
    };
    assert_eq!(falls(&mut case), told(&case, Some("shop")));
    assert!(
        !case.answers("shop/part"),
        "it was confirmed as another one"
    );
    // Whoever takes the folder away can make it again after the yes, so it falls there while it is gone too.
    case.work.remove("shop/part");
    assert_eq!(falls(&mut case), told(&case, Some("shop")));
    std::fs::create_dir_all(case.work.path("shop/part")).expect("a folder");
    assert_eq!(falls(&mut case), told(&case, Some("shop")));

    confirms(&mut case.hubbed, 2);
    assert_eq!(falls(&mut case), []);
    assert!(case.answers("shop/part"), "as the person was told");
    assert!(!case.answers("beside"));
}

/// The hash of the rules says nothing of the disk. So a confirmation counts only with the folders that fall as
/// they fall once it is taken, and one of a client that named none does not.
#[test]
fn a_confirmation_counts_only_where_the_folders_fall_as_the_person_read() {
    let mut case = Case::new("folders-fall-read");
    case.work
        .project("shop/part", project(1), "name = \"part\"\n");
    case.looks();
    confirms(&mut case.hubbed, 1);
    case.work.remove("shop/part/.hive");
    case.looks();
    let to = |read: &DeclaredRules| {
        let to = read
            .falls
            .iter()
            .map(|one| Some(one.to.as_ref()?.path.clone()));
        to.collect::<Vec<_>>()
    };
    // A file that no scan has read yet stands in the folder as the person looks, and is gone at the yes.
    case.work
        .project("shop/part", project(2), "name = \"other\"\n");
    let read = declared(&mut case.hubbed);
    assert_eq!(to(&read), [None]);
    case.work.remove("shop/part/.hive");
    let now = declared(&mut case.hubbed);
    assert_eq!(to(&now), [Some("shop".to_owned())]);
    assert_eq!(
        read.declared, now.declared,
        "the hash of the rules does not say it"
    );

    let as_read = read.confirmation().expect("a confirmation");
    let none_named = ConfirmRulesRequest {
        falls: None,
        ..as_read.clone()
    };
    for (n, request) in [(2, &as_read), (3, &none_named)] {
        let (status, body) = send(&mut case.hubbed, n, CONFIRM, &json!(request));
        assert_eq!(
            (status, &body["error"]),
            (409, &json!("command_conflict")),
            "{body}"
        );
        assert!(!case.answers("shop/part"));
    }
    let request = now.confirmation().expect("a confirmation");
    let (status, body) = send(&mut case.hubbed, 4, CONFIRM, &json!(request));
    assert_eq!(status, 202, "{body}");
    settles(&mut case.hubbed);
    assert!(case.answers("shop/part"));

    // Where none falls, one that names some is refused as well.
    let seen = declared(&mut case.hubbed)
        .confirmed
        .map(|given| given.event);
    let late = ConfirmRulesRequest { seen, ..request };
    let (status, body) = send(&mut case.hubbed, 5, CONFIRM, &json!(late));
    assert_eq!(status, 409, "{body}");
}

/// The drive of a folder that falls gave no answer in time. The confirmation is refused, also as it comes again, and confirms
/// nothing. No job asks the disk, so nobody else waits. The next one is taken once the drive is back.
#[test]
fn a_confirmation_is_refused_where_nobody_knows_a_folder_that_falls() {
    const WHERE: &str = "confirm in crates/hive/src/daemon/inbox/serve.rs";
    let mut case = Case::new("folders-fall-silent");
    case.work
        .project("shop/part", project(1), "name = \"part\"\n");
    case.looks();
    confirms(&mut case.hubbed, 1);
    case.work.remove("shop/part/.hive");
    case.looks();
    let read = declared(&mut case.hubbed);
    let request = json!(read.confirmation().expect("a confirmation"));
    assert!(!read.falls.is_empty(), "the premise");

    let (host, token) = (format!("127.0.0.1:{PORT}"), case.hubbed.token.clone());
    let body = request.to_string();
    for _ in 0..2 {
        let id = command(2);
        let hub = &mut case.hubbed.hub;
        let served = hub.serve_laid(
            &Request {
                method: "POST",
                path: CONFIRM,
                query: "",
                headers: &[
                    ("Host", &host),
                    ("Authorization", &token),
                    ("Hive-Command", id.as_str()),
                ],
                body: body.as_bytes(),
            },
            hub.since_now(),
            None,
            (Some(&Arc::new(Laid::Late)), AskedBefore::default()),
            (Ready::default(), &UNASKED),
        );
        let Ok(Served::Waits(waiting)) = served else {
            panic!("a confirmation is a job");
        };
        let answer = hub.answer_kept(waiting.kept_now());
        let said = String::from_utf8_lossy(&answer.body).into_owned();
        assert_eq!(answer.status, 422, "{said}: {WHERE}");
        assert!(said.contains("did not say in time"), "{said}: {WHERE}");
    }
    let still = declared(&mut case.hubbed);
    assert_eq!(still.confirmed, read.confirmed, "{WHERE}");
    let (status, body) = send(&mut case.hubbed, 3, CONFIRM, &request);
    assert_eq!(status, 202, "{body}");
}

/// Only a confirmation behind another one has the disk asked before the hub takes it, and only as many at once as may be: one
/// that hangs holds a thread, and the next one is refused at once.
#[test]
fn the_disk_is_asked_only_for_a_confirmation_that_may_take_a_folder() {
    const WHERE: &str = "Hub::reads_falls in crates/hive/src/daemon/hub.rs";
    let mut case = Case::new("folders-fall-asked");
    let (host, token) = (format!("127.0.0.1:{PORT}"), case.hubbed.token.clone());
    let with = [("Host", host.as_str()), ("Authorization", token.as_str())];
    let reads = |hub: &Hub<hive_store::contract::MemoryStore>,
                 method: &str,
                 path: &str,
                 headers: &[(&str, &str)]| {
        hub.reads_falls(&hive_api::contract::door::Asked {
            method,
            path,
            headers,
        })
    };
    case.work
        .project("shop/part", project(1), "name = \"part\"\n");
    case.looks();
    let none = reads(&case.hubbed.hub, "POST", CONFIRM, &with);
    assert!(none.is_none(), "nothing is confirmed yet: {WHERE}");
    confirms(&mut case.hubbed, 1);
    case.work.remove("shop/part/.hive");
    case.looks();
    let hub = &case.hubbed.hub;
    for (method, path, headers) in [
        ("POST", CONFIRM, &with[..1]),
        ("GET", "/v1/inbox/rules/declared", &with[..]),
        ("GET", CONFIRM, &with[..]),
    ] {
        let none = reads(hub, method, path, headers);
        assert!(none.is_none(), "{method} {path}: {WHERE}");
    }
    let one = || reads(hub, "POST", CONFIRM, &with).expect("a folder falls");
    let mut under_way: Vec<_> = (0..MOST_UNDER_WAY).map(|_| one()).collect();
    assert!(matches!(one().read(), Laid::Late), "{WHERE}");
    under_way.pop();
    let read = one().read();
    let falls = read.falls().expect("they are asked for");
    assert_eq!(falls.len(), 1, "{WHERE}");

    // One whose disk gives no answer counts until it does.
    let (began, begins) = mpsc::channel();
    let (go, goes) = mpsc::channel();
    let mut hangs = one();
    hangs.places = Arc::new(Hangs {
        began: Mutex::new(began),
        goes: Mutex::new(goes),
    });
    let reader = std::thread::spawn(move || hangs.read());
    let begun = begins.recv_timeout(WITHIN);
    begun.expect("the disk is asked");
    assert!(matches!(one().read(), Laid::Late), "{WHERE}");
    drop(go);
    let read = reader.join().expect("it ends");
    assert_eq!(read.falls().map(<[_]>::len), Some(1), "{WHERE}");
    assert!(one().read().falls().is_some(), "{WHERE}");
}

/// How long a test waits for another thread at most.
const WITHIN: std::time::Duration = std::time::Duration::from_secs(60);

/// The folders of the disk, which gives its first answer once the test lets it.
struct Hangs {
    began: Mutex<mpsc::Sender<()>>,
    goes: Mutex<mpsc::Receiver<()>>,
}

impl Resolve for Hangs {
    fn system(&self) -> System {
        Disk.system()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        let _ = (self.began.lock()).map(|began| began.send(()));
        let _ = (self.goes.lock()).map(|goes| goes.recv_timeout(WITHIN));
        Disk.resolve(folder)
    }

    fn stands(&self, path: &str) -> Stands {
        Resolve::stands(&Disk, path)
    }
}

/// What the files declare with a project in the folder `shop/part` of a case, and once its file is gone, with the folders of the case.
pub(crate) fn a_folder_that_falls(name: &str) -> (impl Sized, [Arc<Declares>; 2]) {
    let work = Work::new(name);
    std::fs::create_dir_all(work.path("shop/.git")).expect("a repository");
    work.project("shop", project(2), "name = \"shop\"\n");
    work.project("shop/part", project(1), "name = \"part\"\n");
    let with = work.declares(RULES, &[]);
    work.remove("shop/part/.hive");
    let without = work.declares(RULES, &[]);
    (work, [with, without])
}

/// The disk may take long, so nobody asks it for these folders under the lock of the hub.
#[test]
fn the_folders_that_fall_are_asked_for_beside_the_lock() {
    let mut case = Case::new("folders-fall-beside");
    confirms(&mut case.hubbed, 1);
    let host = format!("127.0.0.1:{PORT}");
    let token = case.hubbed.token.clone();
    let served = case.hubbed.hub.serve(&Request {
        method: "GET",
        path: "/v1/inbox/rules/declared",
        query: "",
        headers: &[("Host", &host), ("Authorization", &token)],
        body: b"",
    });
    assert!(matches!(served, Served::Aside(..)));
}

#[test]
fn a_new_worktree_is_covered_where_both_links_agree_and_one_that_goes_stops_nothing() {
    let mut case = Case::new("folders-worktree");
    confirms(&mut case.hubbed, 1);
    case.hubbed.hub.folders_were_read();
    let shown = declared(&mut case.hubbed).declared;
    let run = case.project;
    for folder in ["one", "forged"] {
        case.work.project(folder, run, "name = \"shop\"\n");
    }
    case.work.worktree("one");
    let link = std::fs::read_to_string(case.work.path("one/.git")).expect("the link");
    case.work.write("forged/.git", &link);
    case.looks();
    assert!(case.answers("one"));
    assert!(
        !case.answers("forged"),
        "a folder with the link of another worktree has the confirmed rules"
    );
    case.work.remove("forged");
    case.looks();
    assert_eq!(declared(&mut case.hubbed).declared, shown);
    case.work.remove("one");
    case.work.remove("shop/.git/worktrees/one");
    case.looks();
    assert!(case.answers("shop"), "a worktree that goes stops nothing");
    let said = case.said();
    assert!(!said.contains("does not load"), "{said}");
}

/// The person moves the project in a worktree that they were never asked about, and a session brings the
/// old file back there.
#[test]
fn a_project_that_moves_in_a_covered_worktree_ends_its_rules_until_they_are_confirmed_again() {
    let mut case = Case::new("folders-moved");
    let run = case.project;
    confirms(&mut case.hubbed, 1);
    case.work.worktree("one");
    for (n, id, name) in [(2, run, "other"), (3, project(3), "shop")] {
        case.work.project("one", run, "name = \"shop\"\n");
        case.looks();
        assert!(case.answers("one") && case.answers("shop"), "the premise");
        let lapses = of_kind(&case.hubbed, "needs_you.rules_lapsed").len();
        let file = format!("name = \"{name}\"\n");
        case.work.project("one", id, &file);
        case.looks();
        assert!(!case.answers("one") && !case.answers("shop"), "{file}");
        let now = of_kind(&case.hubbed, "needs_you.rules_lapsed").len();
        assert_eq!(now, lapses + 1, "the log names the lapse");
        case.work.project("one", run, "name = \"shop\"\n");
        case.looks();
        assert!(
            !case.answers("one") && !case.answers("shop"),
            "a project that was moved is answered again by its old file: {file}"
        );
        assert!(!case.restarted(RULES).answers("shop"), "over a restart");
        confirms(&mut case.hubbed, n);
        assert!(case.answers("one") && case.answers("shop"));
    }
}

/// Two branches of one repository each made their own project file. The person is shown both beside each
/// other, and the yes holds, also over a restart, until one of the two folders says something else.
#[test]
fn two_branches_with_a_project_each_are_named_beside_each_other_and_the_yes_holds() {
    let mut case = Case::new("folders-branches");
    case.work.worktree("one");
    case.work.project("one", project(3), "name = \"site\"\n");
    case.looks();
    confirms(&mut case.hubbed, 1);
    let shown = declared(&mut case.hubbed);
    let beside = |path: &str| {
        let of = shown.projects.iter().find(|one| one.says.path == path);
        let others = &of.expect("a project").says.others;
        let others = others.iter().map(|one| {
            let common = one.repository.as_ref().map(|of| PathBuf::from(&of.common));
            (
                PathBuf::from(&one.folder),
                one.path.clone(),
                one.project,
                common,
            )
        });
        others.collect::<Vec<_>>()
    };
    let (shop, one) = (case.work.path("shop"), case.work.path("one"));
    let common = Some(case.work.path("shop/.git"));
    assert_eq!(
        beside("shop"),
        [(one, "site".to_owned(), project(3), common)]
    );
    assert_eq!(
        beside("site"),
        [(shop, "shop".to_owned(), case.project, None)]
    );
    case.looks();
    assert!(case.answers("shop"), "the yes ends at the next look");
    let mut again = case.restarted(RULES);
    assert!(again.answers("shop"), "the yes ends at the next start");
    case.work.project("shop", project(3), "name = \"site\"\n");
    case.looks();
    assert!(!case.answers("shop"));
    case.work.project("shop", case.project, "name = \"shop\"\n");
    case.looks();
    assert!(
        !case.answers("shop"),
        "the folder of the one was turned to the other"
    );
    assert!(!of_kind(&case.hubbed, "needs_you.rules_lapsed").is_empty());
}

/// A file may name a folder by a link. What is confirmed names the folder itself, and it stands there as
/// it did when a file from elsewhere claims the project for a while.
#[test]
fn a_project_with_a_folder_that_its_file_names_by_a_link_has_not_moved() {
    let mut case = Case::new("folders-by-a-link");
    let run = case.project;
    std::fs::create_dir_all(case.work.path("apart")).expect("a folder");
    let linked = case.work.path("linked");
    place::tests::link(&case.work.path("apart"), &linked);
    let names = format!(
        "name = \"shop\"\n\n[[workspace]]\npath = '{}'\n",
        linked.display()
    );
    case.work.project("shop", run, &names);
    case.looks();
    confirms(&mut case.hubbed, 1);
    assert!(case.answers("shop") && case.answers("apart"), "the premise");
    case.work.project("forged", run, "name = \"other\"\n");
    case.looks();
    case.work.remove("forged");
    case.looks();
    assert!(case.answers("shop") && case.answers("apart"));
}

/// A file may name a folder that does not stand yet, behind a link that does. The person is shown where it
/// would come, and no rule answers there once it came.
#[test]
fn a_folder_that_is_to_come_is_shown_where_the_link_above_it_leads() {
    let mut case = Case::new("folders-to-come");
    let run = case.project;
    std::fs::create_dir_all(case.work.path("apart")).expect("a folder");
    let linked = case.work.path("linked");
    place::tests::link(&case.work.path("apart"), &linked);
    let to_come = linked.join("deep").display().to_string();
    let names = format!("name = \"shop\"\n\n[[workspace]]\npath = '{to_come}'\n");
    case.work.project("shop", run, &names);
    case.looks();
    confirms(&mut case.hubbed, 1);
    let shown = declared(&mut case.hubbed);
    let mut folders = shown.projects[0].says.folders.iter();
    let deep = case.work.path("apart/deep");
    let folder = folders.find(|one| Path::new(&one.folder) == deep);
    assert!(!folder.expect("the folder is shown").stands);
    std::fs::create_dir_all(&deep).expect("the folder comes");
    case.looks();
    assert!(!case.answers("apart/deep"));
    assert!(case.answers("shop"), "the premise");
}

/// A folder that the person saw as one to come may come as a link into a worktree of the project, in which the
/// rules answer. None answers there from then on, as none does in a folder that came. That it was to come
/// stands in what they confirmed alone: what the files declare now says that it stands.
#[test]
fn a_folder_that_came_as_a_link_is_known_by_what_was_confirmed() {
    let mut case = Case::new("folders-came");
    let run = case.project;
    let to_come = case.work.path("apart");
    let names = format!(
        "name = \"shop\"\n\n[[workspace]]\npath = '{}'\n",
        to_come.display()
    );
    case.work.project("shop", run, &names);
    case.looks();
    confirms(&mut case.hubbed, 1);
    case.work.worktree("one");
    case.work.project("one", run, &names);
    case.looks();
    assert!(case.answers("one") && case.answers("shop"), "the premise");
    place::tests::link(&case.work.path("one"), &to_come);
    case.looks();
    assert!(!case.answers("one"));
    assert!(case.answers("shop"), "the premise");
}

/// A session can make a repository in any folder of its worktree. The worktree lies in the confirmed
/// folder and lost its project file, so the person is asked in it, and the repository hides neither.
#[test]
fn a_repository_that_a_session_makes_in_a_worktree_does_not_hide_the_worktree() {
    let mut case = Case::new("folders-made-inside");
    confirms(&mut case.hubbed, 1);
    case.work.worktree("shop/trees/one");
    let inside = "shop/trees/one/src";
    std::fs::create_dir_all(case.work.path(inside)).expect("a folder");
    case.looks();
    assert!(case.answers("shop/trees"), "the premise");
    assert!(!case.answers(inside), "the premise");
    let git = case.work.path(inside).join(".git");
    std::fs::create_dir(&git).expect("a folder");
    assert!(!case.answers(inside), "a repository hides the worktree");
    std::fs::remove_dir(&git).expect("it goes");
    case.work
        .write(&format!("{inside}/.git"), "gitdir: nowhere\n");
    assert!(!case.answers(inside), "a link that does not read hides it");
    // The repository says nothing of the worktree any more, and its own link still does.
    case.work.remove("shop/.git/worktrees/one");
    assert!(!case.answers(inside), "the link back is spoilt");
    std::fs::remove_file(case.work.path("shop/trees/one/.git")).expect("it goes");
    assert!(case.answers(inside), "the limit that the page names");
}

/// Every worktree of a repository without a checkout stands with the one that the person confirmed. That
/// one says nothing of the others once it left the repository, also before the daemon looks again.
#[test]
fn a_worktree_asks_once_the_confirmed_folder_left_their_repository() {
    let mut case = Case::new("folders-left");
    let run = case.project;
    case.work.remove("shop");
    case.work.worktree_of("store.git", "one");
    case.work.project("one", run, "name = \"shop\"\n");
    case.looks();
    confirms(&mut case.hubbed, 1);
    case.work.worktree_of("store.git", "two");
    case.work.project("two", run, "name = \"shop\"\n");
    case.looks();
    assert!(case.answers("one") && case.answers("two"));
    let link = case.work.path("one").join(".git");
    std::fs::remove_file(&link).expect("the link goes");
    std::fs::create_dir_all(&link).expect("a repository of its own");
    assert!(
        !case.answers("two"),
        "a worktree is answered by the confirmation of a folder that does not lie in its repository"
    );
    case.looks();
    assert!(!case.answers("two"));
    assert!(
        case.answers("one"),
        "the confirmed folder is known by its path"
    );
    case.work.remove("one/.git");
    case.work.worktree_of("store.git", "one");
    case.looks();
    assert!(case.answers("two"), "it came back into the repository");
}

/// An asking rule may stand in a folder that nobody can read.
#[test]
fn a_confirmed_folder_that_does_not_load_stops_the_rules_in_its_project_and_is_told_once() {
    let mut case = Case::new("folders-gone");
    let run = case.project;
    case.work.project("shop", project(1), "name = \"top\"\n");
    case.work
        .project("shop/part", run, "name = \"part\"\nparent = \"top\"\n");
    case.work.project("second", project(1), "name = \"top\"\n");
    case.work.project("apart", project(4), "name = \"apart\"\n");
    case.looks();
    confirms(&mut case.hubbed, 1);
    case.hubbed.hub.folders_were_read();
    assert!(case.answers("shop/part"));
    let second = case.work.path("second").display().to_string();
    let told = |case: &mut Case| {
        let of = |line: &&str| line.contains(&second) && line.contains("does not load");
        case.said().lines().filter(of).count()
    };
    for broken in [false, true] {
        if broken {
            case.work.write("second/.hive/project.toml", "id = ");
        } else {
            case.work.remove("second");
        }
        let before = told(&mut case);
        case.looks();
        assert!(
            !case.answers("shop/part"),
            "a rule answers below a project of which a folder does not load"
        );
        assert_eq!(told(&mut case), before + 1);
        case.looks();
        assert_eq!(told(&mut case), before + 1, "it is said once");
        let shown = declared(&mut case.hubbed);
        let not_loaded = |path: &str| {
            let mut of = shown.projects.iter();
            let of = of.find(|one| one.says.path == path).expect("a project");
            of.not_loaded.clone()
        };
        // The file is what the person mends, where one is there.
        let named = not_loaded("top").expect("a folder or a file");
        let rest = named.strip_prefix(&second).expect("the second one");
        assert_eq!(rest.ends_with("project.toml"), broken, "{named}");
        assert_eq!(rest.is_empty(), !broken, "{named}");
        assert_eq!((not_loaded("top/part"), not_loaded("apart")), (None, None));
        assert!(of_kind(&case.hubbed, "needs_you.rules_lapsed").is_empty());
        assert_eq!(
            case.hubbed.hub.folders_to_load(),
            Some(vec![case.work.path("second")])
        );
        case.work.project("second", project(1), "name = \"top\"\n");
        case.looks();
        assert!(case.answers("shop/part"), "the person brought it back");
    }
    // Or the person confirms the rules without it.
    case.work.remove("second");
    case.looks();
    confirms(&mut case.hubbed, 2);
    assert!(case.answers("shop/part"));
}

/// A file that does not read belongs to a project by where it lies: also in a worktree, and also where the daemon
/// started after the file broke. A rule that asks may stand there, so no rule answers in the project.
#[test]
fn a_worktree_whose_files_do_not_read_stops_its_project_also_after_a_new_start() {
    let mut case = Case::new("folders-unread");
    let id = case.project;
    case.work.worktree("one");
    case.work.project("one", id, "name = \"shop\"\n");
    case.looks();
    confirms(&mut case.hubbed, 1);
    case.hubbed.hub.folders_were_read();
    assert!(case.answers("shop") && case.answers("one"));
    // Each look of the case is that of a registry that never read the files before.
    case.work.write("one/.hive/project.toml", "id = ");
    case.looks();
    case.hubbed.hub.folders_were_read();
    assert!(!case.answers("shop") && !case.answers("one"));
    let shown = declared(&mut case.hubbed);
    let shop = shown.projects.iter().find(|one| one.says.project == id);
    let named = shop.and_then(|one| one.not_loaded.clone());
    let named = PathBuf::from(named.expect("the file is named"));
    assert_eq!(named, case.work.path("one/.hive/project.toml"));
    case.work.project("one", id, "name = \"shop\"\n");
    case.looks();
    case.hubbed.hub.folders_were_read();
    assert!(case.answers("shop") && case.answers("one"));
}

/// The registry of a daemon that runs keeps what a file said last while it does not read. That is not
/// what stands there now, so the folder is read again.
#[test]
fn what_a_file_said_before_it_broke_loads_no_folder() {
    let mut case = Case::new("folders-kept");
    let id = case.project;
    case.work.project("second", id, "name = \"shop\"\n");
    case.looks();
    confirms(&mut case.hubbed, 1);
    let disk = hive_registry::file::Disk;
    let kinds = hive_registry::kinds::every();
    let mut registry = hive_registry::registry::Registry::new(kinds, &case.work.path("home"));
    registry.load(&disk, Timestamp::MIN);
    for checkout in ["shop", "second"] {
        registry.add_repository(&case.work.path(checkout), &disk);
    }
    case.work.write("second/.hive/project.toml", "id = ");
    let broken = registry.scan(&disk, registry.next_scan());
    assert!(broken.is_some(), "the scan sees the file");
    let snapshot = registry.current();
    let claims = hive_registry::kinds::inbox::claims(&snapshot);
    assert_eq!(claims.len(), 2, "what it said last is kept");
    let unfiled = ProjectId::new(Timestamp::MIN, [0; RANDOM_BYTES]);
    let files = Arc::new(Declares::of(&snapshot, unfiled, &Disk));
    case.hubbed.hub.define_standing(files);
    settles(&mut case.hubbed);
    let second = case.work.path("second");
    assert_eq!(case.hubbed.hub.folders_to_load(), Some(vec![second]));
    assert!(!case.answers("shop") && !case.answers("second"));
}

/// A session can write thousands of folders into its project file, each with a path of thousands of names. The
/// daemon looks at them by itself.
#[test]
fn a_file_of_long_paths_takes_few_asks() {
    const LONG: usize = 8;
    let mut case = Case::new("folders-long");
    confirms(&mut case.hubbed, 1);
    case.hubbed.hub.folders_were_read();
    assert!(case.answers("shop"), "the premise");
    let apart = case.work.path("apart").display().to_string();
    let named = |n: usize| {
        let deep = "/n".repeat(15_000 + n);
        format!("\n[[workspace]]\npath = '{apart}{deep}'\n")
    };
    let dotted = format!("\n[[workspace]]\npath = '{apart}/./one//two'\n");
    let names: String = (0..LONG).map(named).chain([dotted]).collect();
    let id = case.project;
    case.work
        .project("shop", id, &format!("name = \"shop\"\n{names}"));
    let watched = place::tests::Watched::default();
    let files = case.work.declares_on(&watched, RULES, &[]);
    let asked: Vec<PathBuf> = watched.asked().into_iter().map(PathBuf::from).collect();
    let looked: Vec<PathBuf> = (watched.looked_at().into_iter().map(PathBuf::from)).collect();
    for asked in [&asked, &looked] {
        let once: BTreeSet<&PathBuf> = asked.iter().collect();
        assert_eq!(once.len(), asked.len(), "one is asked for twice: {asked:?}");
    }
    // Each path is walked from its root as far as a folder stands, and no folder stands at the first name here.
    assert!(
        looked.contains(&case.work.path("apart")),
        "the premise: {looked:?}"
    );
    assert!(!looked.contains(&case.work.path("apart/n")), "{looked:?}");
    let all = asked.len() + looked.len();
    assert!(all <= 80, "{all} asks");
    let asked = [asked, looked].concat();
    for path in &asked {
        let as_spelled = spelled(path).expect("a path that a file may hold");
        assert_eq!(as_spelled.as_os_str(), path.as_os_str());
    }
    assert_eq!(
        files,
        case.files(RULES),
        "the premise: the disk says the same"
    );
    case.looks();
    case.hubbed.hub.folders_were_read();
    let shown = declared(&mut case.hubbed);
    assert_eq!(shown.confirmation(), None, "no form holds as much");
    assert!(
        case.answers("shop"),
        "what was confirmed stands as it stood"
    );
}

/// A project file may hold a path that does not say where it begins. The daemon would find it below the
/// folder that it was started in, so nobody asks for it, and it opens no folder there.
#[test]
fn a_path_that_does_not_say_where_it_begins_opens_no_folder() {
    let mut case = Case::new("folders-relative");
    let names = "name = \"shop\"\n\n[[workspace]]\npath = 'src'\n\n[[workspace]]\npath = 'C:src'\n";
    let id = case.project;
    case.work.project("shop", id, names);
    let watched = place::tests::Watched::default();
    case.work.declares_on(&watched, RULES, &[]);
    let asked = watched.all_asked();
    assert!(!asked.is_empty(), "the premise");
    let whole = |path: &String| Path::new(path).is_absolute();
    assert!(asked.iter().all(whole), "{asked:?}");
    case.looks();
    let shown = format!("{:?}", declared(&mut case.hubbed));
    assert!(
        shown.contains("\"src\""),
        "the premise, the file loads: {shown}"
    );
    confirms(&mut case.hubbed, 1);
    case.hubbed.hub.folders_were_read();
    assert!(case.answers("shop"));
    let started_in = std::env::current_dir().expect("the folder of the test");
    let below = started_in.join("src").into_os_string().into_string();
    assert!(!case.answers(&below.expect("a text")));
}

/// Whoever writes a project file may name any machine in it, and the daemon would connect to that one. The
/// file counts as one that does not read, so no rule answers in its project until it is mended.
#[cfg(windows)]
#[test]
fn a_file_that_names_a_folder_on_another_machine_stops_its_project_and_nobody_asks_for_it() {
    let mut case = Case::new("folders-elsewhere");
    confirms(&mut case.hubbed, 1);
    case.hubbed.hub.folders_were_read();
    assert!(case.answers("shop"), "the premise");
    let id = case.project;
    let names = "name = \"shop\"\n\n[[workspace]]\npath = \"//server.invalid/share/shop\"\n";
    case.work.project("shop", id, names);
    let watched = place::tests::Watched::default();
    case.work.declares_on(&watched, RULES, &[]);
    let asked = watched.all_asked();
    assert!(!asked.is_empty(), "the premise: the folders of this node");
    let there = asked.iter().find(|path| path.contains("server"));
    assert_eq!(there, None);
    case.looks();
    case.hubbed.hub.folders_were_read();
    assert!(!case.answers("shop"));
    let shown = declared(&mut case.hubbed);
    let named = shown.projects[0].not_loaded.clone().expect("a file");
    assert!(named.ends_with("project.toml"), "{named}");
    case.work.project("shop", id, "name = \"shop\"\n");
    case.looks();
    case.hubbed.hub.folders_were_read();
    assert!(case.answers("shop"), "the file is mended");
}

/// A folder that a file elsewhere names, and that has a file of its own by now which nobody read yet, may
/// say anything.
#[test]
fn a_named_folder_with_a_file_that_is_not_read_yet_does_not_load() {
    let mut case = Case::new("folders-named");
    let id = case.project;
    std::fs::create_dir_all(case.work.path("apart")).expect("a folder");
    let apart = case.work.path("apart");
    let names = format!(
        "name = \"shop\"\n\n[[workspace]]\npath = '{}'\n",
        apart.display()
    );
    case.work.project("shop", id, &names);
    case.looks();
    confirms(&mut case.hubbed, 1);
    case.hubbed.hub.folders_were_read();
    assert!(case.answers("shop") && case.answers("apart"));
    case.work.project("apart", project(4), "name = \"apart\"\n");
    let files = case.work.declares(RULES, &["apart"]);
    case.hubbed.hub.define_standing(files);
    settles(&mut case.hubbed);
    assert_eq!(case.hubbed.hub.folders_to_load(), Some(vec![apart]));
    assert!(!case.answers("shop") && !case.answers("apart"));
}

/// Two files that give one path to two ids leave both out of the tree. The person is told which file
/// does it.
#[test]
fn a_file_from_elsewhere_that_claims_a_confirmed_project_is_named() {
    let mut case = Case::new("folders-claim");
    confirms(&mut case.hubbed, 1);
    case.hubbed.hub.folders_were_read();
    case.work.project("forged", project(5), "name = \"shop\"\n");
    case.looks();
    assert!(!case.answers("shop") && !case.answers("forged"));
    let file = case.work.path("forged").join(".hive").join("project.toml");
    let file = file.display().to_string();
    let shown = declared(&mut case.hubbed);
    let here = shown.projects.iter().map(|one| one.claimed_by.clone());
    let gone = shown.gone_projects.iter().map(|one| one.claimed_by.clone());
    assert!(
        here.chain(gone)
            .any(|by| by.as_deref() == Some(file.as_str()))
    );
    let said = case.said();
    assert!(said.contains(&file), "{said}");
    case.work.remove("forged");
    case.looks();
    assert!(case.answers("shop"), "the claim is gone");
}

/// A folder that is replaced by a link to another one is not the folder that was confirmed.
#[test]
fn a_link_in_the_place_of_a_confirmed_folder_asks() {
    let mut case = Case::new("folders-link");
    confirms(&mut case.hubbed, 1);
    std::fs::rename(case.work.path("shop"), case.work.path("moved")).expect("it moves");
    place::tests::link(&case.work.path("moved"), &case.work.path("shop"));
    assert!(!case.answers("shop"), "before the daemon looked again");
    case.looks();
    assert!(!case.answers("shop"));
    assert!(!case.answers("moved"));
}

/// Both checkouts of a project may declare a rule of one name, and each that asks is in force.
/// What makes Hive answer more waits for the person, and so does what makes it ask less.
#[test]
fn a_confirmed_folder_that_declares_another_project_answers_nothing_and_goes_on_asking() {
    let mut case = Case::new("folders-another");
    let run = case.project;
    let own = "[[rule]]\nname = \"own\"\nask = { patterns = [\"one\"] }\n";
    case.work.write("shop/.hive/inbox.toml", own);
    case.looks();
    confirms(&mut case.hubbed, 1);
    assert!(case.answers("shop"));
    let standing = case.hubbed.hub.standing();
    let mut declared = standing.declared().iter().map(|(rule, _)| rule);
    let own = declared.find(|rule| rule.name.as_str() == "own");
    let own = own.expect("the rule is in force").clone();
    let holds = |case: &Case| case.hubbed.hub.standing().holds(&own, run);
    assert!(holds(&case), "the rule asks in its project");
    case.work.project("shop", project(9), "name = \"shop\"\n");
    case.looks();
    assert!(!case.answers("shop"), "another project stands there now");
    assert!(
        holds(&case),
        "a session takes a confirmed rule that asks out of force with the id of its project"
    );
    confirms(&mut case.hubbed, 2);
    assert!(!holds(&case), "the person saw that it holds elsewhere now");
}

#[test]
fn two_checkouts_with_a_rule_of_one_name_both_ask() {
    let mut case = Case::new("folders-names");
    let run = case.project;
    case.work.project("second", run, "name = \"shop\"\n");
    for (folder, pattern) in [("shop", "one"), ("second", "two")] {
        let rule = format!("[[rule]]\nname = \"same\"\nask = {{ patterns = [\"{pattern}\"] }}\n");
        case.work
            .write(&format!("{folder}/.hive/inbox.toml"), &rule);
    }
    case.looks();
    confirms(&mut case.hubbed, 1);
    let names = ["half-an-hour", "never-quietly", "same", "same"];
    assert_eq!(in_force(&mut case.hubbed), names);
    let shown = declared(&mut case.hubbed);
    let files: Vec<&String> = shown.rules.iter().map(|rule| &rule.says.file).collect();
    assert_ne!(files[2], files[3]);
    // One of them takes its own out: it goes on asking until the person confirms that.
    case.work.write("second/.hive/inbox.toml", "");
    case.looks();
    let standing = case.hubbed.hub.standing();
    let same = standing.names().into_iter().filter(|name| *name == "same");
    assert_eq!(same.count(), 2);
}

/// A project file may name a folder of this node that is a link to another machine, and the text of its path does
/// not say so. The daemon would connect to that machine, whether the setting is on or off.
#[test]
fn nobody_asks_for_a_folder_that_a_file_names_by_a_link_to_another_machine() {
    let case = Case::new("folders-link-away");
    let data = case.work.path("shop/data");
    for named in [data.clone(), data.join("part")] {
        let names = format!(
            "name = \"shop\"\n\n[[workspace]]\npath = '{}'\n",
            named.display()
        );
        case.work.project("shop", case.project, &names);
        let watched = place::tests::Watched::with_links_away(from_ref(&data));
        let files = case.work.declares_on(&watched, RULES, &[]);
        assert_eq!(watched.asked_elsewhere(), Vec::<String>::new());
        let folders = &files.list().projects[0].folders;
        let folders = folders
            .iter()
            .map(|one| (PathBuf::from(&one.folder), one.stands));
        let folders: Vec<_> = folders.collect();
        assert_eq!(folders, [(case.work.path("shop"), true), (named, false)]);
    }
}

/// What a tick has the hub do under its lock, and the job after it.
fn ticks(case: &mut Case) {
    if let Some(waiting) = case.hubbed.hub.fall_due() {
        case.hubbed.hub.fell_due(waiting.kept_now());
    }
}

fn is_open(case: &Case, item: NeedsYouId) -> bool {
    matches!(stands(&case.hubbed, item), State::Open)
}

/// The person confirms one more folder for a rule that answers already. What was asked there waited as theirs, so
/// they see it for the time of a rule that comes into force, and what was asked in the folder from before goes on.
#[test]
fn what_was_asked_in_a_folder_that_a_confirmation_adds_is_seen_before_a_rule_takes_it() {
    let mut case = Case::new("folders-added");
    confirms(&mut case.hubbed, 1);
    case.work.project("two", case.project, "name = \"shop\"\n");
    case.looks();
    let (added, before) = (case.asks("two"), case.asks("shop"));
    assert!(!case.is_taken(added), "nobody confirmed the folder");
    assert!(!is_open(&case, before), "the premise");
    let (late, before) = (case.asks("two"), case.asks("shop/src"));
    case.clock.advance(ms(29 * 60_000));
    confirms(&mut case.hubbed, 2);
    ticks(&mut case);
    assert!(is_open(&case, added), "its folder was just confirmed");
    assert!(is_open(&case, before), "its wait is not over");
    // The list says when a rule takes each, also where the wait of the item alone ends before.
    for (item, minutes) in [(added, 15), (late, 15), (before, 1)] {
        let (status, says) = get(&mut case.hubbed, &format!("/v1/inbox/{item}"));
        assert_eq!(status, 200, "{says}");
        let at = case.clock.now().checked_add(ms(minutes * 60_000));
        let at = at.expect("a time").to_string();
        assert!(says.to_string().contains(&at), "{minutes} minutes: {says}");
    }
    case.clock.advance(ms(60_000));
    ticks(&mut case);
    assert!(!is_open(&case, before), "nothing keeps it for longer");
    case.clock.advance(ms(13 * 60_000));
    ticks(&mut case);
    assert!(is_open(&case, added) && is_open(&case, late), "fourteen");
    case.clock.advance(ms(60_000));
    ticks(&mut case);
    assert!(!is_open(&case, added) && !is_open(&case, late), "fifteen");
}

/// The list names a project inside a confirmed folder, and no rule of the one around it answers there. Once a
/// confirmation names it no more, the folder around it covers what was asked there, though it was listed before.
#[test]
fn what_was_asked_in_a_project_that_a_confirmation_names_no_more_is_seen_first_as_well() {
    let mut case = Case::new("folders-inside-gone");
    case.work
        .project("shop/part", project(2), "name = \"part\"\n");
    case.looks();
    confirms(&mut case.hubbed, 1);
    let inside = case.asks("shop/part");
    assert!(!case.is_taken(inside), "it is another project");
    case.work.remove("shop/part/.hive");
    case.looks();
    assert!(!case.is_taken(inside), "the list names the project there");
    confirms(&mut case.hubbed, 2);
    case.clock.advance(ms(14 * 60_000));
    ticks(&mut case);
    assert!(is_open(&case, inside), "fourteen minutes");
    case.clock.advance(ms(60_000));
    ticks(&mut case);
    assert!(!is_open(&case, inside), "fifteen minutes");
}

/// The same where that project is the one of another branch, in a worktree that lies elsewhere: the list names it
/// beside the project of the repository, which covers the worktree once its file says so.
#[test]
fn what_was_asked_in_a_worktree_of_another_branch_is_seen_first_once_no_list_names_its_project() {
    let mut case = Case::new("folders-branch-gone");
    case.work.worktree("one");
    case.work.project("one", project(3), "name = \"site\"\n");
    case.looks();
    confirms(&mut case.hubbed, 1);
    let there = case.asks("one");
    assert!(!case.is_taken(there), "it is another project");
    case.work.remove("one/.hive");
    case.looks();
    // The look starts the time of the rules anew, so the confirmation comes later than it.
    assert!(!case.is_taken(there), "nothing declares a project there");
    confirms(&mut case.hubbed, 2);
    case.work.project("one", case.project, "name = \"shop\"\n");
    case.looks();
    case.clock.advance(ms(14 * 60_000));
    ticks(&mut case);
    assert!(is_open(&case, there), "fourteen minutes");
    case.clock.advance(ms(60_000));
    ticks(&mut case);
    assert!(!is_open(&case, there), "fifteen minutes");
}

/// A worktree that the list does not name stands with the folder of its project in the same repository. Where that
/// one was added, so was the worktree, also one that lies in a folder of the list from before.
#[test]
fn a_worktree_counts_as_added_with_the_folder_beside_which_it_stands() {
    let mut case = Case::new("folders-added-worktree");
    confirms(&mut case.hubbed, 1);
    std::fs::create_dir_all(case.work.path("two/.git")).expect("a repository");
    case.work.project("two", case.project, "name = \"shop\"\n");
    case.looks();
    confirms(&mut case.hubbed, 2);
    case.clock.advance(ms(60 * 60_000));
    case.work.worktree_of("two/.git", "three");
    case.work
        .project("three", case.project, "name = \"shop\"\n");
    case.looks();
    let item = case.asks("three");
    assert!(
        case.is_taken(item),
        "the premise: it stands beside the folder"
    );

    for three in ["three", "shop/part"] {
        let mut case = Case::new("folders-added-worktree-late");
        confirms(&mut case.hubbed, 1);
        case.work.worktree_of("two/.git", three);
        case.work.project(three, case.project, "name = \"shop\"\n");
        case.looks();
        let item = case.asks(three);
        assert!(
            !case.is_taken(item),
            "{three}: no folder of its repository is confirmed"
        );
        // The list that the person confirms next names the other folder of that repository alone.
        case.work.project("two", case.project, "name = \"shop\"\n");
        let files = case.work.declares(RULES, &[three]);
        case.hubbed.hub.define_standing(files);
        confirms(&mut case.hubbed, 2);
        case.looks();
        case.clock.advance(ms(14 * 60_000));
        ticks(&mut case);
        assert!(is_open(&case, item), "{three}: fourteen minutes");
        case.clock.advance(ms(60_000));
        ticks(&mut case);
        assert!(!is_open(&case, item), "{three}: fifteen minutes");
    }
}

/// While Hive compares changed files with what was confirmed no rule answers, also not in a job that the tick
/// handed off before they came.
#[test]
fn a_job_reads_no_folder_while_the_rules_are_held() {
    let mut case = Case::new("folders-held");
    confirms(&mut case.hubbed, 1);
    case.asks("shop");
    case.clock.advance(ms(45 * 60_000));
    let handed = case.hubbed.hub.inbox().expect("the setting is on");
    handed.standing.hold(true);
    assert_eq!(taken_by(&case, &handed.standing), 0);
    handed.standing.hold(false);
    assert_eq!(taken_by(&case, &handed.standing), 1, "the premise");
}

/// How many items the rules `standing` take now, asked as the job of the tick asks them.
fn taken_by(case: &Case, standing: &crate::daemon::inbox::Standing) -> usize {
    let hub = &case.hubbed.hub;
    let followers = hub.projections();
    let inbox = super::super::one_of::<Inbox>(&followers);
    let around = crate::daemon::inbox::Around {
        node: hub.installation.node,
        clock: case.clock.as_ref(),
        entropy: hub.entropy.as_ref(),
        sanitizer: &Clean,
    };
    let standing = (standing, super::super::tree_of(&followers));
    let now = (case.clock.now(), Looked(None));
    let taken = crate::daemon::inbox::rule_takes(inbox, standing, now, &around);
    taken.expect("the rules are asked").len()
}

/// A job may wait behind others for the writer. The person takes the rule out meanwhile, and Hive reads that and says
/// so.
#[test]
fn a_job_that_waited_answers_by_the_rules_that_stand_as_it_runs() {
    let mut case = Case::new("folders-behind");
    confirms(&mut case.hubbed, 1);
    case.asks("shop");
    case.clock.advance(ms(45 * 60_000));
    let handed = case.hubbed.hub.inbox().expect("the setting is on");
    assert_eq!(taken_by(&case, &handed.standing), 1, "the premise");
    let files = case.files(ASKS);
    case.hubbed.hub.define_standing(files);
    assert_eq!(in_force(&mut case.hubbed), ["never-quietly"]);
    assert_eq!(taken_by(&case, &handed.standing), 0);
}

/// Where an item was asked is asked of the disk, which may be slow, so the tick asks its time and the words of the
/// rules alone and the job asks the disk. An item whose folder is not known needs no job.
#[test]
fn the_tick_leaves_the_question_of_the_folder_to_the_job() {
    let mut case = Case::new("folders-in-the-job");
    confirms(&mut case.hubbed, 1);
    let unknown = case.asks_in(None, &["run", "agent", "session", "turn"]);
    case.clock.advance(ms(45 * 60_000));
    assert!(
        case.hubbed.hub.fall_due().is_none(),
        "nobody knows its folder"
    );
    let elsewhere = case.asks("beside");
    case.clock.advance(ms(29 * 60_000));
    assert!(
        case.hubbed.hub.fall_due().is_none(),
        "its time did not come"
    );
    case.clock.advance(ms(60_000));
    let waiting = case
        .hubbed
        .hub
        .fall_due()
        .expect("the hub does not ask where it was asked");
    case.hubbed.hub.fell_due(waiting.kept_now());
    assert!(is_open(&case, unknown) && is_open(&case, elsewhere));
}

/// Project files as long as a session can write them take seconds to compare, and every hook waits for the lock of the
/// hub. So a hub that serves is given the files in one step and the comparison in another, and holds nothing between.
#[test]
fn the_rules_are_compared_beside_the_hub_and_none_answers_before_that_stands() {
    use crate::daemon::keep::{InMemory, QUEUE_OF_JOBS};
    fn compares(case: &mut Case) -> usize {
        let mut made = 0;
        while let Some(comparing) = case.hubbed.hub.rules_to_compare() {
            let compared = comparing.run();
            drop(case.hubbed.hub.rules_compared(compared));
            made += 1;
        }
        made
    }
    let mut case = Case::new("folders-beside");
    let keeper = |store| InMemory::start(store, QUEUE_OF_JOBS);
    let _running = case.hubbed.hub.hand_over(keeper).expect("a keeper");
    confirms(&mut case.hubbed, 1);
    let item = case.asks("shop");
    case.clock.advance(ms(45 * 60_000));
    ticks(&mut case);
    assert!(is_open(&case, item), "the confirmation is not compared yet");
    assert_eq!(compares(&mut case), 1);
    case.clock.advance(ms(45 * 60_000));

    // The files say something else, which the hub took and which is not compared.
    let mended = format!("{RULES}\n# a word of the person\n");
    let (files, gone) = (case.files(&mended), case.files(ASKS));
    case.hubbed.hub.define_standing(files);
    assert!(case.hubbed.hub.fall_due().is_none());
    let comparing = case.hubbed.hub.rules_to_compare().expect("it is due");
    let compared = comparing.run();
    assert!(case.hubbed.hub.fall_due().is_none(), "nobody swapped it in");
    // Meanwhile the person took the rule out, so what was compared answers nothing either.
    case.hubbed.hub.define_standing(gone);
    drop(case.hubbed.hub.rules_compared(compared));
    assert!(case.hubbed.hub.fall_due().is_none());
    assert_eq!(compares(&mut case), 1, "the later files are compared");
    assert_eq!(case.hubbed.hub.standing().names(), ["never-quietly"]);
    assert!(is_open(&case, item));

    // A comparison of what does not stand any more is dropped, and what came is compared again.
    let files = case.files(ASKS);
    case.hubbed.hub.define_standing(files);
    let late = case.hubbed.hub.rules_to_compare().expect("it is due").run();
    assert_eq!(compares(&mut case), 1);
    let files = case.files(&mended);
    case.hubbed.hub.define_standing(files);
    drop(case.hubbed.hub.rules_compared(late));
    assert!(case.hubbed.hub.rules_are_due());
    assert_eq!(compares(&mut case), 1);
}

/// Where the session of an input worked is what the input itself says, of that session and on this node.
#[test]
fn the_folder_of_an_item_is_the_one_that_its_own_session_named_on_this_node() {
    use super::super::folder_asked_in;
    use crate::daemon::through::JobDoor;
    use hive_core::id::{NodeId, SessionId};
    use hive_core::place::Folder;
    let door = JobDoor::of(None);
    let node = |n: u8| NodeId::new(Timestamp::MIN, [n; RANDOM_BYTES]);
    let session = |n: u8| SessionId::new(Timestamp::MIN, [n; RANDOM_BYTES]);
    let seen = |n: u8, folder: Option<(&str, u8)>| SeenSession {
        session: session(n),
        harness_id: format!("session-{n}").try_into().expect("an id"),
        folder: folder.map(|(folder, on)| {
            let folder = Folder::new(folder).expect("a folder");
            let workspace = folder.workspace(node(on));
            (folder, workspace)
        }),
    };
    let all = [
        seen(1, Some(("/work/shop", 1))),
        seen(2, Some(("/work/other", 1))),
        seen(3, Some(("/work/far", 2))),
        seen(4, None),
    ];
    for (of, folder) in [
        (1, Some("/work/shop")),
        (2, Some("/work/other")),
        (3, None),
        (4, None),
        (5, None),
    ] {
        let asked = folder_asked_in((&door, &all), session(of), node(1));
        assert_eq!(asked, folder.map(PathBuf::from), "the session {of}");
    }
    assert_eq!(
        folder_asked_in((&door, &all), session(3), node(2)),
        Some(PathBuf::from("/work/far"))
    );
}

/// A file out of which an input comes may name any folder as the one of its session. It is asked for beside that file
/// alone, so nobody asks another machine for it, and the item stays the person's.
#[test]
fn the_folder_that_a_file_names_for_a_session_is_asked_for_beside_that_file() {
    use super::super::folder_asked_in;
    use crate::daemon::through::JobDoor;
    use hive_core::id::{NodeId, SessionId};
    use hive_core::place::Folder;
    let work = Work::new("folders-out-of-a-file");
    std::fs::create_dir_all(work.path("shop")).expect("a folder");
    let (node, session) = (
        NodeId::new(Timestamp::MIN, [1; RANDOM_BYTES]),
        SessionId::new(Timestamp::MIN, [1; RANDOM_BYTES]),
    );
    let folder = |path: &Path| Folder::new(path.to_str().expect("a text")).expect("a folder");
    let away = Path::new(place::tests::AWAY).join("shop");
    let shop = work.path("shop");
    for (named, asked_in) in [(&shop, Some(&shop)), (&away, None)] {
        let watched = Arc::new(place::tests::Watched::default());
        let places: Arc<dyn Resolve> = watched.clone();
        let file = shop.parent().map(folder);
        let door = JobDoor::of(None).resolving(&places).beside(file);
        let named = folder(named);
        let seen = [SeenSession {
            session,
            harness_id: "s1".to_owned().try_into().expect("an id"),
            folder: Some((named.clone(), named.workspace(node))),
        }];
        let asked = folder_asked_in((&door, &seen), session, node);
        assert_eq!(asked.as_ref(), asked_in);
        assert_eq!(watched.asked_elsewhere(), Vec::<String>::new());
    }
}
