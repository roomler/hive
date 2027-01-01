//! The routes over a log in memory and repositories on the disk.

use hive_analyse::proposals::accept::Refusal;
use hive_analyse::proposals::kept::Proposals;
use hive_api::contract::proposals::{BlockedBy, ProposalPage};
use hive_core::clock::{Draw, SeededEntropy, SimulatedClock};
use hive_core::cost::{Money, PriceTable};
use hive_core::finding::ProposalVerdict;
use hive_core::id::{SessionId, WorkspaceId};
use hive_core::time::Timestamp;
use hive_store::blobs::clean::Clean;
use hive_store::contract::{MemoryStore, Reader, Store as _, StoreId, Writer as _, rebuild};
use serde_json::json;

use super::*;
use crate::daemon::defined::folder_there;
use crate::daemon::disk::FilesOnDisk;
use crate::daemon::holder::{Untold, Whose};
use crate::daemon::hub::NotWritten;
use crate::daemon::inbox::sender::{Commanded, Persons, not_the_persons};
use crate::daemon::launched::commands::WithoutHub;
use crate::daemon::live::Growth;
use crate::daemon::proposals::instructed::Following;
use crate::daemon::proposals::testing::{Desk as Folders, of_the_contract};
use crate::daemon::served::{Flight, Handing, Job, OverStore, PartJob, Write};

fn at(second: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_900_000_000_000 + second * 1_000).expect("a time")
}

/// The writer of a store in memory.
struct Log(Mutex<MemoryStore>);

impl Log {
    fn held(&self) -> MutexGuard<'_, MemoryStore> {
        self.0.lock().expect("no job panicked")
    }

    fn proposals(&self) -> Proposals {
        let mut kept = Proposals::default();
        rebuild(&mut kept, &self.held().reader()).expect("the store reads");
        kept
    }
}

impl Write for Log {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        let mut store = self.held();
        let reader = store.reader();
        let mut over = OverStore::with_bodies(&mut *store, reader);
        job(&mut over).map_err(NotWritten::Store)
    }

    fn hand(&self, _: Handing) -> Result<hive_adapter::Observed, NotWritten> {
        Err(NotWritten::Lost)
    }

    fn reader(&self) -> io::Result<Box<dyn Reader>> {
        Ok(Box::new(self.held().reader()))
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        Arc::default()
    }
}

/// A person with a repository, a log and the desk over them.
struct Shop {
    folders: Folders,
    log: Arc<Log>,
    desk: Arc<Desk>,
    clock: Arc<SimulatedClock>,
    checkouts: Arc<Mutex<Vec<Place>>>,
}

const PROJECT: &str = "019a3c00-0000-7000-8000-000000000006";
const OTHER: &str = "019a3c00-0000-7000-8000-000000000007";
const RENAMED: &str = "+- Read `src/items.rs` before you sort the items.";

impl Shop {
    /// The shop, whose file names one that was renamed, before any pass.
    fn new() -> Self {
        let folders = Folders::new();
        folders.write("shop/src/list.rs", "pub fn sort() {}\n");
        folders.write(
            "shop/AGENTS.md",
            "# Shop\n\n- Read `src/list.rs` before you sort the items.\n- Say what you ran.\n",
        );
        folders.commit();
        folders.git(&["mv", "src/list.rs", "src/items.rs"]);
        folders.commit();
        Self::over(folders)
    }

    fn over(folders: Folders) -> Self {
        let store = MemoryStore::new(StoreId::new(Draw::given(at(0), [250; 10])));
        let log = Arc::new(Log(Mutex::new(store)));
        let clock = Arc::new(SimulatedClock::new(at(1)));
        let checkouts = Arc::new(Mutex::new(vec![place(&folders, "shop", 1)]));
        let desk = Desk::new(machine(&folders, &checkouts), tools(&log, &clock));
        Self {
            folders,
            log,
            desk: Arc::new(desk),
            clock,
            checkouts,
        }
    }

    /// Another daemon over the same folders and the same log.
    fn another(&self) -> Desk {
        Desk::new(
            machine(&self.folders, &self.checkouts),
            tools(&self.log, &self.clock),
        )
    }

    /// One pass, and how many proposals it made.
    fn pass(&self) -> u64 {
        self.desk.proposes().expect("the pass runs")
    }

    fn page(&self, listing: Listing) -> ProposalPage {
        let answer = listed(&self.desk, listing, cursor()).expect("a page");
        assert_eq!(answer.status, 200);
        of_the_contract("proposals.list", &answer);
        serde_json::from_slice(&answer.body).expect("a page of proposals")
    }

    fn list(&self) -> Vec<ProposalView> {
        self.page(ALL).items
    }

    /// The one proposal of the list.
    fn one(&self) -> ProposalView {
        let mut all = self.list();
        assert_eq!(all.len(), 1, "{all:?}");
        all.remove(0)
    }

    fn whole(&self, id: ProposalId) -> ProposalWhole {
        let answer = whole(&self.desk, id, cursor()).expect("the proposal");
        of_the_contract("proposals.get", &answer);
        let one: One<ProposalWhole> =
            serde_json::from_slice(&answer.body).expect("a proposal reads");
        one.item
    }

    fn sent(&self, one: &ProposalView) -> Sent {
        Sent {
            proposal: one.proposal,
            diff: one.diff.clone(),
            person: Draw::given(at(0), [252; 10]).id(PersonId::new),
        }
    }

    /// What a decision is answered with: `202`, or the status and the words of its refusal.
    fn decide(&self, verdict: Decides, sent: Sent) -> (u16, String) {
        match self.begun(verdict, sent) {
            Ok(job) => self.ended(job),
            Err(answer) => said(&answer),
        }
    }

    /// The work of a decision, which gives its job.
    fn begun(&self, verdict: Decides, sent: Sent) -> Result<Job, Answer> {
        match decided(Arc::clone(&self.desk), verdict, sent) {
            Reply::Working(working) => (working.work)(),
            _ => panic!("a decision asks git before its job"),
        }
    }

    /// The job of a decision, on the writer.
    fn ended(&self, job: Job) -> (u16, String) {
        let mut other = MemoryStore::new(StoreId::new(Draw::given(at(0), [249; 10])));
        let mut store = self.log.held();
        let reader = store.reader();
        let mut over = OverStore::with_bodies(&mut *store, reader);
        let mut deciding = WithoutHub::new(&mut over, &mut other);
        match job(&mut deciding).expect("the store takes the event") {
            Decided::Recorded { .. } => (202, String::new()),
            Decided::Refused(answer) => said(&answer),
        }
    }

    fn head(&self) -> String {
        self.folders.git(&["rev-parse", "HEAD"]).trim().to_owned()
    }

    fn file(&self) -> String {
        std::fs::read_to_string(self.folders.at("shop/AGENTS.md")).expect("the file")
    }

    fn knows(&self, places: Vec<Place>) {
        *self.checkouts.lock().expect("the checkouts") = places;
    }
}

fn machine(folders: &Folders, checkouts: &Arc<Mutex<Vec<Place>>>) -> Machine {
    let settings = folders.at("settings");
    let known = Arc::clone(checkouts);
    Machine {
        home: folders.at("home"),
        harness: Some(folders.at("harness")),
        sanitizer: Arc::new(Clean),
        git: Box::new(move |folder| {
            Git::new(folder)
                .with("GIT_CONFIG_GLOBAL", &settings)
                .with("GIT_CONFIG_NOSYSTEM", "1")
        }),
        checkouts: Box::new(move || known.lock().expect("the checkouts").clone()),
        prices: Box::new(|| Some(prices())),
    }
}

fn tools(log: &Arc<Log>, clock: &Arc<SimulatedClock>) -> Tools {
    Tools {
        writer: Arc::clone(log) as Arc<dyn Write>,
        clock: Arc::clone(clock) as Arc<dyn hive_core::clock::Clock>,
        entropy: Arc::new(SeededEntropy::new(37)),
        node: Draw::given(at(0), [251; 10]).id(NodeId::new),
        says: Box::new(|_| {}),
    }
}

/// A settings file that never ends: a git that reads it waits there for as long as it runs.
struct Endless {
    path: std::path::PathBuf,
    #[cfg(windows)]
    pipes: (
        tokio::task::JoinSet<io::Result<tokio::net::windows::named_pipe::NamedPipeServer>>,
        tokio::runtime::Runtime,
    ),
}

#[cfg(unix)]
impl Endless {
    fn of(folders: &Folders) -> Self {
        let path = folders.at("endless");
        let made = std::process::Command::new("mkfifo").arg(&path).status();
        assert!(made.expect("mkfifo runs").success());
        Self { path }
    }

    /// Waits until a git reads it, and gives what holds that git there.
    fn once_read(self) -> impl Sized {
        // A pipe opens for whoever writes it once somebody reads it.
        let writes = std::fs::OpenOptions::new().write(true).open(&self.path);
        writes.expect("the pipe opens")
    }
}

#[cfg(windows)]
impl Endless {
    fn of(folders: &Folders) -> Self {
        use tokio::net::windows::named_pipe::ServerOptions;

        let of = folders.at("endless").display().to_string();
        let name = format!(r"\\.\pipe\{}", of.replace([':', '\\', '/'], "-"));
        let mut runtime = tokio::runtime::Builder::new_current_thread();
        let runtime = runtime.enable_io().build().expect("a runtime of the test");
        let mut waits = tokio::task::JoinSet::new();
        // Git opens it more than once.
        for _ in 0..16 {
            let entered = runtime.enter();
            let pipe = ServerOptions::new().create(&name).expect("a pipe");
            drop(entered);
            let comes = async move { pipe.connect().await.map(|()| pipe) };
            waits.spawn_on(comes, runtime.handle());
        }
        Self {
            path: name.into(),
            pipes: (waits, runtime),
        }
    }

    /// Waits until a git reads it, and gives what holds that git there.
    fn once_read(self) -> impl Sized {
        let (mut waits, runtime) = self.pipes;
        let first = runtime.block_on(waits.join_next());
        let first = first.expect("a wait").expect("no wait panics");
        (first.expect("a git comes"), waits, runtime)
    }
}

const ALL: Listing = Listing {
    set: None,
    decided: None,
    after: None,
    most: 100,
};

/// A thousand dollars for a million tokens that the one model reads from the cache.
fn prices() -> PriceTable {
    let row = json!({
        "model": "deep-model", "class": { "kind": "cache_read" }, "conditions": [], "prompt_above": null,
        "from": at(-1_000_000), "per_million": 1_000_000_000,
    });
    let table = json!({ "as_of": at(0), "neutral": [], "tokens": [row], "uses": [] });
    serde_json::from_value(table).expect("a table")
}

fn place(folders: &Folders, folder: &str, workspace: u8) -> Place {
    Place {
        project: PROJECT.parse().expect("an id"),
        folder: folders.at(folder),
        workspace: Some(Draw::given(at(0), [workspace; 10]).id(WorkspaceId::new)),
    }
}

fn cursor() -> Cursor {
    Cursor::try_from("test.1".to_owned()).expect("a cursor")
}

fn said(answer: &Answer) -> (u16, String) {
    let body: serde_json::Value = serde_json::from_slice(&answer.body).expect("a problem");
    (answer.status, body.to_string())
}

/// The line of the ticket: an accepted proposal is one commit that holds exactly the shown diff.
#[test]
fn an_accepted_proposal_is_one_commit_of_the_shown_diff_and_is_decided_once() {
    let shop = Shop::new();
    assert_eq!(shop.pass(), 1);
    let one = shop.one();
    let shown = shop.whole(one.proposal);
    let diff = shown.diff.expect("the diff is shown");
    assert!(diff.text.contains(RENAMED) && !diff.cut, "{}", diff.text);
    let (before, text) = (shop.head(), shop.file());
    shop.folders
        .write("shop/src/other.rs", "// Being written.\n");
    assert_eq!(shop.decide(Decides::Accepted, shop.sent(&one)).0, 202);

    assert_eq!(
        shop.folders.git(&["rev-parse", "HEAD~1"]).trim(),
        before,
        "one commit"
    );
    assert_eq!(shop.file(), text.replace("src/list.rs", "src/items.rs"));
    assert_eq!(
        shop.folders.git(&["diff", "--name-only", "HEAD~1", "HEAD"]),
        "AGENTS.md\n"
    );
    assert_eq!(
        shop.folders.git(&["status", "--porcelain"]),
        "?? src/other.rs\n"
    );
    // Git applies the diff that was shown to the file as it was, and gets the file as it is.
    shop.folders.write("shown.diff", &diff.text);
    shop.folders
        .git(&["apply", "-R", "--check", "../shown.diff"]);
    let message = shop.folders.git(&["log", "-1", "--format=%B"]);
    assert!(
        message.contains(&format!("Hive-Proposal: {}", one.proposal)),
        "{message}"
    );

    let decided = shop.one();
    let decision = decided.decision.clone().expect("it is decided");
    assert_eq!(decision.verdict, ProposalVerdict::Accepted);
    assert_eq!(
        decision.commit.map(|commit| commit.as_str().to_owned()),
        Some(shop.head())
    );
    assert_eq!(
        decision.workspace,
        place(&shop.folders, "shop", 1).workspace
    );
    assert_eq!(decided.file.as_deref(), Some("AGENTS.md"));
    let whole = shop.whole(one.proposal);
    assert_eq!((whole.accepting, whole.blocked), (None, None));

    let head = shop.head();
    for verdict in [Decides::Accepted, Decides::Rejected] {
        let (status, words) = shop.decide(verdict, shop.sent(&one));
        assert_eq!(status, 409, "{words}");
        assert!(words.contains("accepted already"), "{words}");
    }
    assert_eq!(shop.head(), head);
    assert_eq!(shop.pass(), 0, "nothing is left to propose");
}

#[test]
fn a_page_says_what_was_found_what_accepting_does_and_what_stands_in_the_way() {
    let shop = Shop::new();
    shop.pass();
    let id = shop.one().proposal;
    let whole = shop.whole(id);
    let [found] = whole.findings.as_slice() else {
        panic!("one finding: {:?}", whole.findings);
    };
    assert_eq!(found.maker, Maker::Rule);
    assert_eq!(found.rule, whole.proposal.rule);
    let statement = found.statement.clone().expect("the words");
    assert!(
        statement
            .text
            .contains("`src/list.rs`, which is `src/items.rs`"),
        "{}",
        statement.text
    );
    assert!(whole.effect.is_some());
    assert_eq!(whole.blocked, None);
    assert_eq!(
        whole.accepting,
        Some(Accepting::Commit {
            workspace: place(&shop.folders, "shop", 1).workspace,
            repository: shop.folders.at("shop").display().to_string(),
            branch: "main".to_owned(),
            files: vec!["AGENTS.md".to_owned()],
        })
    );

    let text = shop.file();
    let blocked = |what: &str| {
        let whole = shop.whole(id);
        let blocked = whole
            .blocked
            .unwrap_or_else(|| panic!("{what}: it is free"));
        assert!(
            whole.accepting.is_some() && blocked.why.ends_with('.'),
            "{what}"
        );
        let refused = shop.decide(Decides::Accepted, shop.sent(&whole.proposal));
        assert_eq!(refused.0, 422, "{what}: {}", refused.1);
        assert!(refused.1.contains("Nothing has changed"), "{}", refused.1);
        blocked.reason
    };
    shop.folders
        .write("shop/AGENTS.md", &format!("{text}- More.\n"));
    assert_eq!(blocked("an edit"), BlockedBy::Edited);
    assert_eq!(
        shop.one().proposal,
        id,
        "it may be accepted once the edit is gone"
    );
    shop.folders.git(&["add", "AGENTS.md"]);
    assert_eq!(blocked("a staged edit"), BlockedBy::Staged);
    shop.folders.git(&["commit", "-q", "-m", "More"]);
    assert_eq!(blocked("a commit"), BlockedBy::ChangedSince);
    assert_eq!(
        shop.list(),
        [],
        "one that can be accepted no more is left out"
    );
    shop.folders.git(&["reset", "-q", "--hard", "HEAD~1"]);
    shop.folders.git(&["checkout", "-q", "-b", "other"]);
    assert_eq!(blocked("another branch"), BlockedBy::OtherBranch);
    shop.folders.git(&["checkout", "-q", "main"]);
    shop.folders.git(&["config", "commit.gpgSign", "true"]);
    assert_eq!(blocked("a signature"), BlockedBy::Signs);
    shop.folders.git(&["config", "--unset", "commit.gpgSign"]);
    assert_eq!(shop.whole(id).blocked, None);

    shop.knows(Vec::new());
    let whole = shop.whole(id);
    assert_eq!(whole.accepting, None);
    assert_eq!(
        whole.blocked.expect("no checkout").reason,
        BlockedBy::NoCheckout
    );
    assert_eq!(
        shop.one().proposal,
        id,
        "nobody can say how its file stands"
    );
}

#[test]
fn a_rejected_proposal_changes_nothing_and_does_not_come_again() {
    let shop = Shop::new();
    shop.pass();
    let one = shop.one();
    let (head, text) = (shop.head(), shop.file());

    let mut other = shop.sent(&one);
    other.diff = shop.whole(one.proposal).proposal.diff;
    other.diff = BodyRef::try_from(format!("sha256:{}", "0".repeat(64))).expect("a reference");
    let mut unknown = shop.sent(&one);
    unknown.proposal = Draw::given(at(0), [9; 10]).id(ProposalId::new);
    for verdict in [Decides::Accepted, Decides::Rejected] {
        let (status, words) = shop.decide(verdict, other.clone());
        assert_eq!(status, 409, "another diff: {words}");
        assert_eq!(shop.decide(verdict, unknown.clone()).0, 404);
    }
    assert_eq!(shop.one().decision, None);

    assert_eq!(shop.decide(Decides::Rejected, shop.sent(&one)).0, 202);
    let decision = shop.one().decision.expect("it is decided");
    assert_eq!(decision.verdict, ProposalVerdict::Rejected);
    assert_eq!((decision.commit, decision.workspace), (None, None));
    assert_eq!((shop.head(), shop.file()), (head.clone(), text));
    assert_eq!(shop.decide(Decides::Accepted, shop.sent(&one)).0, 409);
    assert_eq!(shop.head(), head);
    assert_eq!(shop.pass(), 0, "what was rejected is not proposed again");
}

/// Between the first step of an acceptance and its event nobody else decides, and nobody rejects what is being
/// committed.
#[test]
fn of_two_decisions_at_once_one_is_refused_and_nothing_of_it_stands() {
    let shop = Shop::new();
    shop.pass();
    let one = shop.one();
    let job = shop.begun(Decides::Accepted, shop.sent(&one));
    let job = job.expect("the change is made");
    let head = shop.head();
    for verdict in [Decides::Rejected, Decides::Accepted] {
        let (status, words) = shop.decide(verdict, shop.sent(&one));
        assert_eq!(status, 409, "{words}");
        assert!(words.contains("under way"), "{words}");
    }
    assert_eq!(shop.ended(job).0, 202);
    assert_eq!(shop.head(), head);
    let verdict = shop.one().decision.map(|decision| decision.verdict);
    assert_eq!(verdict, Some(ProposalVerdict::Accepted));
}

/// The daemon goes between the commit and its event: the proposal waits on, and accepting it again records the
/// commit that stands.
#[test]
fn a_commit_without_its_event_is_found_when_the_person_accepts_again() {
    let shop = Shop::new();
    shop.pass();
    let one = shop.one();
    drop(shop.begun(Decides::Accepted, shop.sent(&one)));
    let head = shop.head();
    assert_eq!(shop.pass(), 0, "the file is mended");
    let whole = shop.whole(shop.one().proposal);
    assert_eq!((whole.proposal.decision, whole.blocked), (None, None));

    let (status, words) = shop.decide(Decides::Rejected, shop.sent(&one));
    assert_eq!(status, 409, "{words}");
    let short = &head[..12];
    for says in [
        format!("its commit {short} stands on main"),
        format!("git revert {short}"),
    ] {
        assert!(words.contains(&says), "{words}");
    }
    assert_eq!((shop.head(), shop.one().decision), (head.clone(), None));

    assert_eq!(shop.decide(Decides::Accepted, shop.sent(&one)).0, 202);
    assert_eq!(shop.head(), head, "no second commit");
    let decision = shop.one().decision.expect("it is decided");
    assert_eq!(decision.verdict, ProposalVerdict::Accepted);
    let commit = decision.commit.map(|commit| commit.as_str().to_owned());
    assert_eq!(commit, Some(head));
}

/// The person takes back the commit that no event names, by the words of the refusal, and then the no goes through.
/// It stands in the second checkout of the project, and the first is of no repository any more.
#[test]
fn a_commit_that_was_taken_back_is_rejected() {
    let shop = Shop::new();
    shop.pass();
    let one = shop.one();
    drop(shop.begun(Decides::Accepted, shop.sent(&one)));
    std::fs::create_dir_all(shop.folders.at("gone")).expect("a folder");
    shop.knows(vec![
        place(&shop.folders, "gone", 2),
        place(&shop.folders, "shop", 1),
    ]);
    let (status, words) = shop.decide(Decides::Rejected, shop.sent(&one));
    assert_eq!(status, 409, "{words}");
    let revert = words.split("git ").nth(1).expect("the command");
    let revert: Vec<&str> = revert.split(' ').take(2).collect();
    shop.folders.git(&[revert[0], "--no-edit", revert[1]]);
    let head = shop.head();
    assert_eq!(
        shop.decide(Decides::Rejected, shop.sent(&one)),
        (202, String::new())
    );
    let decision = shop.one().decision.expect("it is decided");
    assert_eq!(
        (decision.verdict, decision.commit),
        (ProposalVerdict::Rejected, None)
    );
    assert_eq!(shop.head(), head);
}

/// The daemon goes while the index is locked: before the branch moved, and behind it. A no changes nothing and
/// leaves the lock, and a second yes ends what was begun. The other checkout of the repository has the commit as
/// well, and not the lock, whichever of the two is asked first: the main checkout is, always.
#[test]
fn an_acceptance_that_was_stopped_at_its_lock_is_finished_and_not_rejected() {
    for (has_moved, seat) in [
        (false, "shop"),
        (true, "shop"),
        (false, "tree"),
        (true, "tree"),
    ] {
        let shop = Shop::new();
        shop.pass();
        let one = shop.one();
        let index = if seat == "shop" {
            (shop.folders).git(&["worktree", "add", "-q", "--detach", "../tree"]);
            "shop/.git"
        } else {
            shop.folders.git(&["checkout", "-q", "--detach"]);
            (shop.folders).git(&["worktree", "add", "-q", "../tree", "main"]);
            "shop/.git/worktrees/tree"
        };
        shop.knows(vec![
            place(&shop.folders, "tree", 2),
            place(&shop.folders, "shop", 1),
        ]);
        let at = |name: &str| shop.folders.at(index).join(name);
        let git = |args: &[&str]| shop.folders.git_in(seat, args).trim().to_owned();
        let file = || std::fs::read_to_string(shop.folders.at(seat).join("AGENTS.md"));
        let head = || (git(&["rev-parse", "main"]), file().expect("the file"));
        let was = std::fs::read(at("index")).expect("the index");
        let (old, text) = head();
        drop(shop.begun(Decides::Accepted, shop.sent(&one)));
        std::fs::rename(at("index"), at("index.lock")).expect("the lock");
        std::fs::write(at("index"), was).expect("the index as it was");
        if !has_moved {
            git(&["update-ref", "refs/heads/main", &old]);
        }
        let stands = head();
        assert_ne!(stands.1, text);
        let lock = std::fs::read(at("index.lock")).expect("the lock");

        let (status, words) = shop.decide(Decides::Rejected, shop.sent(&one));
        assert_eq!(status, 409, "{seat}: {words}");
        assert!(words.contains("Accept it again to"), "{seat}: {words}");
        assert!(!words.contains("or take it back"), "git is locked: {words}");
        assert!(words.contains("index.lock away yourself"), "{words}");
        assert_eq!(std::fs::read(at("index.lock")).expect("the lock"), lock);
        assert_eq!(head(), stands);
        assert_eq!(shop.one().decision, None);

        assert_eq!(
            shop.decide(Decides::Accepted, shop.sent(&one)),
            (202, String::new())
        );
        assert!(!at("index.lock").exists());
        assert_eq!(git(&["rev-parse", "main~1"]), old, "one commit");
        assert_eq!(git(&["status", "--porcelain", "-uno"]), "");
    }
}

/// Makes a checkout beside the shop that git does not read.
fn unread(folders: &Folders, folder: &str, is: &str) {
    match is {
        "a worktree whose repository is gone" => {
            let beside = format!("../{folder}");
            folders.git(&["worktree", "add", "-q", "--detach", &beside]);
            std::fs::remove_dir_all(folders.at("shop/.git/worktrees")).expect("it goes");
        }
        "an empty .git" => {
            std::fs::create_dir_all(folders.at(folder).join(".git")).expect("a folder");
        }
        _ => {
            std::fs::create_dir_all(folders.at(folder)).expect("a folder");
            folders.git_in(folder, &["init", "-q", "-b", "main"]);
            folders.write(&format!("{folder}/.git/config"), "[core");
        }
    }
}

/// Git reads nothing in one of the checkouts, and stays so. An acceptance passes it over, and so does a
/// rejection: else it would keep the person from every no in the project. What stands in the sound one is found,
/// whichever of the two is asked first: that goes by the names of their folders, and a worktree comes last. A
/// checkout of another project is not asked.
#[test]
fn a_checkout_that_git_does_not_read_keeps_no_rejection_back_and_hides_no_commit() {
    for (folder, is, is_accepted) in [
        ("tree", "a worktree whose repository is gone", false),
        ("tree", "a worktree whose repository is gone", true),
        ("before", "an empty .git", false),
        ("before", "an empty .git", true),
        ("yard", "an empty .git", true),
        ("before", "settings that do not read", false),
        ("yard", "settings that do not read", true),
    ] {
        let mut shop = Shop::new();
        let said: Arc<Mutex<Vec<String>>> = Arc::default();
        let hears = Arc::clone(&said);
        let tools = Tools {
            says: Box::new(move |line| hears.lock().expect("the lines").push(line)),
            ..tools(&shop.log, &shop.clock)
        };
        shop.desk = Arc::new(Desk::new(machine(&shop.folders, &shop.checkouts), tools));
        shop.pass();
        let one = shop.one();
        unread(&shop.folders, folder, is);
        unread(&shop.folders, "another", "an empty .git");
        let other = Place {
            project: OTHER.parse().expect("an id"),
            ..place(&shop.folders, "another", 3)
        };
        let shops = place(&shop.folders, "shop", 1);
        shop.knows(vec![other, place(&shop.folders, folder, 2), shops]);
        if is_accepted {
            let begun = shop.begun(Decides::Accepted, shop.sent(&one));
            drop(begun.expect("the commit"));
        }
        let (status, words) = shop.decide(Decides::Rejected, shop.sent(&one));
        let expected = if is_accepted { 409 } else { 202 };
        assert_eq!(status, expected, "{folder}, {is}: {words}");
        assert_eq!(words.contains(&shop.head()[..12]), is_accepted, "{words}");
        let said = said.lock().expect("the lines");
        let passed = said.iter().filter(|line| line.contains("did not look"));
        let passed: Vec<&String> = passed.collect();
        assert_eq!(passed.len(), 1, "{folder}, {is}: {said:?}");
        assert!(passed[0].contains(folder), "{said:?}");
    }
}

/// A git that gives no answer in its time may have the commit, so nothing is recorded, and the answer names the
/// folder. Where the commit stands in another checkout, that is said, whichever of the two is asked first.
#[test]
fn a_git_that_is_late_keeps_a_rejection_back_by_the_name_of_its_folder() {
    for (late, is_accepted) in [
        ("before", false),
        ("yard", false),
        ("before", true),
        ("yard", true),
    ] {
        let mut shop = Shop::new();
        shop.pass();
        let one = shop.one();
        if is_accepted {
            let begun = shop.begun(Decides::Accepted, shop.sent(&one));
            drop(begun.expect("the commit"));
        }
        (shop.folders).git(&["clone", "-q", ".", &format!("../{late}")]);
        let shops = place(&shop.folders, "shop", 1);
        shop.knows(vec![shops, place(&shop.folders, late, 2)]);
        let sound = machine(&shop.folders, &shop.checkouts);
        let slow = Machine {
            git: Box::new(move |folder| {
                let git = (sound.git)(folder);
                if folder.ends_with(late) {
                    return git.within(std::time::Duration::ZERO).expect("a pass");
                }
                git
            }),
            ..machine(&shop.folders, &shop.checkouts)
        };
        shop.desk = Arc::new(Desk::new(slow, tools(&shop.log, &shop.clock)));
        let (status, words) = shop.decide(Decides::Rejected, shop.sent(&one));
        assert_eq!(status, if is_accepted { 409 } else { 422 }, "{words}");
        let is_late = words.contains("did not end in time");
        assert_eq!(is_late, !is_accepted, "{words}");
        let is_named = words.contains(&format!("{late}: git"));
        assert_eq!(is_named, !is_accepted, "{words}");
        assert_eq!(shop.one().decision, None);
    }
}

impl Shop {
    /// The machine of the shop with those settings of git.
    fn with_settings(&self, endless: &Endless) -> Machine {
        let sound = machine(&self.folders, &self.checkouts);
        let settings = endless.path.clone();
        Machine {
            git: Box::new(move |folder| (sound.git)(folder).with("GIT_CONFIG_GLOBAL", &settings)),
            ..machine(&self.folders, &self.checkouts)
        }
    }

    /// Has the desk ask git another way in one of the checkouts.
    fn asks_git(&mut self, of: &'static str, how: How) {
        let sound = machine(&self.folders, &self.checkouts);
        let machine = Machine {
            git: Box::new(move |folder| {
                let git = (sound.git)(folder);
                if folder.ends_with(of) { how(git) } else { git }
            }),
            ..machine(&self.folders, &self.checkouts)
        };
        self.desk = Arc::new(Desk::new(machine, tools(&self.log, &self.clock)));
    }

    /// Has the desk ask the git that `how` makes of a sound one, by the number of its question from one on.
    fn asks_nth(&mut self, how: impl Fn(&Desk, usize, Git) -> Git + Send + Sync + 'static) {
        let sound = machine(&self.folders, &self.checkouts);
        self.desk = Arc::new_cyclic(|desk: &std::sync::Weak<Desk>| {
            let (desk, asked) = (desk.clone(), std::sync::atomic::AtomicUsize::new(0));
            let machine = Machine {
                git: Box::new(move |folder| {
                    let at = asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    let desk = desk.upgrade().expect("the desk that asks");
                    how(&desk, at, (sound.git)(folder))
                }),
                ..machine(&self.folders, &self.checkouts)
            };
            Desk::new(machine, tools(&self.log, &self.clock))
        });
    }
}

/// A git that does not start, as where it is replaced just now, says nothing of a checkout. That is none that git
/// does not read, so nothing is recorded, though nothing stands there either.
#[test]
fn a_git_that_does_not_start_keeps_a_rejection_back() {
    let mut shop = Shop::new();
    shop.pass();
    let one = shop.one();
    shop.asks_git("shop", unstarted);
    let (status, words) = shop.decide(Decides::Rejected, shop.sent(&one));
    assert_eq!(status, 422, "{words}");
    assert!(words.contains("shop: git could not be started"), "{words}");
    assert_eq!(shop.one().decision, None);
    shop.asks_git("shop", |git| git);
    assert_eq!(shop.decide(Decides::Rejected, shop.sent(&one)).0, 202);
}

/// The lock that an acceptance left is found behind a checkout in which git is late, and the words say the way out.
#[test]
fn a_lock_is_found_behind_a_checkout_in_which_git_is_late() {
    let mut shop = Shop::new();
    shop.pass();
    let one = shop.one();
    shop.folders.git(&["clone", "-q", ".", "../before"]);
    let at = |name: &str| shop.folders.at("shop/.git").join(name);
    let (was, old) = (std::fs::read(at("index")).expect("the index"), shop.head());
    drop(shop.begun(Decides::Accepted, shop.sent(&one)));
    std::fs::rename(at("index"), at("index.lock")).expect("the lock");
    std::fs::write(at("index"), was).expect("the index as it was");
    shop.folders.git(&["update-ref", "refs/heads/main", &old]);
    let shops = place(&shop.folders, "shop", 1);
    shop.knows(vec![place(&shop.folders, "before", 2), shops]);
    shop.asks_git("before", |git| {
        git.within(std::time::Duration::ZERO).expect("a pass")
    });
    let (status, words) = shop.decide(Decides::Rejected, shop.sent(&one));
    assert_eq!(status, 409, "{words}");
    assert!(words.contains("index.lock away yourself"), "{words}");
}

/// The lock of another command of git is no acceptance: the no goes through, and the lock stays.
#[test]
fn a_proposal_is_rejected_while_another_command_of_git_holds_the_index() {
    let shop = Shop::new();
    shop.pass();
    let lock = shop.folders.at("shop/.git/index.lock");
    std::fs::write(&lock, "of another").expect("the lock");
    assert_eq!(
        shop.decide(Decides::Rejected, shop.sent(&shop.one())),
        (202, String::new())
    );
    assert_eq!(std::fs::read(&lock).expect("the lock"), b"of another");
}

/// The person's own file lies in no repository. It is written, and no commit is named.
#[test]
fn a_proposal_for_the_persons_own_file_writes_it_and_is_of_no_project() {
    let shop = Shop::new();
    let text = "# Mine\n\n- Answer in short sentences, one thought to each of them.\n- Answer in short sentences, one thought to each of them.\n- Ask before a push.\n";
    shop.folders.write("harness/CLAUDE.md", text);
    assert_eq!(shop.pass(), 2);
    let all = shop.list();
    let of_project = all
        .iter()
        .find(|one| one.project.is_some())
        .expect("the shop's");
    let own = all
        .iter()
        .find(|one| one.project.is_none())
        .expect("their own");
    let set = Some(BTreeSet::from([PROJECT.parse().expect("an id")]));
    let narrowed = shop.page(Listing { set, ..ALL });
    assert_eq!(narrowed.items, std::slice::from_ref(of_project));
    let whole = shop.whole(own.proposal);
    let file = shop.folders.at("harness").join("CLAUDE.md");
    assert_eq!(
        (whole.accepting, whole.blocked),
        (
            Some(Accepting::File {
                file: file.display().to_string()
            }),
            None
        )
    );
    let head = shop.head();
    assert_eq!(shop.decide(Decides::Accepted, shop.sent(own)).0, 202);
    let written = std::fs::read_to_string(file).expect("the file");
    assert_eq!(
        written
            .matches("- Answer in short sentences, one thought to each of them.\n")
            .count(),
        1
    );
    assert_eq!(shop.head(), head);
    let decided = shop.page(Listing {
        decided: Some(true),
        ..ALL
    });
    let [decided] = decided.items.as_slice() else {
        panic!("one is decided");
    };
    assert_eq!(decided.proposal, own.proposal);
    assert_eq!(
        decided.decision.as_ref().and_then(|one| one.commit.clone()),
        None
    );
}

/// The daemon goes between the write of the person's own file and its event: the proposal waits on, and
/// accepting it again records it, with nothing left to write.
#[test]
fn a_written_file_without_its_event_is_found_when_the_person_accepts_again() {
    let shop = Shop::new();
    let line = "- Answer in short sentences, one thought to each of them.\n";
    shop.folders.write(
        "harness/CLAUDE.md",
        &format!("# Mine\n\n{line}{line}- Ask before a push.\n"),
    );
    shop.pass();
    let own = || shop.list().into_iter().find(|one| one.project.is_none());
    let one = own().expect("their own");
    drop(shop.begun(Decides::Accepted, shop.sent(&one)));
    let written = || std::fs::read_to_string(shop.folders.at("harness/CLAUDE.md")).expect("it");
    let stands = written();
    assert_eq!(stands.matches(line).count(), 1, "it is written");
    assert_eq!(shop.pass(), 0, "the file is mended");
    let waits = own().expect("it stays in the list");
    assert_eq!((waits.proposal, waits.decision), (one.proposal, None));
    assert_eq!(shop.whole(one.proposal).blocked, None);

    let (status, words) = shop.decide(Decides::Rejected, shop.sent(&one));
    assert_eq!(status, 409, "{words}");
    assert!(words.contains("is written already"), "{words}");
    assert_eq!(
        (written(), own().expect("it waits").decision),
        (stands.clone(), None)
    );

    assert_eq!(shop.decide(Decides::Accepted, shop.sent(&one)).0, 202);
    assert_eq!(written(), stands);
    let verdict = own()
        .and_then(|own| own.decision)
        .map(|decision| decision.verdict);
    assert_eq!(verdict, Some(ProposalVerdict::Accepted));
}

/// Taken out of the file again, or in a file that says something else by now, the change of the person's own file is
/// rejected as one that was never made.
#[test]
fn a_change_of_the_persons_own_file_that_does_not_stand_is_rejected() {
    let line = "- Answer in short sentences, one thought to each of them.\n";
    let text = format!("# Mine\n\n{line}{line}- Ask before a push.\n");
    for later in [Some(text.clone()), Some("# Mine\n".to_owned()), None] {
        let shop = Shop::new();
        let file = "harness/CLAUDE.md";
        shop.folders.write(file, &text);
        shop.pass();
        let own = || shop.list().into_iter().find(|one| one.project.is_none());
        let one = own().expect("their own");
        drop(shop.begun(Decides::Accepted, shop.sent(&one)));
        match &later {
            Some(text) => shop.folders.write(file, text),
            None => std::fs::remove_file(shop.folders.at(file)).expect("it goes"),
        }
        assert_eq!(
            shop.decide(Decides::Rejected, shop.sent(&one)),
            (202, String::new())
        );
        let verdict = shop
            .whole(one.proposal)
            .proposal
            .decision
            .map(|one| one.verdict);
        assert_eq!(verdict, Some(ProposalVerdict::Rejected));
    }
}

/// Two repositories of one project hold the same file. The change goes to the one that the proposal names, also
/// where the other one stands first.
#[test]
fn of_several_checkouts_the_change_goes_to_the_repository_that_the_proposal_names() {
    let shop = Shop::new();
    shop.pass();
    let one = shop.one();
    let folders = &shop.folders;
    // A worktree on a branch of its own, and another repository with the same files and another first commit.
    folders.git(&["worktree", "add", "-q", "-b", "side", "../a-side"]);
    folders.git(&["clone", "-q", ".", "../b-twin"]);
    folders.git_in("b-twin", &["checkout", "-q", "--orphan", "fresh"]);
    folders.git_in("b-twin", &["commit", "-q", "-m", "Another shop"]);
    folders.git_in("b-twin", &["branch", "-q", "-M", "main"]);
    let names = ["a-side", "b-twin", "shop"];
    let places = names
        .iter()
        .zip(1..)
        .map(|(name, n)| place(folders, name, n));
    shop.knows(places.collect());
    let heads = || names.map(|name| folders.git_in(name, &["rev-parse", "HEAD"]));
    let before = heads();
    let accepting = shop.whole(one.proposal).accepting;
    let Some(Accepting::Commit { repository, .. }) = accepting else {
        panic!("a commit: {accepting:?}");
    };
    assert_eq!(repository, folders.at("shop").display().to_string());
    assert_eq!(shop.decide(Decides::Accepted, shop.sent(&one)).0, 202);
    let after = heads();
    assert_eq!(after[..2], before[..2]);
    assert_ne!(after[2], before[2]);
    let workspace = shop.one().decision.and_then(|decision| decision.workspace);
    assert_eq!(workspace, place(folders, "shop", 3).workspace);
}

/// A shallow clone cannot say which repository it is. With two that fit nobody knows which one is meant.
#[test]
fn a_change_that_fits_two_repositories_that_nobody_can_tell_apart_is_refused() {
    let shop = Shop::new();
    let url = format!("file://{}", shop.folders.at("shop").display()).replace('\\', "/");
    for name in ["one", "two"] {
        let to = format!("../{name}");
        shop.folders
            .git(&["clone", "-q", "--depth", "1", &url, &to]);
    }
    // The pass needs the history, so it looks at the whole repository, and the clones come later.
    shop.pass();
    let one = shop.one();
    let folders = &shop.folders;
    shop.knows(vec![place(folders, "one", 1)]);
    assert_eq!(shop.whole(one.proposal).blocked, None, "one alone fits");
    shop.knows(vec![place(folders, "one", 1), place(folders, "two", 2)]);
    let blocked = shop.whole(one.proposal).blocked.expect("two fit");
    assert_eq!(blocked.reason, BlockedBy::Unread);
    assert!(
        blocked.why.contains("more than one repository"),
        "{}",
        blocked.why
    );
    let (status, words) = shop.decide(Decides::Accepted, shop.sent(&one));
    assert_eq!(status, 422, "{words}");
    for name in ["one", "two"] {
        assert_eq!(folders.git_in(name, &["status", "--porcelain"]), "");
        assert_eq!(
            folders.git_in(name, &["rev-list", "--count", "HEAD"]),
            "1\n"
        );
    }
}

/// What makes another git of a sound one.
type How = fn(Git) -> Git;

/// A git that gives no answer in its time.
fn late(git: Git) -> Git {
    git.within(std::time::Duration::ZERO).expect("a pass")
}

/// A git that does not start: no system gives a program such a variable.
fn unstarted(git: Git) -> Git {
    git.with("GIT_CONFIG_GLOBAL", "no\0file")
}

/// The change fits two shallow clones, and git gives no answer in one of them at any of the questions of an
/// acceptance: it is late, it does not start, or the daemon stops. The other is not taken for the only one that fits,
/// and the person is told in which one git gave no answer.
#[test]
fn a_checkout_that_gives_no_answer_may_be_the_one_that_is_meant() {
    let mut shop = Shop::new();
    let url = format!("file://{}", shop.folders.at("shop").display()).replace('\\', "/");
    for name in ["one", "two"] {
        let to = format!("../{name}");
        shop.folders
            .git(&["clone", "-q", "--depth", "1", &url, &to]);
    }
    shop.pass();
    let one = shop.one();
    let clones = ["one", "two"].map(|name| place(&shop.folders, name, 1));
    shop.knows(clones.into());
    let how: [Option<How>; 3] = [Some(late), Some(unstarted), None];
    // The two are asked how the file stands, and then whether the change can be made. Behind the last pair both fit
    // again, as soon as they are asked once more.
    for (first, last, silent) in [
        (1, 1, "one"),
        (2, 2, "two"),
        (3, 3, "one"),
        (4, 4, "two"),
        (1, 2, "two"),
    ] {
        for how in how {
            shop.asks_nth(move |desk, at, git| match how {
                _ if !(first..=last).contains(&at) => git,
                Some(how) => how(git),
                None => {
                    desk.stops();
                    git
                }
            });
            let (status, words) = shop.decide(Decides::Accepted, shop.sent(&one));
            assert_eq!(status, 422, "{first} {last}: {words}");
            let says = format!("{silent}, another checkout of its project");
            assert!(words.contains(&says) || how.is_none(), "{first}: {words}");
            for name in ["one", "two"] {
                let commits = (shop.folders).git_in(name, &["rev-list", "--count", "HEAD"]);
                assert_eq!(commits, "1\n", "{first} {last}: {name}");
            }
        }
    }
    shop.asks_git("two", late);
    let blocked = shop.whole(one.proposal).blocked.expect("nobody can say");
    assert_eq!(blocked.reason, BlockedBy::Unread);
}

/// A git that gives no answer keeps no acceptance back where nobody doubts which checkout is meant: the only one, as
/// soon as it answers, and the one that says that it is the repository, whatever another one does. Nor does a worktree
/// that is gone or was emptied, in which no git starts, beside a clone that cannot say which repository it is.
#[test]
fn a_checkout_that_gives_no_answer_keeps_back_no_change_that_is_meant_for_another() {
    let mut shop = Shop::new();
    shop.pass();
    let one = shop.one();
    shop.asks_nth(|_, at, git| if at == 1 { late(git) } else { git });
    let accepted = shop.decide(Decides::Accepted, shop.sent(&one));
    assert_eq!(accepted.0, 202, "{}", accepted.1);

    let mut shop = Shop::new();
    shop.pass();
    shop.folders.git(&["clone", "-q", ".", "../yard"]);
    let (yard, head) = (place(&shop.folders, "yard", 1), shop.head());
    shop.knows(vec![yard, place(&shop.folders, "shop", 2)]);
    shop.asks_git("yard", late);
    let accepted = shop.decide(Decides::Accepted, shop.sent(&shop.one()));
    assert_eq!(accepted.0, 202, "{}", accepted.1);
    assert_ne!(shop.head(), head);

    let shop = Shop::new();
    let url = format!("file://{}", shop.folders.at("shop").display()).replace('\\', "/");
    shop.folders
        .git(&["clone", "-q", "--depth", "1", &url, "../clone"]);
    shop.pass();
    let one = shop.one();
    std::fs::create_dir(shop.folders.at("empty")).expect("a folder");
    let all = ["gone", "empty", "clone"].map(|name| place(&shop.folders, name, 1));
    shop.knows(all.into());
    let accepted = shop.decide(Decides::Accepted, shop.sent(&one));
    assert_eq!(accepted.0, 202, "{}", accepted.1);
}

/// A page starts behind the last one, whatever was decided, and all pages together are the list.
#[test]
fn the_pages_of_the_list_are_the_list() {
    let shop = Shop::new();
    for name in ["a", "b", "c"] {
        shop.folders.write(
            &format!("shop/{name}/AGENTS.md"),
            "- Read `src/list.rs` before you sort the items.\n",
        );
    }
    shop.folders.commit();
    assert_eq!(shop.pass(), 4);
    let all = shop.list();
    shop.clock
        .advance(hive_core::time::Duration::from_millis(1_000).expect("a second"));
    assert_eq!(shop.decide(Decides::Rejected, shop.sent(&all[1])).0, 202);
    let whole = shop.list();
    assert_eq!(whole.len(), 4);
    assert_eq!(
        whole[3].proposal, all[1].proposal,
        "the decided one is last"
    );
    let (mut pages, mut after) = (Vec::new(), None);
    loop {
        let page = shop.page(Listing {
            after,
            most: 1,
            ..ALL
        });
        assert_eq!(page.items.len(), 1);
        pages.extend(page.items);
        let Some(next) = page.next else { break };
        after = Some(Spot::named(next.as_str()).expect("the token of a page"));
    }
    assert_eq!(pages, whole);
    let ids: Vec<ProposalId> = whole.iter().map(|one| one.proposal).collect();
    let kept = shop.log.proposals();
    let kept: Vec<ProposalId> = kept.all().iter().map(|one| one.proposed.id).collect();
    assert_eq!(ids, kept);
}

/// What waits and can be accepted no more is counted once over the pages, on the one where it would stand. It is
/// read by its id and can be rejected, and then it is listed.
#[test]
fn what_the_list_leaves_out_is_counted_and_can_be_rejected() {
    let shop = Shop::new();
    for name in ["a", "b", "c"] {
        shop.folders.write(
            &format!("shop/{name}/AGENTS.md"),
            "- Read `src/list.rs` before you sort the items.\n",
        );
    }
    shop.folders.commit();
    assert_eq!(shop.pass(), 4);
    let whole = shop.page(ALL);
    assert_eq!((whole.items.len(), whole.left_out), (4, Count::ZERO));
    let gone = [&whole.items[1], &whole.items[3]];
    for one in gone {
        let file = one.file.as_deref().expect("its file");
        let file = format!("shop/{file}");
        shop.folders.write(&file, "- Sort the items yourself.\n");
    }
    shop.folders.commit();
    let (mut pages, mut after) = (Vec::new(), None);
    loop {
        let page = shop.page(Listing {
            after,
            most: 1,
            ..ALL
        });
        pages.push((page.items[0].proposal, page.left_out.get()));
        let Some(next) = page.next else { break };
        after = Some(Spot::named(next.as_str()).expect("the token of a page"));
    }
    let here = [&whole.items[0], &whole.items[2]].map(|one| one.proposal);
    assert_eq!(pages, [(here[0], 0), (here[1], 2)]);
    let decided = |decided: bool| {
        let page = shop.page(Listing {
            decided: Some(decided),
            ..ALL
        });
        (page.items.len(), page.left_out.get())
    };
    assert_eq!((decided(false), decided(true)), ((2, 2), (0, 0)));

    let blocked = shop.whole(gone[0].proposal).blocked;
    let reason = blocked.map(|blocked| blocked.reason);
    assert_eq!(reason, Some(BlockedBy::ChangedSince));
    assert_eq!(shop.decide(Decides::Rejected, shop.sent(gone[0])).0, 202);
    assert_eq!((decided(false), decided(true)), ((2, 1), (1, 0)));
}

/// Where a harness has no folder known, the person's own file is the one that nobody finds, and no checkout.
#[test]
fn a_file_of_the_person_without_a_folder_is_no_missing_checkout() {
    let reasons = [Stop::NoFolder, Stop::NoCheckout].map(|stop| stop.reason());
    assert_eq!(reasons, [BlockedBy::NoFile, BlockedBy::NoCheckout]);
    let exchanged = Stop::Refused(Refusal::OtherRepository).reason();
    assert_eq!(exchanged, BlockedBy::NoCheckout);
}

/// Whom a read of a proposal is refused, a decision is refused as well. The other way round it does not hold:
/// where the process of a live session is not known, nothing is decided and the reads go on. So a client that was
/// refused a decision and is given the proposal shows the sentence that it came with.
#[test]
fn whom_a_read_is_refused_a_decision_is_refused() {
    let session = SessionId::new(at(0), [7; 10]);
    let proposal = ProposalId::new(at(0), [8; 10]);
    let untold = [
        Untold::Gone,
        Untold::Ended,
        Untold::Bare,
        Untold::Refused,
        Untold::Unanswered,
        Untold::AnotherUsers,
        Untold::Hidden,
        Untold::HiddenBelow(session, 41),
    ];
    let mut whose: Vec<Whose> = untold.map(Whose::Untold).to_vec();
    whose.extend([Whose::Session(session, 41), Whose::NoSession]);
    let mut decision_alone = Vec::new();
    for whose in whose {
        for (unheld, closed) in [
            (None, None),
            (Some(session), None),
            (None, Some((session, 41))),
        ] {
            let judged = |persons| not_the_persons(whose, persons, unheld, closed).is_some();
            let read = judged(Persons::Conversation);
            let decision = judged(Persons::Command(Commanded::Decide(proposal)));
            assert!(decision || !read, "{whose:?} {unheld:?} {closed:?}");
            if decision && !read {
                decision_alone.push((whose, unheld.is_some()));
            }
        }
    }
    assert!(decision_alone.contains(&(Whose::NoSession, true)));
    assert!(!decision_alone.contains(&(Whose::NoSession, false)));
}

/// The key of a place orders as `Proposals::all` does: the greatest saving first, none last.
#[test]
fn a_place_of_the_list_is_one_of_the_order_of_the_proposals() {
    let spot = |saving: Option<u64>, made: i64, id: u8| {
        let key = saving.map_or(1, |saving| {
            i64::try_from(saving).map_or(i64::MIN, |key| -key)
        });
        Spot {
            sort: 0,
            key,
            made,
            id: Uuid::from_bytes([id; 16]),
        }
    };
    let order = [
        spot(Some(hive_core::cost::MAX_EXACT), 5, 1),
        spot(Some(2), 9, 1),
        spot(Some(1), 3, 1),
        spot(Some(1), 3, 2),
        spot(Some(1), 4, 1),
        spot(Some(0), 1, 1),
        spot(None, 1, 1),
    ];
    assert!(order.is_sorted(), "{order:?}");
    for one in order {
        assert_eq!(Spot::named(&one.text()), Some(one));
    }
    for text in [
        "",
        "p.",
        "i.0.1.1.x",
        "p.0.01.1.00000000-0000-0000-0000-000000000000",
    ] {
        assert_eq!(Spot::named(text), None, "{text}");
    }
}

#[test]
fn a_diff_that_nobody_was_shown_whole_is_not_accepted() {
    let long = "x".repeat(super::super::desk::SHOWN_WHOLE + 1);
    let reason = |text: Option<String>| match readable(text) {
        Ok((_, Err(stop))) | Err(stop) => stop.reason(),
        Ok((_, Ok(offered))) => panic!("it is offered: {offered}"),
    };
    assert_eq!(reason(Some(long)), BlockedBy::NotShown);
    assert_eq!(reason(None), BlockedBy::NotShown);
    assert_eq!(reason(Some("no diff".to_owned())), BlockedBy::Unread);
}

#[test]
fn the_reads_are_the_persons_and_the_decision_is_judged_as_a_command() {
    let persons = ["proposals.list", "proposals.get", "proposals.sets"];
    assert!(
        persons
            .iter()
            .all(|route| ProposalsServe.the_persons(route))
    );
    assert!(!ProposalsServe.the_persons("proposals.decide"));
}

/// What the daemon knows of the files, once a session started in the shop.
fn known(folders: &Folders) -> Vec<Place> {
    let files = OfFiles::read(&folders.at("home"), folders.ids(), &FilesOnDisk, None);
    let shop = folder_there(&folders.at("shop")).expect("the shop stands");
    checkouts(&files.with_the_checkout_of(&shop, &FilesOnDisk))
}

/// The checkout at `folder` of a project, spelled as a session there reports it.
fn checkout(folders: &Folders, folder: &str, project: &str) -> Place {
    let at = folder_there(&folders.at(folder)).expect("it stands");
    Place {
        project: project.parse().expect("an id"),
        folder: at.as_str().into(),
        workspace: Some(at.workspace(folders.ids().node)),
    }
}

/// A repository that may not carry files of Hive is known by the home alone, and what the home says of one that does
/// goes before what stands in it.
#[test]
fn a_checkout_is_one_with_its_project_file_or_one_that_the_home_lists() {
    const CLIENT: &str = "019a3c00-0000-7000-8000-000000000008";
    let folders = Folders::new();
    folders.write("shop/AGENTS.md", "# Shop\n");
    folders.commit();
    assert_eq!(known(&folders), [checkout(&folders, "shop", PROJECT)]);
    folders.lists_the_shop();
    assert_eq!(known(&folders), [checkout(&folders, "shop", CLIENT)]);
    let own = format!("id = \"{PROJECT}\"\nname = \"shop\"\n");
    folders.write("shop/.hive/project.toml", &own);
    assert_eq!(known(&folders), [checkout(&folders, "shop", CLIENT)]);
}

/// A session can write the project file of its repository, so a folder that such a file names is not looked through.
/// Nor is one that the home lists and that is no repository.
#[test]
fn neither_what_a_repository_lists_nor_a_folder_that_is_none_is_a_checkout() {
    let folders = Folders::new();
    folders.write("other/AGENTS.md", "# Other\n");
    folders.git_in("other", &["init", "-q", "-b", "main"]);
    let listing = |folder: &str| {
        let at = folders.at(folder);
        format!(
            "\n[[workspace]]\npath = {:?}\n",
            at.to_str().expect("a text")
        )
    };
    let own = format!("id = \"{PROJECT}\"\nname = \"shop\"\n");
    folders.write("shop/.hive/project.toml", &(own + &listing("other")));
    folders.write(
        "home/projects/plain/project.toml",
        &("id = \"019a3c00-0000-7000-8000-000000000009\"\n".to_owned() + &listing("person")),
    );
    assert_eq!(known(&folders), [checkout(&folders, "shop", PROJECT)]);
    std::fs::create_dir(folders.at("person/.git")).expect("a folder");
    let names: Vec<_> = known(&folders).into_iter().map(|one| one.folder).collect();
    assert_eq!(names.len(), 2, "{names:?}");
}

/// The saving is reckoned by the requests of the seven days before the pass, at the prices of the home.
#[test]
fn a_proposal_says_what_it_saves_a_day() {
    let folders = Folders::new();
    folders.write("shop/AGENTS.md", "# Shop\n");
    folders.commit();
    let rule = "- Ask before you delete a file that is not yours.\n";
    folders.write("harness/CLAUDE.md", &format!("# Mine\n\n{rule}{rule}"));
    let shop = Shop::over(folders);
    let made = |n: usize| format!("019a3c00-0000-7000-8000-{n:012x}");
    let event = |n: usize, second: i64, of: serde_json::Value| {
        let mut event = json!({
            "id": made(0x9000 + n), "at": at(second), "node": made(8), "source": "hive", "run": made(0x100),
            "agent": made(5), "session": made(6), "turn": made(7), "actor": null,
        });
        let event = event.as_object_mut().expect("an object");
        event.extend(of.as_object().expect("an object").clone());
        serde_json::to_string(&event).expect("it is written")
    };
    let person = json!({ "kind": "person", "person": made(9) });
    let mut texts = vec![event(
        0,
        0,
        json!({
            "agent": null, "session": null, "turn": null, "actor": person, "kind": "run.started", "version": 1,
            "data": {
                "project": PROJECT, "name": "one", "trigger": "person", "parent": null, "step": null,
                "loop": null, "shape": null, "ticket": null, "owner": made(9),
            },
        }),
    )];
    const DAY: i64 = 24 * 60 * 60;
    let asked = |n: usize, second: i64| {
        event(
            n,
            second,
            json!({
                "kind": "model_request.completed", "version": 2,
                "data": {
                    "harness_id": null, "model": "deep-model",
                    "tokens": { "input": 1, "output": 1, "cache_read": 9_000, "cache_write": [] },
                    "billing": { "conditions": [], "uses": [], "uses_unreported": true },
                },
            }),
        )
    };
    // Two a day, and more before the week.
    texts.extend((1..=14).map(|n| asked(n, 1 - 3 * DAY)));
    texts.extend((15..=80).map(|n| asked(n, 1 - 8 * DAY)));
    shop.log.held().append(texts).expect("the store appends");
    assert_eq!(shop.pass(), 1);
    // Fifty bytes are twelve tokens, each a thousandth of a dollar, sent twice a day.
    let saving = Money::from_dollars("0.024").expect("an amount");
    assert_eq!(shop.one().saving_per_day, Some(saving));
}

/// The daemon stops while git hangs in the checkout that a pass asks about. Git is ended long before its own time is
/// up, and the stop waits for that, since the program may end right after it: then nobody ends a git any more. The
/// pass records nothing, not even the change of the person's own file, for which it needs no git.
#[test]
fn a_stop_waits_for_the_git_of_a_pass_which_records_nothing() {
    let shop = Shop::new();
    let line = "- Answer in short sentences, one thought to each of them.\n";
    let own = format!("# Mine\n\n{line}{line}- Ask before a push.\n");
    shop.folders.write("harness/CLAUDE.md", &own);
    let endless = Endless::of(&shop.folders);
    let desk = Desk::new(shop.with_settings(&endless), tools(&shop.log, &shop.clock));
    let desk = Arc::new(desk);
    let growth = Growth::new(None);
    // Git has ten seconds.
    let grace = std::time::Duration::from_secs(8);
    let again = || unreachable!("no look fails");
    let following = Following::start(Arc::clone(&desk), growth.watch(), grace, again);
    let passes = Arc::clone(&desk);
    let (ends, ended) = std::sync::mpsc::channel();
    let pass = std::thread::spawn(move || ends.send(passes.proposes()));
    let _held = endless.once_read();
    following.expect("it starts").stop();
    let mut runtime = tokio::runtime::Builder::new_current_thread();
    let runtime = runtime.enable_time().build().expect("a runtime");
    let at_once = desk.is_quiet(std::time::Duration::ZERO);
    assert!(runtime.block_on(at_once), "a git is left after the stop");
    let says = "the daemon stops, and what git had not said yet is not known";
    let ended = ended.recv_timeout(grace);
    assert_eq!(ended.expect("git is ended"), Err(says.to_owned()));
    assert!(pass.join().is_ok() && shop.list().is_empty());
    // Without the stop it finds both.
    assert_eq!(shop.pass(), 2);
}

/// The daemon stops as an acceptance asks git: how the file stands, whether its change can be made, and then for the
/// commit. Until then the proposal is refused and nothing has changed. The git of the commit hears of no stop, so no
/// change is left half made. A rejection that cannot ask what stands is refused as well.
#[test]
fn a_decision_changes_nothing_or_the_whole_as_the_daemon_stops() {
    let mut shop = Shop::new();
    assert_eq!(shop.pass(), 1);
    let (one, text, head) = (shop.one(), shop.file(), shop.head());
    for nth in 1..=3 {
        shop.asks_nth(move |desk, at, git| {
            if at == nth {
                desk.stops();
            }
            git
        });
        let (status, words) = shop.decide(Decides::Accepted, shop.sent(&one));
        assert_eq!(status == 202, nth == 3, "{nth}: {status} {words}");
        assert_eq!(shop.folders.git(&["status", "--porcelain"]), "", "{nth}");
        if nth < 3 {
            assert_eq!((shop.head(), shop.file()), (head.clone(), text.clone()));
            let (status, words) = shop.decide(Decides::Rejected, shop.sent(&one));
            assert_ne!(status, 202, "{nth}: {words}");
        }
    }
    assert_eq!(shop.file(), text.replace("src/list.rs", "src/items.rs"));
    assert_ne!(shop.head(), head);
}

/// What a list asks hears of the stop as well. A proposal that fits its file no more is left out of a list, and stays
/// in it where nobody can say that.
#[test]
fn a_list_hears_nothing_of_git_once_the_daemon_stops() {
    let shop = Shop::new();
    assert_eq!(shop.pass(), 1);
    shop.folders.write("shop/AGENTS.md", "# Shop\n");
    shop.folders.commit();
    assert!(shop.list().is_empty());
    shop.desk.stops();
    assert_eq!(shop.list().len(), 1);
}

mod instructed;
