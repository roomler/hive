//! What the sessions are said to have started with, over the same shop.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Barrier, OnceLock, mpsc};
use std::thread::yield_now;

use hive_api::contract::proposals::{AfterChange, AfterMeasure, MeasureView, ShareView};
use hive_core::clock::Clock as _;
use hive_core::cost::Count;
use hive_core::event::session::{
    ChangeStands, Instructed, InstructedOn, InstructionHeld, TextHash,
};
use hive_core::event::workspace::{Folder, Recorded, System};
use hive_core::event::{Data, ReadEvent};
use hive_core::id::{ProjectId, RunId};
use hive_core::name::RunName;
use hive_store::contract::{
    BlobError, Blobs, Counts, Difference, KindOrFamily, Page, Passed, Position, ReadError, Scope,
    StoreError, Stored,
};
use serde_json::Value;
use uuid::Uuid;

use super::*;
use crate::daemon::proposals::after::rose;
use crate::daemon::proposals::instructed::Follows;
use crate::daemon::served::Writing;
use crate::daemon::sources::Hand;
use crate::daemon::through::Appends;

const HOUR: i64 = 60 * 60;
const DAY: i64 = 24 * HOUR;

/// How long a test waits for a thread that is broken.
const WAIT: std::time::Duration = std::time::Duration::from_secs(60);

fn id(sort: usize, n: usize) -> String {
    format!("01b90620-0000-7000-8000-{sort:04x}{n:08x}")
}

/// A session that starts, and where. Each has a run and a workspace of its own.
struct Starts<'a> {
    n: usize,
    second: i64,
    project: &'a str,
    /// The top of the checkout, `None` where it lies in none.
    checkout: Option<&'a str>,
    system: System,
    node: Option<&'a str>,
}

impl Starts<'_> {
    fn of(n: usize, second: i64) -> Self {
        Starts {
            n,
            second,
            project: PROJECT,
            checkout: Some("shop"),
            system: System::here(),
            node: None,
        }
    }
}

/// A system that is not this one.
fn away() -> System {
    if System::here() == System::Windows {
        System::Linux
    } else {
        System::Windows
    }
}

impl Shop {
    fn append(&self, events: &[Value]) {
        let texts: Vec<String> = events.iter().map(Value::to_string).collect();
        for text in &texts {
            let read = ReadEvent::from_text(serde_json::from_str(text).expect("JSON"));
            assert!(matches!(read, Ok(ReadEvent::Read(_))), "{read:?}");
        }
        self.log.held().append(texts).expect("it appends");
    }

    fn event(&self, of: &Starts<'_>, sort: usize, kind: &str, data: Value) -> Value {
        let node = of.node.map(str::to_owned);
        let is = |kinds: &[&str], id: String| kinds.contains(&kind).then_some(id);
        json!({
            "id": id(sort, of.n), "at": at(of.second),
            "node": node.unwrap_or_else(|| self.desk.tools.node.to_string()), "source": "hive",
            "run": is(&["run.started", "session.started"], id(4, of.n)),
            "agent": is(&["session.started"], id(5, of.n)),
            "session": is(&["session.started"], id(6, of.n)), "turn": null,
            "actor": (kind == "run.started").then(|| json!({ "kind": "person", "person": id(7, 1) })),
            "kind": kind, "version": 1, "data": data,
        })
    }

    /// The common folder of the repository of a checkout, which each of its worktrees shares. A folder that git
    /// did not make stands for itself.
    fn common(&self, top: &str) -> String {
        let kept = self.folders.at(top).join(".git");
        match std::fs::read_to_string(&kept) {
            Ok(link) if link.contains("/shop/.git/worktrees/") => "shop/.git".to_owned(),
            Ok(link) => panic!("a worktree of another repository: {link}"),
            Err(_) => format!("{top}/.git"),
        }
    }

    /// A session starts, and the daemon records where, as the ingest does.
    fn starts(&self, of: &Starts<'_>) {
        let folder = |path: &str| {
            let at = self.folders.at(path).display().to_string();
            Folder::new(at).expect("a folder")
        };
        let recorded = Recorded {
            workspace: id(8, of.n).parse().expect("an id"),
            system: of.system,
            folder: folder("somewhere"),
            resolved: Some(folder("somewhere")),
            source: None,
            checkout: of.checkout.map(folder),
            repository: of.checkout.map(|top| folder(&self.common(top))),
        };
        let run = json!({
            "project": of.project, "name": "invented", "trigger": "person", "parent": null, "step": null,
            "loop": null, "shape": null, "ticket": null, "owner": id(7, 1),
        });
        let started =
            json!({ "harness": "claude-code", "workspace": id(8, of.n), "harness_id": null });
        self.append(&[
            self.event(of, 1, "session.started", started),
            self.event(of, 2, "run.started", run),
            self.event(of, 3, "workspace.recorded", json!(recorded)),
        ]);
    }

    fn looks(&self, follows: &mut Follows) -> usize {
        let reader = self.log.reader().expect("a reader");
        follows
            .looks(&self.desk, reader.as_ref())
            .expect("it looks")
    }

    /// What is said of each session, by its number, of each change with what was held.
    fn told(&self) -> BTreeMap<usize, Vec<(ProposalId, InstructionHeld)>> {
        let reader = self.log.reader().expect("a reader");
        let most = std::num::NonZeroUsize::new(10_000).expect("a number");
        let page = reader.read(&Scope::All, None, most).expect("it reads");
        let events = page.entries.iter().filter_map(|entry| entry.event());
        let told = events.filter_map(|stored| {
            let ReadEvent::Read(event) = &stored.event else {
                return None;
            };
            let Data::SessionInstructed(Instructed { about, on }) = &event.data else {
                return None;
            };
            let n = (0..100).find(|n| id(1, *n) == about.to_string());
            let n = n.expect("a session of the test");
            assert_eq!(event.session.map(|of| of.to_string()), Some(id(6, n)));
            assert_eq!(event.run.map(|of| of.to_string()), Some(id(4, n)));
            let InstructedOn::Started { changes } = on;
            let changes = changes.iter().map(|one| (one.proposal, one.held.clone()));
            Some((n, changes.collect()))
        });
        told.collect()
    }

    /// The change of the shop, accepted.
    fn accepted(&self) -> ProposalId {
        self.pass();
        let all = self.list();
        let one = all.iter().find(|one| one.project.is_some());
        let one = one.expect("the change of the shop");
        assert_eq!(self.decide(Decides::Accepted, self.sent(one)).0, 202);
        one.proposal
    }

    /// The second that it is now.
    fn second(&self) -> i64 {
        (self.clock.now().unix_millis() - at(0).unix_millis()) / 1_000
    }

    fn goes_on(&self, seconds: i64) {
        self.clock.advance(
            hive_core::time::Duration::from_millis(seconds.unsigned_abs() * 1_000).expect("a time"),
        );
    }
}

fn text(text: &str, stands: ChangeStands) -> InstructionHeld {
    InstructionHeld::Text {
        hash: TextHash::of(text),
        stands,
    }
}

/// Four checkouts of one repository: the one that has the commit, a worktree that has it not, one whose line
/// was rewritten, and one without the file.
#[test]
fn each_session_after_an_acceptance_is_reported_with_the_text_of_its_own_checkout() {
    let shop = Shop::new();
    let mut follows = Follows::default();
    shop.pass();
    shop.starts(&Starts::of(1, 1));
    assert_eq!(shop.looks(&mut follows), 0, "nothing was accepted");
    let folders = &shop.folders;
    for name in ["old", "other", "without"] {
        folders.git(&["worktree", "add", "-q", "--detach", &format!("../{name}")]);
    }
    let before = shop.file();
    shop.goes_on(1);
    let one = shop.accepted();
    let other = before.replace("src/list.rs", "src/all.rs");
    folders.write("other/AGENTS.md", &other);
    std::fs::remove_file(folders.at("without/AGENTS.md")).expect("the file goes");
    let names = ["shop", "old", "other", "without"];
    for (name, n) in names.iter().zip(2..) {
        shop.starts(&Starts {
            checkout: Some(name),
            ..Starts::of(n, 2)
        });
    }
    assert_eq!(shop.looks(&mut follows), 4);
    let absent = InstructionHeld::Absent {
        stands: ChangeStands::Neither,
    };
    let held = [
        text(&shop.file(), ChangeStands::After),
        text(&before, ChangeStands::Before),
        text(&other, ChangeStands::Neither),
        absent,
    ];
    let told: BTreeMap<_, _> = (2..).zip(held.map(|held| vec![(one, held)])).collect();
    assert_eq!(shop.told(), told);

    // Each start is reported once, also by a daemon that starts anew. The first one began before the acceptance.
    assert_eq!(shop.looks(&mut follows), 0);
    assert_eq!(shop.looks(&mut Follows::default()), 0);
    // A later one is reported as its checkout is then.
    folders.write("old/AGENTS.md", &shop.file());
    shop.starts(&Starts {
        checkout: Some("old"),
        ..Starts::of(9, 2)
    });
    assert_eq!(shop.looks(&mut follows), 1);
    assert_eq!(
        shop.told()[&9],
        [(one, text(&shop.file(), ChangeStands::After))]
    );
}

#[test]
fn a_session_that_the_change_is_not_for_is_not_reported() {
    let shop = Shop::new();
    let mut follows = Follows::default();
    shop.accepted();
    let folders = &shop.folders;
    folders.git(&["clone", "-q", ".", "../twin"]);
    folders.git_in("twin", &["checkout", "-q", "--orphan", "fresh"]);
    folders.git_in("twin", &["commit", "-q", "-m", "Another shop"]);
    let node = id(9, 1);
    let of = |n: usize| Starts::of(n, 101);
    shop.goes_on(100);
    let not = [
        Starts {
            project: "019a3c00-0000-7000-8000-000000000007",
            ..of(1)
        },
        // Another repository of the same project, and none at all.
        Starts {
            checkout: Some("twin"),
            ..of(2)
        },
        Starts {
            checkout: None,
            ..of(3)
        },
        Starts {
            system: away(),
            ..of(4)
        },
        Starts {
            node: Some(&node),
            ..of(5)
        },
        // It started more than a minute ago.
        Starts {
            second: 40,
            ..of(6)
        },
    ];
    for one in &not {
        shop.starts(one);
    }
    assert_eq!(shop.looks(&mut follows), 0);
    assert_eq!(shop.told(), BTreeMap::new());
    shop.starts(&Starts {
        second: 41,
        ..of(7)
    });
    assert_eq!(shop.looks(&mut follows), 1);
    let report = shop.event_of("session.instructed");
    assert_eq!(report["at"], json!(at(101)), "the time of the look");
}

/// Nobody can say of which repository its file is, so every checkout of its project is asked.
#[test]
fn a_change_that_names_no_repository_is_asked_about_in_each_of_its_project() {
    let shop = Shop::new();
    shop.accepted();
    shop.another_accepted(1, 2, |made| {
        let data = made["data"].as_object_mut().expect("the data");
        data.remove("repository").expect("it names one");
        made["version"] = json!(1);
    });
    let folders = &shop.folders;
    folders.git(&["clone", "-q", ".", "../twin"]);
    folders.git_in("twin", &["checkout", "-q", "--orphan", "fresh"]);
    folders.git_in("twin", &["commit", "-q", "-m", "Another shop"]);
    shop.goes_on(HOUR);
    shop.starts(&Starts {
        checkout: Some("twin"),
        ..Starts::of(1, HOUR)
    });
    shop.starts(&Starts::of(2, HOUR));
    assert_eq!(shop.looks(&mut Follows::default()), 2);
    let told = shop.told();
    assert_eq!((told[&1].len(), told[&2].len()), (1, 2));
    assert_eq!(told[&1][0].0.to_string(), id(12, 1));
}

/// Where git does not say in time which repository a checkout is of, nobody knows that its file is that of the change.
#[test]
fn a_checkout_whose_repository_nobody_can_say_is_not_reported() {
    let mut shop = Shop::new();
    shop.accepted();
    shop.starts(&Starts::of(1, 1));
    shop.asks_git("shop", |git| {
        git.within(std::time::Duration::ZERO).expect("a pass")
    });
    assert_eq!(shop.looks(&mut Follows::default()), 0);
    shop.asks_git("shop", |git| git);
    assert_eq!(shop.looks(&mut Follows::default()), 1);
}

/// Nobody can say where a change stands whose diff is gone, and the others are reported without it.
#[test]
fn a_diff_that_is_gone_costs_no_other_change_its_report() {
    let shop = Shop::new();
    let one = shop.accepted();
    shop.another_accepted(1, 1, |made| {
        let diff = made["data"]["diff"].as_str().expect("the diff");
        let (body, last) = diff.split_at(diff.len() - 1);
        let last = if last == "0" { "1" } else { "0" };
        made["data"]["diff"] = json!(format!("{body}{last}"));
    });
    shop.goes_on(1);
    shop.starts(&Starts::of(1, 2));
    let kept = shop.log.proposals();
    let accepted = kept.all().into_iter().filter(|one| one.decision.is_some());
    assert_eq!(accepted.count(), 2);
    assert_eq!(shop.looks(&mut Follows::default()), 1);
    let told: Vec<_> = shop.told()[&1].iter().map(|(change, _)| *change).collect();
    assert_eq!(told, [one]);
}

#[test]
fn a_change_is_asked_about_for_ninety_days() {
    let shop = Shop::new();
    let mut follows = Follows::default();
    shop.accepted();
    shop.goes_on(90 * DAY);
    shop.starts(&Starts::of(1, 90 * DAY));
    assert_eq!(shop.looks(&mut follows), 1);
    shop.goes_on(1);
    shop.starts(&Starts::of(2, 90 * DAY));
    assert_eq!(shop.looks(&mut follows), 0);
    assert_eq!(shop.told().len(), 1);
}

/// It is carried by every session of the person here, in a repository or not.
#[test]
fn the_persons_own_file_is_reported_for_each_session() {
    let shop = Shop::new();
    let line = "- Answer in short sentences, one thought to each of them.\n";
    let before = format!("# Mine\n\n{line}{line}- Ask before a push.\n");
    shop.folders.write("harness/CLAUDE.md", &before);
    shop.pass();
    let own = shop.list().into_iter().find(|one| one.project.is_none());
    let own = own.expect("their own");
    assert_eq!(shop.decide(Decides::Accepted, shop.sent(&own)).0, 202);
    shop.starts(&Starts {
        checkout: None,
        ..Starts::of(1, 1)
    });
    assert_eq!(shop.looks(&mut Follows::default()), 1);
    let after = std::fs::read_to_string(shop.folders.at("harness/CLAUDE.md")).expect("the file");
    let told = shop.told();
    assert_eq!(
        told[&1],
        [(own.proposal, text(&after, ChangeStands::After))]
    );
    // Of the change of the shop, that waits still, nothing is said, and of one that was rejected neither.
    let of_shop = shop.one_of_the_shop();
    assert_eq!(shop.decide(Decides::Rejected, shop.sent(&of_shop)).0, 202);
    shop.starts(&Starts::of(2, 1));
    assert_eq!(shop.looks(&mut Follows::default()), 1);
    assert_eq!(shop.told()[&2].len(), 1);
    // The file of another system is not the one that lies here.
    shop.starts(&Starts {
        checkout: None,
        system: away(),
        ..Starts::of(3, 1)
    });
    assert_eq!(shop.looks(&mut Follows::default()), 0);
}

impl Shop {
    fn one_of_the_shop(&self) -> ProposalView {
        let all = self.list().into_iter();
        let mut its = all.filter(|one| one.project.is_some());
        its.next().expect("the change of the shop")
    }

    /// The text of the one event of a kind.
    fn event_of(&self, kind: &str) -> Value {
        let reader = self.log.reader().expect("a reader");
        let most = std::num::NonZeroUsize::new(10_000).expect("a number");
        let page = reader.read(&Scope::All, None, most).expect("it reads");
        let events = page.entries.iter().filter_map(|entry| entry.event());
        let texts = events.filter_map(|stored| {
            let ReadEvent::Read(event) = &stored.event else {
                return None;
            };
            Some(serde_json::to_value(event).expect("JSON"))
        });
        let mut its = texts.filter(|event| event["kind"] == kind);
        its.next().expect("the event")
    }

    /// Another change like the one that was accepted, the `n`th, which `is` makes another, accepted at a second.
    fn another_accepted(&self, n: usize, second: i64, is: impl Fn(&mut Value)) {
        let mut made = self.event_of("analysis.proposal_made");
        let mut decided = self.event_of("analysis.proposal_decided");
        made["id"] = json!(id(10, n));
        decided["id"] = json!(id(11, n));
        made["data"]["id"] = json!(id(12, n));
        decided["data"]["proposal"] = json!(id(12, n));
        decided["at"] = json!(at(second));
        is(&mut made);
        self.append(&[made, decided]);
    }

    /// Another log with those events of this one that it `has`. A position of the one says nothing in the other.
    fn copied(&self, n: u8, has: impl Fn(&str) -> bool) -> MemoryStore {
        let reader = self.log.reader().expect("a reader");
        let most = std::num::NonZeroUsize::new(10_000).expect("a number");
        let page = reader.read(&Scope::All, None, most).expect("it reads");
        let events = page.entries.iter().filter_map(|entry| entry.event());
        let texts = events.filter_map(|stored| {
            let ReadEvent::Read(event) = &stored.event else {
                return None;
            };
            let event = serde_json::to_value(event).expect("JSON");
            has(event["kind"].as_str()?).then(|| event.to_string())
        });
        let mut other = MemoryStore::new(StoreId::new(Draw::given(at(0), [n; 10])));
        other.append(texts.collect()).expect("it appends");
        other
    }

    /// The `n`th call of a tool, in a session.
    fn call(&self, n: usize, session: usize, has_failed: bool) -> Value {
        let outcome = if has_failed { "failed" } else { "ok" };
        json!({
            "id": id(20, n), "at": at(1), "node": self.desk.tools.node, "source": "hive",
            "run": id(4, session), "agent": id(5, session), "session": id(6, session), "turn": id(21, 1),
            "actor": null, "kind": "tool.finished", "version": 1,
            "data": { "harness_id": null, "tool": "Bash", "outcome": outcome },
        })
    }
}

/// The log under the daemon is another one, as where a copy of it was put back. Nothing that the first one held is
/// known any more, and each start is reported once in it.
#[test]
fn a_log_that_changed_is_read_anew() {
    let shop = Shop::new();
    let mut follows = Follows::default();
    shop.accepted();
    shop.starts(&Starts::of(1, 1));
    assert_eq!(shop.looks(&mut follows), 1);
    shop.starts(&Starts::of(2, 1));
    let without = shop.copied(1, |kind| kind != "analysis.proposal_decided");
    let looked = follows.looks(&shop.desk, &without.reader());
    assert_eq!(looked, Ok(0), "nothing was accepted in it");
    let whole = shop.copied(2, |_| true);
    let looked = follows.looks(&shop.desk, &whole.reader());
    assert_eq!(looked, Ok(1), "the one without a report");
}

#[test]
fn a_report_names_the_changes_that_were_accepted_last_and_no_more_than_fit() {
    let shop = Shop::new();
    let one = shop.accepted();
    shop.goes_on(HOUR);
    // As many again as fit, each accepted a second after the one before.
    for n in 1..=Instructed::MOST {
        let second = 1 + i64::try_from(n).expect("a number");
        shop.another_accepted(n, second, |made| {
            assert_ne!(made["data"]["id"], json!(one.to_string()));
        });
    }
    shop.starts(&Starts::of(1, HOUR));
    assert_eq!(shop.looks(&mut Follows::default()), 1);
    let named: Vec<String> = shop.told()[&1]
        .iter()
        .map(|(of, _)| of.to_string())
        .collect();
    let last_first: Vec<String> = (1..=Instructed::MOST).rev().map(|n| id(12, n)).collect();
    assert_eq!(named, last_first);
}

/// The writer of a log that gives no reader so many times, and tells of each time that it is asked for one and of
/// each job that wrote, and of each page of what became of the sessions, whether more waits.
struct Away {
    log: Arc<Log>,
    readers: AtomicUsize,
    /// Whether it takes no job.
    is_shut: Arc<AtomicBool>,
    /// Whether it reads no body.
    is_blind: Arc<AtomicBool>,
    tells: mpsc::Sender<String>,
    pages: mpsc::Sender<bool>,
}

/// What an [`Away`] tells, and whether it is shut or blind.
struct Hears {
    said: mpsc::Receiver<String>,
    pages: mpsc::Receiver<bool>,
    is_shut: Arc<AtomicBool>,
    is_blind: Arc<AtomicBool>,
}

/// The writer of a store that reads no body.
struct Blind<'a>(&'a mut dyn Writing, NoBody);

struct NoBody;

impl Blobs for NoBody {
    fn put(&mut self, _: Passed) -> Result<BodyRef, BlobError> {
        Err(BlobError::Store(StoreError::new("the disk is away")))
    }

    fn get(&self, _: &BodyRef) -> Result<Vec<u8>, BlobError> {
        Err(BlobError::Store(StoreError::new("the disk is away")))
    }
}

impl Writing for Blind<'_> {
    fn view(&self, read: &mut dyn FnMut(&dyn Reader)) {
        self.0.view(read);
    }

    fn writer(&mut self) -> Appends<'_> {
        self.0.writer()
    }

    fn bodies(&mut self) -> Option<&mut dyn Blobs> {
        Some(&mut self.1)
    }
}

/// The waits of a look that failed: each is given to the test as it begins, which ends it.
fn by_hand() -> (impl Fn() -> Deadline + Send + 'static, mpsc::Receiver<Hand>) {
    let (gives, hands) = mpsc::channel();
    let again = move || {
        let hand = Hand::default();
        let deadline = hand.deadline();
        // A test that expects none has let go of the other end.
        let _ = gives.send(hand);
        deadline
    };
    (again, hands)
}

/// Holds that nothing comes, over so many turns that a thread which had a reason to give something would have.
fn nothing_of<T>(from: &mpsc::Receiver<T>, why: &str) {
    for _ in 0..10_000 {
        assert!(from.try_recv().is_err(), "{why}");
        yield_now();
    }
}

impl Hears {
    fn next(&self) -> String {
        self.said.recv_timeout(WAIT).expect("it goes on")
    }
}

impl Log {
    /// Where it ends.
    fn end(&self) -> Position {
        let most = std::num::NonZeroUsize::new(10_000).expect("a number");
        let page = self.held().reader().read(&Scope::All, None, most);
        page.expect("it reads").until.expect("a position")
    }
}

impl Shop {
    /// The machine of the shop, on which `meanwhile` happens as git is first asked in a checkout, by its folder.
    fn while_git(&self, meanwhile: impl Fn(&std::path::Path) + Send + Sync + 'static) -> Machine {
        let sound = machine(&self.folders, &self.checkouts);
        Machine {
            git: Box::new(move |folder| {
                meanwhile(folder);
                (sound.git)(folder)
            }),
            ..machine(&self.folders, &self.checkouts)
        }
    }

    /// A desk whose log gives no reader the first `times`, and tells what it does beside what the desk says.
    fn away(&self, times: usize) -> (Arc<Desk>, Hears) {
        self.away_on(machine(&self.folders, &self.checkouts), times)
    }

    fn away_on(&self, machine: Machine, times: usize) -> (Arc<Desk>, Hears) {
        let (tells, said) = mpsc::channel();
        let (pages, read) = mpsc::channel();
        let is_shut = Arc::<AtomicBool>::default();
        let is_blind = Arc::<AtomicBool>::default();
        let writer = Away {
            log: Arc::clone(&self.log),
            readers: AtomicUsize::new(times),
            is_shut: Arc::clone(&is_shut),
            is_blind: Arc::clone(&is_blind),
            tells: tells.clone(),
            pages,
        };
        let tools = Tools {
            writer: Arc::new(writer),
            says: Box::new(move |line| tells.send(line).expect("the test listens")),
            ..tools(&self.log, &self.clock)
        };
        let desk = Desk::new(machine, tools);
        let hears = Hears {
            said,
            pages: read,
            is_shut,
            is_blind,
        };
        (Arc::new(desk), hears)
    }
}

/// A reader that tells of the pages with the calls of tools.
struct Pages {
    of: Box<dyn Reader>,
    pages: mpsc::Sender<bool>,
}

impl Reader for Pages {
    fn store(&self) -> StoreId {
        self.of.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: std::num::NonZeroUsize,
    ) -> Result<Page, ReadError> {
        self.of.read(scope, after, limit)
    }

    fn of_kinds(
        &self,
        kinds: &[KindOrFamily],
        after: Option<&Position>,
        limit: std::num::NonZeroUsize,
    ) -> Result<Page, ReadError> {
        let page = self.of.of_kinds(kinds, after, limit)?;
        let calls = KindOrFamily::Kind("tool.finished".to_owned().try_into().expect("a kind"));
        if kinds.contains(&calls) {
            let _ = self.pages.send(page.more);
        }
        Ok(page)
    }

    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
        self.of.get(id)
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.of.counts()
    }

    fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
        self.of.difference(id)
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.of.run_named(project, name)
    }
}

impl Write for Away {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        if self.is_shut.load(Ordering::SeqCst) {
            return Err(NotWritten::Lost);
        }
        // A body is read by such a job as well.
        let end = self.log.end();
        self.log.write(if self.is_blind.load(Ordering::SeqCst) {
            Box::new(move |writing| job(&mut Blind(writing, NoBody)))
        } else {
            job
        })?;
        if self.log.end() != end {
            self.tells
                .send("it wrote".to_owned())
                .expect("the test listens");
        }
        Ok(())
    }

    fn hand(&self, handing: Handing) -> Result<hive_adapter::Observed, NotWritten> {
        self.log.hand(handing)
    }

    fn reader(&self) -> io::Result<Box<dyn Reader>> {
        self.tells
            .send("it was asked".to_owned())
            .expect("the test listens");
        let left = |times: usize| times.checked_sub(1);
        if (self
            .readers
            .try_update(Ordering::SeqCst, Ordering::SeqCst, left))
        .is_ok()
        {
            return Err(io::Error::other("the store is away"));
        }
        Ok(Box::new(Pages {
            of: self.log.reader()?,
            pages: self.pages.clone(),
        }))
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        self.log.flight()
    }
}

/// A store that gives no reader as the daemon starts does not hold up the start: it is said once, and after a while
/// the sessions are followed, though the log does not grow.
#[test]
fn a_store_that_gives_no_reader_is_asked_again_though_the_log_does_not_grow() {
    let shop = Shop::new();
    shop.accepted();
    shop.starts(&Starts::of(1, 1));
    let (desk, hears) = shop.away(2);
    let growth = Growth::new(None);
    let (again, waits) = by_hand();
    let following = Following::start(desk, growth.watch(), WAIT, again).expect("it starts");
    assert_eq!(hears.next(), "it was asked");
    let line = hears.next();
    assert!(
        line.ends_with("were not followed: the store is away"),
        "{line}"
    );
    let wait = || waits.recv_timeout(WAIT).expect("it waits");
    wait().pass();
    assert_eq!(hears.next(), "it was asked");
    assert!(shop.told().is_empty());
    wait().pass();
    // The second time was not said again.
    assert_eq!([hears.next(), hears.next()], ["it was asked", "it wrote"]);
    following.stop();
    assert_eq!(shop.told().keys().copied().collect::<Vec<_>>(), [1]);
}

/// A trouble that lasts is no reason to look at each growth of the log, nor for ever: a minute after the log grew,
/// the next look comes with its next growth. The stop ends the wait between two looks.
#[test]
fn a_look_that_failed_is_made_again_after_a_while_and_for_a_minute() {
    let shop = Shop::new();
    shop.accepted();
    let early = shop.log.end();
    shop.starts(&Starts::of(1, 1));
    let (desk, hears) = shop.away(usize::MAX);
    let growth = Growth::new(None);
    let (again, waits) = by_hand();
    let following = Following::start(desk, growth.watch(), WAIT, again).expect("it starts");
    let wait = || waits.recv_timeout(WAIT).expect("it waits");
    assert_eq!(hears.next(), "it was asked");
    assert!(hears.next().contains("were not followed"));
    let first = wait();
    growth.grew(early);
    nothing_of(&hears.said, "it looks once the wait is over, not before");
    shop.goes_on(60);
    first.pass();
    assert_eq!(hears.next(), "it was asked");
    let second = wait();
    shop.goes_on(1);
    second.pass();
    assert_eq!(hears.next(), "it was asked");
    // The minute is over, and the log grew meanwhile: this is another one.
    assert_eq!(hears.next(), "it was asked");
    let third = wait();
    shop.goes_on(61);
    third.pass();
    assert_eq!(hears.next(), "it was asked");
    nothing_of(&waits, "no start is young enough to be reported");
    growth.grew(shop.log.end());
    assert_eq!(hears.next(), "it was asked");
    let _last = wait();
    following.stop();
    assert_eq!(hears.said.recv(), Err(mpsc::RecvError), "it is over");
}

/// A trouble that went and came back is told again.
#[test]
fn a_trouble_that_comes_back_is_told_again() {
    let shop = Shop::new();
    shop.accepted();
    let (desk, hears) = shop.away(0);
    let growth = Growth::new(None);
    let (again, waits) = by_hand();
    let following = Following::start(desk, growth.watch(), WAIT, again).expect("it starts");
    assert_eq!(hears.next(), "it was asked");
    let mut troubles = Vec::new();
    // The diff is read at the first, so that the same thing goes wrong at both others.
    for (n, is_shut) in [(1, false), (2, true), (3, false), (4, true)] {
        hears.is_shut.store(is_shut, Ordering::SeqCst);
        shop.starts(&Starts::of(n, 1));
        growth.grew(shop.log.end());
        if !troubles.is_empty() && !is_shut {
            waits.recv_timeout(WAIT).expect("it waits").pass();
        }
        let line = hears.next();
        let is_told = line.contains("were not followed");
        assert_eq!((is_told, line == "it wrote"), (is_shut, !is_shut), "{line}");
        troubles.extend(is_told.then_some(line));
    }
    following.stop();
    assert_eq!(troubles[0], troubles[1], "it is the same trouble");
    assert_eq!(shop.told().keys().copied().collect::<Vec<_>>(), [1, 2, 3]);
}

/// A store that does not read the text of a change for a moment has not lost it. The other changes are reported
/// meanwhile, with what became of their sessions, and a session that has no report yet is looked at again.
#[test]
fn a_diff_that_the_store_does_not_read_for_a_moment_is_asked_for_again() {
    let shop = Shop::new();
    let one = shop.accepted();
    let (desk, hears) = shop.away(0);
    let reader = shop.log.reader().expect("a reader");
    let mut follows = Follows::default();
    let trouble = "the text of a change was not read: the store failed: the disk is away";
    let changes = || {
        let told = shop.told().into_iter();
        let told = told.map(|(n, all)| (n, all.into_iter().map(|(of, _)| of).collect()));
        told.collect::<Vec<(usize, Vec<ProposalId>)>>()
    };
    hears.is_blind.store(true, Ordering::SeqCst);
    shop.starts(&Starts::of(1, 1));
    let failed = follows.follows(&desk, reader.as_ref());
    assert_eq!(failed, Err(trouble.to_owned()));
    assert_eq!(changes(), []);
    hears.is_blind.store(false, Ordering::SeqCst);
    assert_eq!(follows.follows(&desk, reader.as_ref()), Ok(false));
    assert_eq!(changes(), [(1, vec![one])]);
    // Its text was read by now, and that of the next one was not.
    shop.another_accepted(1, 1, |_| ());
    let other: ProposalId = id(12, 1).parse().expect("an id");
    hears.is_blind.store(true, Ordering::SeqCst);
    shop.starts(&Starts::of(2, 1));
    let failed = follows.follows(&desk, reader.as_ref());
    assert_eq!(failed, Err(trouble.to_owned()));
    assert_eq!(changes()[1..], [(2, vec![one])]);
    let kept = shop.log.proposals();
    let after = desk.after(&kept.one(one).expect("the proposal"));
    assert_eq!(after.map(|after| after.after), Count::new(2).ok());
    hears.is_blind.store(false, Ordering::SeqCst);
    shop.starts(&Starts::of(3, 1));
    assert_eq!(follows.follows(&desk, reader.as_ref()), Ok(false));
    let mut last = changes().remove(2);
    last.1.sort();
    let mut both = vec![one, other];
    both.sort();
    assert_eq!(last, (3, both));
}

/// Git is asked about no session that is too old to be reported: a long log holds many, and so may a trouble that
/// lasts.
#[test]
fn git_is_asked_about_no_session_whose_minute_is_over() {
    for (waits, asked) in [(60, 1), (61, 0)] {
        let shop = Shop::new();
        shop.accepted();
        let times = Arc::<AtomicUsize>::default();
        let counts = Arc::clone(&times);
        let machine = shop.while_git(move |_| {
            counts.fetch_add(1, Ordering::SeqCst);
        });
        let desk = Desk::new(machine, tools(&shop.log, &shop.clock));
        shop.starts(&Starts::of(1, shop.second()));
        shop.goes_on(waits);
        let reader = shop.log.reader().expect("a reader");
        let wrote = Follows::default().looks(&desk, reader.as_ref());
        assert_eq!((wrote, times.load(Ordering::SeqCst)), (Ok(asked), asked));
    }
}

/// The starts of a look that failed are looked at again, as long as their minute lasts.
#[test]
fn a_look_that_failed_is_made_up_for_within_the_minute() {
    let shop = Shop::new();
    shop.accepted();
    let (desk, hears) = shop.away(0);
    let mut follows = Follows::default();
    let reader = shop.log.reader().expect("a reader");
    for (n, waits, wrote) in [(1, 60, 1), (2, 61, 0)] {
        let now = shop.second();
        shop.starts(&Starts::of(n, now));
        hears.is_shut.store(true, Ordering::SeqCst);
        follows
            .looks(&desk, reader.as_ref())
            .expect_err("no job is taken");
        shop.goes_on(waits);
        hears.is_shut.store(false, Ordering::SeqCst);
        assert_eq!(follows.looks(&desk, reader.as_ref()), Ok(wrote), "{waits}");
        assert_eq!(follows.looks(&desk, reader.as_ref()), Ok(0), "{waits}");
    }
    assert_eq!(shop.told().keys().copied().collect::<Vec<_>>(), [1]);
}

/// Git takes its time in the checkout of the first session. That of the second is read after its minute, when it
/// may hold another text than the session started with.
#[test]
fn a_session_is_not_reported_behind_a_checkout_that_took_longer_than_its_minute() {
    for (seconds, told) in [(59, vec![1, 2]), (61, vec![])] {
        let shop = Shop::new();
        shop.accepted();
        shop.folders.git(&["clone", "-q", ".", "../slow"]);
        let clock = Arc::clone(&shop.clock);
        let machine = shop.while_git(move |folder| {
            if folder.ends_with("slow") {
                let took = hive_core::time::Duration::from_millis(seconds * 1_000);
                clock.advance(took.expect("a time"));
            }
        });
        let desk = Desk::new(machine, tools(&shop.log, &shop.clock));
        let now = shop.second();
        shop.starts(&Starts {
            checkout: Some("slow"),
            ..Starts::of(1, now)
        });
        shop.starts(&Starts::of(2, now));
        let reader = shop.log.reader().expect("a reader");
        let wrote = Follows::default().looks(&desk, reader.as_ref());
        assert_eq!(wrote, Ok(told.len()), "{seconds}");
        assert_eq!(shop.told().into_keys().collect::<Vec<_>>(), told);
    }
}

/// The daemon stops while the checkout of the second of three sessions is read. The first is reported. Git is ended
/// over the second, of which half was known: a start has one report, so none is made of that. The third is not
/// looked at.
#[test]
fn a_look_ends_as_the_daemon_stops() {
    let shop = Shop::new();
    let line = "- Answer in short sentences, one thought to each of them.\n";
    let own = format!("# Mine\n\n{line}{line}- Ask before a push.\n");
    shop.folders.write("harness/CLAUDE.md", &own);
    shop.pass();
    for one in shop.list() {
        assert_eq!(shop.decide(Decides::Accepted, shop.sent(&one)).0, 202);
    }
    for name in ["second", "third"] {
        let to = format!("../{name}");
        shop.folders.git(&["clone", "-q", ".", &to]);
    }
    let held = Arc::<OnceLock<Arc<Desk>>>::default();
    let stops = Arc::clone(&held);
    let machine = shop.while_git(move |folder| {
        assert!(!folder.ends_with("third"), "{}", folder.display());
        if folder.ends_with("second") {
            stops.get().expect("the desk").stops();
        }
    });
    let desk = held.get_or_init(|| Arc::new(Desk::new(machine, tools(&shop.log, &shop.clock))));
    for (n, checkout) in [(1, "shop"), (2, "second"), (3, "third")] {
        shop.starts(&Starts {
            checkout: Some(checkout),
            ..Starts::of(n, 1)
        });
    }
    let reader = shop.log.reader().expect("a reader");
    assert_eq!(Follows::default().looks(desk, reader.as_ref()), Ok(1));
    let told = shop.told().into_iter().map(|(n, all)| (n, all.len()));
    assert_eq!(told.collect::<Vec<_>>(), [(1, 2)]);
}

/// What holds the look may take as long as it likes, as a disk does: the stop of the daemon goes on once its grace is
/// over, and the look records nothing any more.
#[test]
fn the_stop_waits_for_a_look_no_longer_than_its_grace() {
    let shop = Shop::new();
    shop.accepted();
    shop.starts(&Starts::of(1, 1));
    // The look begins to wait at the first, and is let go at the second.
    let waits = Arc::new(Barrier::new(2));
    let wait = Arc::clone(&waits);
    let machine = shop.while_git(move |_| {
        wait.wait();
        wait.wait();
    });
    let (desk, hears) = shop.away_on(machine, 0);
    let growth = Growth::new(None);
    let grace = std::time::Duration::ZERO;
    let following = Following::start(desk, growth.watch(), grace, by_hand().0).expect("it starts");
    assert_eq!(hears.next(), "it was asked");
    waits.wait();
    following.stop();
    let line = hears.next();
    assert!(
        line.contains("did not end within the grace of the stop, 0 ms")
            && line.contains("only where a daemon starts again within a minute"),
        "{line}"
    );
    waits.wait();
    // Its thread ends by itself.
    let over = hears.said.recv_timeout(WAIT);
    assert_eq!(over, Err(RecvTimeoutError::Disconnected));
    assert!(shop.told().is_empty());
}

/// Git may wait for good, as at a settings file that is a pipe. It is ended as the daemon stops, long before its own
/// time is up and within the grace, and so does not outlive the daemon.
#[test]
fn the_stop_ends_a_git_that_hangs() {
    let shop = Shop::new();
    shop.accepted();
    shop.starts(&Starts::of(1, 1));
    let endless = Endless::of(&shop.folders);
    let (desk, hears) = shop.away_on(shop.with_settings(&endless), 0);
    let growth = Growth::new(None);
    // Git has ten seconds.
    let grace = std::time::Duration::from_secs(8);
    let following = Following::start(desk, growth.watch(), grace, by_hand().0).expect("it starts");
    assert_eq!(hears.next(), "it was asked");
    let _held = endless.once_read();
    following.stop();
    assert_eq!(
        hears.said.recv(),
        Err(mpsc::RecvError),
        "it ended in the grace"
    );
    assert!(shop.told().is_empty());
}

/// A daemon that starts over a log of more than a page tells what became of the sessions, though the log does not
/// grow again.
#[test]
fn a_long_log_is_read_to_its_end_without_another_growth() {
    let shop = Shop::new();
    let one = shop.accepted();
    shop.starts(&Starts::of(1, 1));
    assert_eq!(shop.looks(&mut Follows::default()), 1);
    let calls: Vec<Value> = (0..1_200).map(|n| shop.call(n, 1, false)).collect();
    shop.append(&calls);
    let (desk, hears) = shop.away(0);
    let growth = Growth::new(None);
    let following = Following::start(Arc::clone(&desk), growth.watch(), WAIT, by_hand().0);
    let following = following.expect("it starts");
    let mut pages = 1;
    while hears.pages.recv_timeout(WAIT).expect("it reads on") {
        pages += 1;
    }
    assert_eq!(pages, 3);
    following.stop();
    let kept = shop.log.proposals();
    let after = desk.after(&kept.one(one).expect("the proposal"));
    assert_eq!(after.map(|after| after.after), Count::new(1).ok());
}

/// What became of the sessions after a change stays, however long after it another one is accepted.
#[test]
fn the_sessions_of_the_first_change_are_kept_beside_those_of_a_later_one() {
    let shop = Shop::new();
    let one = shop.accepted();
    shop.starts(&Starts::of(1, 1));
    assert_eq!(shop.looks(&mut Follows::default()), 1);
    shop.goes_on(40 * DAY);
    shop.another_accepted(1, 40 * DAY, |_| ());
    let mut follows = Follows::default();
    let reader = shop.log.reader().expect("a reader");
    while follows
        .follows(&shop.desk, reader.as_ref())
        .expect("it follows")
    {}
    let after = shop.whole(one).after.expect("a session ran since");
    assert_eq!(Ok(after.after), Count::new(1));
}

/// Twenty sessions in the old checkout and twenty in the new one, of which each calls a tool twenty times. In the
/// new one more of the calls fail.
#[test]
fn a_rise_after_an_accepted_change_is_told_beside_it() {
    let shop = Shop::new();
    let mut follows = Follows::default();
    let goes = |follows: &mut Follows| {
        let reader = shop.log.reader().expect("a reader");
        follows
            .follows(&shop.desk, reader.as_ref())
            .expect("it follows")
    };
    shop.folders
        .git(&["worktree", "add", "-q", "--detach", "../old"]);
    let id_of = shop.accepted();
    assert!(!goes(&mut follows), "it is read at once");
    assert_eq!(shop.whole(id_of).after, None, "no session started since");
    for n in 0..40 {
        let checkout = if n < 20 { "old" } else { "shop" };
        shop.starts(&Starts {
            checkout: Some(checkout),
            ..Starts::of(n, 1)
        });
    }
    assert!(!goes(&mut follows), "the starts are read at once");
    assert_eq!(shop.told().len(), 40, "each start has its report");
    // One of the day before, of which the log does not say where it ran.
    let earlier = Starts::of(40, -DAY);
    let started =
        json!({ "harness": "claude-code", "workspace": id(8, earlier.n), "harness_id": null });
    let run = json!({
        "project": earlier.project, "name": "invented", "trigger": "person", "parent": null, "step": null,
        "loop": null, "shape": null, "ticket": null, "owner": id(7, 1),
    });
    shop.append(&[
        shop.event(&earlier, 1, "session.started", started),
        shop.event(&earlier, 2, "run.started", run),
    ]);
    let calls: Vec<Value> = (0..800)
        .map(|n| {
            let (session, call) = (n / 20, n % 20);
            shop.call(n, session, call < if session < 20 { 1 } else { 4 })
        })
        .collect();
    shop.append(&calls);
    // Of the runs one failed with the old text, and ten with the new one.
    let ends: Vec<Value> = (0..40)
        .map(|n| {
            let has_failed = n == 0 || n >= 30;
            json!({
                "id": id(22, n), "at": at(1), "node": shop.desk.tools.node, "source": "hive", "run": id(4, n),
                "agent": null, "session": null, "turn": null, "actor": null, "kind": "run.ended", "version": 1,
                "data": { "outcome": if has_failed { "failed" } else { "met" } },
            })
        })
        .collect();
    shop.append(&ends);

    // Another daemon reads the log from its beginning, and tells nothing before it is through: the first page
    // holds each session with its report, and the calls of half of them.
    let anew = shop.another();
    let mut others = Follows::default();
    let reader = shop.log.reader().expect("a reader");
    assert_eq!(others.follows(&anew, reader.as_ref()), Ok(true));
    let told = |desk: &Desk| {
        let kept = shop.log.proposals();
        desk.after(&kept.one(id_of).expect("the proposal"))
    };
    assert_eq!(told(&anew), None);
    let mut most = 10;
    while others.follows(&anew, reader.as_ref()).expect("it follows") {
        most -= 1;
        assert!(most > 0, "it comes to an end");
    }
    let one = told(&anew).expect("what came after");
    let number = |n: u64| Count::new(n).expect("a count");
    let share = |hits: u64, of: u64| ShareView {
        draws: number(20),
        hits: number(hits),
        of: number(of),
    };
    let expected = AfterChange {
        before: number(20),
        after: number(20),
        unknown: number(1),
        measures: vec![
            MeasureView {
                measure: AfterMeasure::FailedCalls,
                before: share(20, 400),
                after: share(80, 400),
                rose: Some(true),
            },
            MeasureView {
                measure: AfterMeasure::FailedRuns,
                before: share(1, 20),
                after: share(10, 20),
                rose: Some(true),
            },
        ],
    };
    assert_eq!(one, expected);

    // The daemon that read on tells the same, and the list names what rose.
    while goes(&mut follows) {}
    let whole = shop.whole(id_of);
    assert_eq!(whole.after.as_ref(), Some(&expected));
    let rose = Some(vec![AfterMeasure::FailedCalls, AfterMeasure::FailedRuns]);
    assert_eq!(whole.proposal.rose, rose);
    let list = shop.list();
    let its = list.iter().find(|one| one.proposal == id_of);
    assert_eq!(its.expect("it").rose, rose);

    // The log under it is another one: nothing is told until that was read, and nothing twice.
    let other = shop.copied(1, |_| true);
    let reader = other.reader();
    let mut goes = || follows.follows(&shop.desk, &reader);
    assert_eq!(goes(), Ok(true));
    assert_eq!(told(&shop.desk), None);
    while goes().expect("it follows") {}
    assert_eq!(told(&shop.desk), Some(expected));
}

/// That nothing rose is said only where each measure was judged.
#[test]
fn that_nothing_rose_is_told_apart_from_that_nobody_can_say() {
    let share = |n: u64| ShareView {
        draws: Count::new(n).expect("a count"),
        hits: Count::ZERO,
        of: Count::new(n).expect("a count"),
    };
    let after = |judged: &[(AfterMeasure, Option<bool>)]| AfterChange {
        before: Count::ZERO,
        after: Count::ZERO,
        unknown: Count::ZERO,
        measures: judged
            .iter()
            .map(|(measure, rose)| MeasureView {
                measure: *measure,
                before: share(20),
                after: share(20),
                rose: *rose,
            })
            .collect(),
    };
    let (calls, runs, tiers) = (
        AfterMeasure::FailedCalls,
        AfterMeasure::FailedRuns,
        AfterMeasure::EscalatedRuns,
    );
    let none = Some(false);
    for (judged, told) in [
        (
            vec![(calls, none), (runs, none), (tiers, none)],
            Some(vec![]),
        ),
        (vec![(calls, none), (runs, None), (tiers, none)], None),
        (vec![(calls, none), (runs, none)], None),
        (vec![(calls, Some(true)), (runs, None)], Some(vec![calls])),
        (vec![], None),
    ] {
        assert_eq!(rose(Some(&after(&judged))), told, "{judged:?}");
    }
    assert_eq!(rose(None), None);
}
