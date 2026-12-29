//! What holds the workers of a session, in a whole daemon whose vault guards a value that stands in the name of a
//! folder. The log holds such a folder without the value, and the cap stands in the files of the folder as it came
//! (`placing/came.rs`). Each daemon here starts again, so that it knows the places by its log alone.

use std::sync::{OnceLock, Weak};

use hive_core::event::secret::Delivery;
use hive_core::place::links::Stands;
use hive_core::place::{Folder, System};
use hive_store::ingest::places::{Disk, Resolution, Resolve};
use hive_vault::backends::Secret;
use hive_vault::vault::Add;

use super::*;
use crate::cli::hook::HARNESS_VERSION;
use crate::daemon::launched::part::{KEPT, SESSIONS};
use crate::daemon::placing::world::{World, declares, links, model};
use crate::vault::tests::everywhere;
use crate::vault::{self, By};

/// Where the rules are stated.
const RULES: &str = "the module doc of crates/hive/src/daemon/placing/came.rs";

/// A value that the vault guards, which may stand in the name of a folder on every system.
const HELD: &str = "planted-value-02";

/// The harness's id of the session, invented. The home holds a record of its launch that does not read, so the
/// rules are asked of it from the start of each daemon on (`launching.rs`).
const SESSION: &str = "5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36";

/// The one of a session that is launched after it.
const ANOTHER: &str = "5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e37";

/// What the harness reads of a call that a budget refuses.
const BY_THE_BUDGET: &str = "leaves too little for it";

/// The name of a link in the texts that [`Looks`] looks for.
const BY_A_LINK: &str = "by-a-link";

/// What was so as a folder was asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Then {
    /// Nobody held the hub.
    is_free: bool,
    /// A pass of shadow mode was asked for and not handed over yet.
    is_before_the_pass: bool,
}

/// The disk of the node, which looks at the hub each time that it is asked where a folder leads that is named by a link
/// of the name [`BY_A_LINK`].
#[derive(Default)]
struct Looks {
    hub: OnceLock<Weak<Mutex<Hub<SqliteStore>>>>,
    then: Mutex<Vec<Then>>,
}

impl Resolve for Looks {
    fn system(&self) -> System {
        Disk.system()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        Disk.resolve(folder)
    }

    fn resolve_where(&self, folder: &Folder, may: &dyn Fn(&Folder) -> bool) -> Resolution {
        Disk.resolve_where(folder, may)
    }

    fn stands(&self, path: &str) -> Stands {
        Disk.stands(path)
    }

    fn resolve_named(&self, folder: &Folder, beside: &Folder) -> Resolution {
        if folder.as_str().contains(BY_A_LINK)
            && let Some(hub) = self.hub.get().and_then(Weak::upgrade)
        {
            // The test takes the hub for a moment as well. One who asks with the hub held keeps it so.
            let mut is_due = None;
            let is_free = comes(|| {
                is_due = hub.try_lock().ok().map(|hub| hub.shadow_due());
                is_due.is_some()
            });
            lock(&self.then).push(Then {
                is_free,
                is_before_the_pass: is_due == Some(true),
            });
        }
        Disk.resolve_named(folder, beside)
    }
}

/// A home whose vault guards [`HELD`] and whose router stands at a level, and a folder in which people work.
struct Till {
    files: World,
    work: TestHome,
    clock: Arc<SimulatedClock>,
    starts: u64,
    /// The session that Hive launched, whose hooks come.
    session: &'static str,
    /// The disk that looks at the hub, where a test asks for it.
    looks: Option<Arc<Looks>>,
}

impl Till {
    fn at(level: &str) -> Self {
        let files = World::new("came-home");
        let level = format!("[router]\nlevel = \"{level}\"\n");
        files.writes("rules.toml", &level);
        let at = Timestamp::from_unix_millis(FIRED).expect("a time");
        let mut till = Self {
            files,
            work: TestHome::new("came-work").expect("a folder of the test"),
            clock: Arc::new(SimulatedClock::new(at)),
            starts: 0,
            session: SESSION,
            looks: None,
        };
        // The first start gives the home its ids, which the vault needs.
        till.serves().ends();
        let home = till.files.home.folder();
        fs::write(home.join(vault::SETTINGS), "system = \"none\"\n")
            .expect("the settings of the vault");
        let add = Add {
            handle: "vault:acme/till".to_owned().try_into().expect("a handle"),
            scope: everywhere(),
            delivery: Some(Delivery::Helper),
            backend: None,
        };
        let person = vault::open(home, By::Person).expect("the vault of the person opens");
        let added = person.add(add, Secret::new(HELD.as_bytes().to_vec()));
        added.expect("the value is stored");
        till.launches(SESSION);
        till
    }

    /// The home launched the session `id` as well, whose hooks come from now on.
    fn launches(&mut self, id: &'static str) {
        let record = self.files.home.folder().join(SESSIONS).join(id);
        fs::create_dir_all(&record).expect("the folder of the session");
        fs::write(record.join(KEPT), "cut").expect("its record");
        self.session = id;
    }

    /// The daemon of the home, started anew, which does not serve yet, and what it says.
    fn started(&mut self) -> (Started, crate::daemon::diagnostics::Queue) {
        self.starts += 1;
        let (diagnostics, said) = Diagnostics::new();
        let clock = Arc::clone(&self.clock);
        let started = started_at(&self.files.home, diagnostics, self.starts, clock);
        {
            let mut hub = lock(&started.hub);
            hub.reads_ahead_until(Hand::default());
            if let Some(looks) = &self.looks {
                let is_first = looks.hub.set(Arc::downgrade(&started.hub)).is_ok();
                assert!(is_first, "it looks at one daemon");
                hub.resolve_on(Arc::clone(looks) as _);
            }
        }
        (started, said)
    }

    /// The daemon of the home, started anew.
    fn serves(&mut self) -> Serves {
        let (started, said) = self.started();
        let (port, token) = (started.port, started.token.clone());
        let (stop, served) = serving(started);
        Serves {
            port,
            token,
            said,
            stop,
            served,
            calls: self.starts * 1_000,
            session: self.session,
        }
    }

    fn folder(&self, path: &str) -> PathBuf {
        self.work.folder().join(path)
    }

    fn writes(&self, path: &str, text: &str) {
        let file = self.folder(path);
        let above = file.parent().expect("a file stands in a folder");
        fs::create_dir_all(above).expect("the folders of a file of a test");
        fs::write(&file, text).expect("a file of a test");
    }

    /// Declares the project 3 in `folder`, with so many dollars for a day.
    fn declares(&self, folder: &str, dollars: &str) {
        let limits = format!("[limits]\nbudget_per_day_usd = {dollars}\n");
        let text = declares(3, &format!("name = \"till\"\nparent = \"shop\"\n{limits}"));
        self.writes(&format!("{folder}/.hive/project.toml"), &text);
    }
}

/// A daemon that serves.
struct Serves {
    port: u16,
    token: Token,
    said: crate::daemon::diagnostics::Queue,
    stop: oneshot::Sender<()>,
    served: mpsc::Receiver<io::Result<()>>,
    calls: u64,
    session: &'static str,
}

impl Serves {
    /// What the harness reads of a hook of the session.
    fn hook(&self, mut hook: serde_json::Value) -> String {
        hook["session_id"] = self.session.into();
        let (tested, _) = hive_claude::versions::TESTED[0];
        let version = format!("{HARNESS_VERSION}: {tested}\r\n");
        let path = ("POST", "/hooks/claude-code", &*hook.to_string());
        let answer = rest_of(&asking_with(self.port, &self.token, path, &version));
        let answer = answer.expect("the hook is answered");
        String::from_utf8_lossy(&answer).into_owned()
    }

    fn starts(&self, folder: &Path) {
        let answer = self.hook(serde_json::json!({
            "hook_event_name": "SessionStart",
            "cwd": folder,
            "source": "startup",
            "model": model("opus").as_str(),
        }));
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    }

    /// What the harness reads of a call of a worker, with `more` in its input. A list that gave no answer in time
    /// is asked by the next call, as its words say.
    fn calls(&mut self, more: &serde_json::Value) -> String {
        for _ in 0..200 {
            self.calls += 1;
            let mut call = serde_json::json!({
                "hook_event_name": "PreToolUse",
                "prompt_id": "p1",
                "tool_name": "Agent",
                "tool_use_id": format!("toolu_{}", self.calls),
                "tool_input": { "subagent_type": "reviewer", "prompt": "read it" },
            });
            for (key, value) in more.as_object().expect("the members of an input") {
                call[key] = value.clone();
            }
            let answer = self.hook(call);
            if !answer.contains("gave no answer in time") {
                return answer;
            }
        }
        panic!("the list never answers")
    }

    /// Ends the daemon, and gives what it said.
    fn ends(self) -> String {
        stop_serving(self.stop, &self.served);
        self.said.taken()
    }
}

/// A pass of shadow mode looks for the checkout of a session by the folder as it came. Where a hook named another text
/// than the log holds, as by a link, the task of the passes asks the disk where it leads. It does so before a pass, with
/// no lock held, and not in the job of the writer. The task runs alone here: in a daemon that serves, others ask for
/// passes too, so one that came too early would look like one that is still to come.
#[test]
fn the_task_of_shadow_mode_asks_where_a_named_folder_leads() {
    let mut till = Till::at("shadow");
    till.declares(HELD, "1.0");
    let looks = Arc::new(Looks::default());
    till.looks = Some(Arc::clone(&looks));
    let linked = TestHome::new("came-ahead").expect("a folder of the test");
    let link = linked.folder().join(BY_A_LINK);
    links(till.work.folder(), &link);
    let (started, _said) = till.started();
    let hook = serde_json::json!({
        "session_id": SESSION,
        "hook_event_name": "SessionStart",
        "cwd": link.join(HELD),
        "source": "startup",
    });
    let host = format!("127.0.0.1:{}", started.port);
    let bearer = format!("Bearer {}", started.token.as_str());
    let answer = lock(&started.hub).handle(&Request {
        method: "POST",
        path: "/hooks/claude-code",
        query: "",
        headers: &[("Host", &host), ("Authorization", &bearer)],
        body: hook.to_string().as_bytes(),
    });
    assert_eq!(answer.status, 200, "{RULES}");
    let waits = || lock(&started.hub).leads_ahead().is_some();
    assert!(waits(), "{RULES}: the hook named no folder to ask for");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    runtime.spawn(decide_on_notice(Arc::clone(&started.hub)));
    assert!(
        comes(|| !waits()),
        "{RULES}: the folder that the hook named still waits"
    );
    let then = Then {
        is_free: true,
        is_before_the_pass: true,
    };
    assert_eq!(*lock(&looks.then), [then], "{RULES}");
    assert!(
        comes(|| !lock(&started.hub).shadow_due()),
        "{RULES}: no pass came after it"
    );
    drop(runtime);
    stop(started).expect("the daemon stops");
}

/// The cap of zero stands in the checkout of the session, or in the main checkout of its worktree, whose own file a
/// session could change. The folder of one of the two holds the value. The hooks name the folder of the session as the
/// log has it, by a link above it, and by a link to it whose own text holds no value. The log follows both.
#[test]
fn a_cap_in_a_folder_that_holds_a_value_holds_when_the_daemon_started_again() {
    let of_value = |below: &str| format!("{HELD}/{below}");
    let plain = |folder: &str| folder.to_owned();
    let cases = [
        ("the checkout", of_value("till"), None, of_value("till")),
        (
            "a folder in it",
            of_value("till"),
            None,
            of_value("till/src"),
        ),
        (
            "the worktree",
            plain("till"),
            Some(of_value("w9")),
            of_value("w9/src"),
        ),
        (
            "its main checkout",
            of_value("till"),
            Some(plain("w9")),
            plain("w9"),
        ),
    ];
    let ways = [None, Some("above it"), Some("to it")];
    for ((case, main, tree, below), way) in
        (cases.iter()).flat_map(|case| ways.map(|way| (case, way)))
    {
        let case = format!("{case}, by a link {way:?}: {RULES}");
        let mut till = Till::at("enforce");
        till.writes(&format!("{main}/.git/HEAD"), "ref: refs/heads/main\n");
        till.declares(main, "0.0");
        if let Some(tree) = tree {
            let admin = format!("{main}/.git/worktrees/w9");
            let of_git = till.folder(tree).join(".git");
            till.writes(&format!("{admin}/commondir"), "../..\n");
            till.writes(
                &format!("{admin}/gitdir"),
                &format!("{}\n", of_git.display()),
            );
            let admin = till.folder(&admin);
            till.writes(
                &format!("{tree}/.git"),
                &format!("gitdir: {}\n", admin.display()),
            );
            till.declares(tree, "900000.0");
        }
        fs::create_dir_all(till.folder(below)).expect("the folder of the session");
        let linked = TestHome::new("came-linked").expect("a folder of the test");
        let link = linked.folder().join("way");
        let at = match way {
            None => till.folder(below),
            Some("above it") => {
                links(till.work.folder(), &link);
                link.join(below)
            }
            Some(_) => {
                links(&till.folder(below), &link);
                link
            }
        };
        let named = serde_json::json!({ "cwd": at });
        let unnamed = serde_json::json!({});

        let mut daemon = till.serves();
        daemon.starts(&at);
        let mut answers = vec![daemon.calls(&named)];
        assert!(answers[0].contains(BY_THE_BUDGET), "{case}: {}", answers[0]);
        let mut said = daemon.ends();

        // The log alone does not say where the folder is. A folder without a value leads to the other one.
        let mut daemon = till.serves();
        let first = daemon.calls(&unnamed);
        let is_known = !below.contains(HELD);
        assert!(first.contains("\"deny\""), "{case}: {first}");
        assert_eq!(first.contains(BY_THE_BUDGET), is_known, "{case}: {first}");
        assert_eq!(
            !first.contains("a value of the vault"),
            is_known,
            "{case}: {first}"
        );
        answers.push(first);
        // The next hook that names the folder does, for itself and for those behind it.
        for more in [&named, &unnamed] {
            let answer = daemon.calls(more);
            assert!(answer.contains(BY_THE_BUDGET), "{case}: {answer}");
            answers.push(answer);
        }
        let page = Client::find(till.files.home.folder())
            .and_then(|client| client.ask("GET", "/v1/events?limit=1000", b"", WAIT))
            .expect("the log is read");
        let page = String::from_utf8_lossy(&page.body).into_owned();
        assert!(
            page.contains("vault:acme/till"),
            "{case}: the log has the folder"
        );
        said.push_str(&daemon.ends());
        for text in answers.iter().chain([&page, &said]) {
            assert!(!text.contains(HELD), "{case}: {text}");
        }
    }
}

/// The log has the handle for good, and once the prints of its value left the vault nothing says which text it
/// stood for. The session is refused then, whatever its hooks name, and reads what helps. That does help. Until
/// they are gone, which a check of the vault sees to, the value is found and the budget of its folder holds.
#[test]
fn a_session_whose_folder_held_a_value_that_left_the_vault_reads_that_a_new_one_helps() {
    let mut till = Till::at("enforce");
    till.declares(HELD, "0.0");
    let at = till.folder(HELD);
    let named = serde_json::json!({ "cwd": at });
    let daemon = till.serves();
    daemon.starts(&at);
    daemon.ends();
    let person = vault::open(till.files.home.folder(), By::Person);
    let person = person.expect("the vault of the person opens");
    let handle = "vault:acme/till".to_owned().try_into().expect("a handle");
    let change = person.remove(&handle).expect("the value leaves the vault");
    let mut daemon = till.serves();
    let answer = daemon.calls(&named);
    assert!(answer.contains(BY_THE_BUDGET), "{RULES}: {answer}");
    daemon.ends();
    person.done(change).expect("its prints leave as well");
    drop(person);

    let mut daemon = till.serves();
    for _ in 0..2 {
        let answer = daemon.calls(&named);
        assert!(answer.contains("\"deny\""), "{RULES}: {answer}");
        let helps =
            "or the vault does not hold that value any more (a new session in that folder helps";
        assert!(answer.contains(helps), "{RULES}: {answer}");
    }
    daemon.ends();
    till.launches(ANOTHER);
    let mut daemon = till.serves();
    daemon.starts(&at);
    let answer = daemon.calls(&named);
    assert!(answer.contains(BY_THE_BUDGET), "{RULES}: {answer}");
    daemon.ends();
}

/// Where nobody can say which files hold the work, or whose call it is, no cap is not what the router reads: the
/// call is refused at enforce and told at advise, with the reason.
#[test]
fn a_call_that_nobody_can_place_is_refused_at_enforce_and_told_at_advise() {
    // More layers of escapes than are read, so that the whole text is withheld.
    let deep = format!("\\{}", "x5c".repeat(40));
    let nothing = || serde_json::json!({});
    for level in ["enforce", "advise"] {
        for (folder, hidden, goes, more, why) in [
            (
                HELD,
                "",
                false,
                nothing(),
                "no hook has named it since the daemon started, or the vault does not hold that value any more (a new session in that folder helps",
            ),
            (
                "plain",
                &*deep,
                false,
                nothing(),
                "does not hold its session, its run or its placement",
            ),
            (
                "plain",
                "",
                true,
                nothing(),
                "is gone, or is behind a link that Hive does not follow, and nothing says which files held it",
            ),
            (
                "plain",
                "",
                false,
                serde_json::json!({ "agent_id": deep, "agent_type": "Explore" }),
                "nobody knows which agent of its session it is",
            ),
        ] {
            let case = format!("{level}, {why}: {RULES}");
            let mut till = Till::at(level);
            let at = till.folder(folder);
            if goes {
                // It is no checkout, which the home would name once it is gone (`defined/kept.rs`).
                fs::create_dir_all(&at).expect("a plain folder");
            } else {
                till.declares(folder, "0.0");
            }
            let daemon = till.serves();
            daemon.starts(&at.join(hidden));
            daemon.ends();
            if goes {
                fs::remove_dir_all(&at).expect("the folder goes");
            }
            let mut daemon = till.serves();
            let answer = daemon.calls(&more);
            let said = daemon.ends();
            assert!(answer.contains(why), "{case}: {answer}");
            assert_eq!(
                answer.contains("\"deny\""),
                level == "enforce",
                "{case}: {answer}"
            );
            let words = if level == "enforce" {
                "nothing was started"
            } else {
                "no budget and no other limit holds it"
            };
            assert!(answer.contains(words), "{case}: {answer}");
            assert!(said.contains(why), "the daemon says it too: {case}: {said}");
            for text in [&answer, &said] {
                assert!(!text.contains(HELD), "{case}: {text}");
            }
        }
    }
}
