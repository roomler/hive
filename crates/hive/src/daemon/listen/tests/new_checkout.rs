//! A launch into a checkout that the daemon has not read (`defined/tried.rs`), over a whole daemon with its home, its
//! picture of the disk and its store. The commands of the sessions are those of the test, which start no harness.

use std::sync::atomic::AtomicU8;

use hive_api::contract::launch::LaunchBody;
use hive_api::contract::resource::Resource;
use hive_api::server::Asking;
use hive_core::event::session::Launched;
use hive_core::event::{Data, Event, EventFields, EventId, Source};
use hive_core::id::{AgentId, NodeId, WorkspaceId};
use hive_core::place::Folder;
use hive_core::placement::Tier;
use hive_store::contract::Appended;
use hive_store::ingest::places::Disk;

use super::*;
use crate::daemon::ids::read_ids;
use crate::daemon::parts::Serve;
use crate::daemon::placing::laid::{LAUNCHES, Looked, Looks, OtherFiles};
use crate::daemon::placing::launch::ToPlace;
use crate::daemon::served::{Command, Decided, Deciding, Reply, Serving, Through};

/// Where the rules are stated.
const RULES: &str = "the module doc of crates/hive/src/daemon/defined/tried.rs";

/// The project of the repository.
const TILL: &str = "019af463-8f9b-7005-8203-040506070809";

/// What looks before a launch, and has the folder that the command left.
pub(super) struct Left(pub(super) Folder);

impl Looks for Left {
    fn looks(&self, workspace: WorkspaceId, _: Option<Tier>, files: Option<OtherFiles>) -> Looked {
        Looked {
            files,
            ..Looked::nothing_in(workspace)
        }
    }

    fn is_of_now(&self, _: &Looked) -> bool {
        true
    }

    fn left(&self, named: WorkspaceId, here: NodeId) -> Option<Folder> {
        (self.0.workspace(here) == named).then(|| self.0.clone())
    }
}

/// The commands of the sessions, which place a launch and record it.
#[derive(Default)]
struct Launches(AtomicU8);

/// The job of the launch `n` into the project, which places it and records it.
fn launches_one(
    n: u8,
    project: ProjectId,
    node: NodeId,
) -> impl FnOnce(&mut dyn Deciding) -> Result<Decided, StoreError> + Send + 'static {
    let at = Timestamp::from_unix_millis(FIRED).expect("a time");
    let random = [0x40 + n; RANDOM_BYTES];
    let asked = ToPlace {
        project,
        role: None,
        tier: None,
        node,
        run: RunId::new(at, random),
        opens: true,
        cap: None,
        knows: None,
        agent: AgentId::new(at, random),
        session: SessionId::new(at, random),
    };
    move |deciding| {
        if let Err(no) = deciding.places(&asked)?.placed {
            return Ok(Decided::Refused(says(&no.words)));
        }
        let launched = Event::new(EventFields {
            id: EventId::new(at, random),
            at,
            node: asked.node,
            source: Source::Hive,
            run: Some(asked.run),
            agent: Some(asked.agent),
            session: Some(asked.session),
            turn: None,
            actor: None,
            data: Data::SessionLaunched(Launched {
                rotation: None,
                carry: None,
                continues: None,
            }),
        });
        let launched = launched.expect("an event");
        let text = serde_json::to_string(&launched).expect("its text");
        match deciding.writer().append(vec![text])?.first() {
            Some(Appended::New(at)) => Ok(Decided::Recorded {
                event: launched.id,
                at: *at,
            }),
            other => panic!("the text was not new: {other:?}"),
        }
    }
}

fn says(words: &str) -> Answer {
    let refused = Problem::new(ErrorCode::CommandRefused, words);
    server::problem(&refused, &[])
}

impl Serve for Launches {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::Sessions]
    }

    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        let body: serde_json::Value = serde_json::from_slice(asking.body).expect("a body");
        let n = self.0.fetch_add(1, Ordering::SeqCst);
        let project = serde_json::from_value(body["project"].clone()).expect("a project");
        let job = launches_one(n, project, serving.state.installation.node);
        let conflict = says("the id is of another command");
        Reply::Command(Command::deciding(job, conflict))
    }
}

/// The daemon has read nothing of the repository. A launch that names no folder is refused, and one that names the
/// folder goes. By the time at which the person reads that, the daemon has the checkout: the next launch needs to
/// name none. So it is where a part of the daemon launches (`served.rs`, A part that decides). The writer of the log
/// asks the disk for none of that, which the hub of the test holds. The next scan of the files gives the project to
/// the views.
#[test]
fn a_launch_into_a_new_checkout_is_known_to_the_daemon_from_then_on() {
    for by_a_part in [false, true] {
        is_known_from_then_on(by_a_part);
    }
}

fn is_known_from_then_on(by_a_part: bool) {
    let over = OverHttp::started("http-new-checkout");
    let till = over.home.folder().join("till");
    for (file, text) in [
        (".git/HEAD", "ref: refs/heads/main\n".to_owned()),
        (
            ".hive/project.toml",
            format!("id = \"{TILL}\"\nname = \"till\"\n"),
        ),
    ] {
        let file = file.split('/').fold(till.clone(), |at, name| at.join(name));
        fs::create_dir_all(file.parent().expect("a folder")).expect("the folders of the file");
        fs::write(&file, text).expect("a file of the test");
    }
    let folder = Folder::new(till.display().to_string()).expect("a folder");
    let folder = Disk.resolve(&folder).resolved.expect("the folder stands");
    let (named, here) = {
        let mut hub = lock(&over.hub);
        hub.steers();
        hub.looked_at_by(Arc::new(Left(folder.clone())));
        hub.steered_by(Box::new(Launches::default()));
        let ids = read_ids(over.home.folder()).expect("the ids read");
        let here = ids.expect("the home has ids").node;
        (folder.workspace(here), here)
    };
    let launches = |n: u8, workspace: Option<WorkspaceId>| {
        let none = serde_json::Value::Null;
        let body = serde_json::json!({
            "project": TILL, "run": none, "role": none, "brief": "go", "workspace": workspace,
        });
        let id = format!("Hive-Command: 019af463-8f9b-7001-8203-0405060708{n:02}\r\n");
        let of = ("POST", LAUNCHES.1, &*body.to_string());
        let answer = rest_of(&asking_with(over.port, &over.token, of, &id));
        let answer = answer.expect("the launch is answered");
        String::from_utf8_lossy(&answer).into_owned()
    };
    let lists = || {
        let page = Client::find(over.home.folder())
            .and_then(|client| client.ask("GET", "/v1/projects", b"", WAIT));
        let page = page.expect("the projects are read").body;
        String::from_utf8_lossy(&page).contains(TILL)
    };
    let refused = launches(1, None);
    assert!(refused.starts_with("HTTP/1.1 422"), "{RULES}: {refused}");
    assert!(!lists(), "the premise: {RULES}");
    if by_a_part {
        let mut body = LaunchBody::new(TILL.parse().expect("a project"), "go".to_owned());
        body.workspace = Some(named);
        let part = Through(Arc::clone(&over.hub));
        let laid = part.reads_for_launch(&body).expect("the hub has a router");
        let job = launches_one(9, body.project, here);
        let decided = part.decide(Box::new(move |deciding| {
            deciding.goes_by(laid);
            job(deciding)
        }));
        let recorded = matches!(decided, Ok(Decided::Recorded { .. }));
        assert!(recorded, "{RULES}: a part launches");
    } else {
        let launched = launches(2, Some(named));
        assert!(launched.starts_with("HTTP/1.1 202"), "{RULES}: {launched}");
    }
    let next = launches(3, None);
    assert!(next.starts_with("HTTP/1.1 202"), "{RULES}: {next}");
    let scans = || {
        let interval = hive_core::time::Duration::from_millis(5_000).expect("a time");
        over.clock.advance(interval);
        lists()
    };
    assert!(comes(scans), "the views have the project: {RULES}");
    stop_serving(over.stop, &over.served);
}
