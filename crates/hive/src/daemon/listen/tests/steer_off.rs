//! A turn of steer off beside what goes on in the daemon (`steered.rs`, What a turn off waits for), over a whole
//! daemon and its socket. The commands of the sessions are those of the test, which start no harness.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU16, AtomicUsize};

use hive_api::contract::launch::LaunchBody;
use hive_api::contract::resource::Resource;
use hive_api::server::Asking;
use hive_core::event::session::Launched;
use hive_core::event::{Data, Event, EventFields, EventId, Source};
use hive_core::id::{AgentId, NodeId, WorkspaceId};
use hive_core::name::RunName;
use hive_core::place::Folder;
use hive_store::contract::{Appended, Claim};
use hive_store::ingest::places::Disk;

use super::new_checkout::Left;
use super::*;
use crate::daemon::hub::has_the_turn;
use crate::daemon::ids::read_ids;
use crate::daemon::parts::Serve;
use crate::daemon::paths::{STEER, STEER_OFF, STEER_ON};
use crate::daemon::placing::laid::LAUNCHES;
use crate::daemon::placing::launch::ToPlace;
use crate::daemon::served::{Command, Decided, Deciding, Job, Reply, Serving, Through};
use crate::daemon::steered::OFF_NOT_WRITTEN;

/// Where the rules are stated.
const RULES: &str = "the module docs of crates/hive/src/daemon/steered.rs and hub/turn.rs";

/// The project of the launches.
const TILL: &str = "019af463-8f9b-7005-8203-040506070809";

/// Past this the daemon stands still: nothing that a test here asks for takes a hundredth of it.
const STILL: Duration = Duration::from_secs(12);

/// What a turn off waits at most in a test that has it wait for what does not come.
const SOON: Duration = Duration::from_millis(400);

/// Where the job of a launch waits for the test.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum At {
    /// Before it does anything.
    Starts,
    /// Once it has its place, right before its record goes to the log.
    Placed,
    /// Once its record is at the log, before the job ends.
    Acted,
    /// Nowhere.
    Never,
}

/// What a test holds of the jobs of the launches: one that comes to the point says so, and goes on once
/// the test lets it.
struct Gate {
    at: At,
    came: mpsc::Sender<()>,
    goes: Mutex<mpsc::Receiver<()>>,
}

impl Gate {
    fn passes(&self, at: At) {
        if self.at == at {
            let _ = self.came.send(());
            let _ = lock(&self.goes).recv_timeout(WAIT);
        }
    }
}

/// The commands of the sessions: a launch asks for its place and is recorded, where many come also if the router has
/// none, and any other command is recorded as one.
#[derive(Clone)]
struct Launches {
    drawn: Arc<AtomicU16>,
    gate: Arc<Gate>,
}

impl Serve for Launches {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::Sessions]
    }

    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        let places = asking.passed.path() == LAUNCHES.1;
        let conflict = server::refuse(ErrorCode::CommandConflict);
        let job = self.job(places, serving.state.installation.node);
        Reply::Command(Command::deciding(job, conflict))
    }
}

impl Launches {
    /// The job of a command on the node `node`, which is a launch where it `places` one.
    fn job(&self, places: bool, node: NodeId) -> Job {
        let [high, low] = self.drawn.fetch_add(1, Ordering::SeqCst).to_be_bytes();
        let at = Timestamp::from_unix_millis(FIRED).expect("a time");
        let mut random = [0x40; RANDOM_BYTES];
        (random[0], random[1]) = (high, low);
        let asked = ToPlace {
            project: TILL.parse().expect("a project"),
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
        let gate = Arc::clone(&self.gate);
        // Where a launch waits with its place, the next one asks for the same name.
        let nth = if gate.at == At::Placed { 0 } else { low };
        let name: RunName = format!("till-{high}-{nth}").parse().expect("a name");
        Box::new(move |deciding: &mut dyn Deciding| {
            gate.passes(At::Starts);
            if places {
                let placed = deciding.places(&asked)?.placed;
                // The router is asked with the turn at the projections, for which the job waits.
                let is_placed = placed.is_ok() || gate.at == At::Never;
                assert!(is_placed, "the premise: {:?}", placed.err());
                let claimed = (deciding.writer()).claim(asked.project, &name, asked.run)?;
                assert_eq!(
                    claimed,
                    Claim::Held,
                    "no run has the name of this one: {RULES}"
                );
            } else {
                deciding.inbox(&mut |_| ())?;
            }
            gate.passes(At::Placed);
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
            let appended = deciding.writer().append(vec![text])?;
            gate.passes(At::Acted);
            match appended.first() {
                Some(Appended::New(at)) => Ok(Decided::Recorded {
                    event: launched.id,
                    at: *at,
                }),
                other => panic!("the text was not new: {other:?}"),
            }
        })
    }
}

/// The status and the body of an answer.
type Said = (u16, String);

/// Who asks the daemon of a test.
#[derive(Clone)]
struct Asker {
    port: u16,
    token: Token,
    /// The checkout of the launches.
    workspace: WorkspaceId,
    node: NodeId,
}

impl Asker {
    /// The answer to `method path` with `body` and the header lines `more`, or the status 0 where none came.
    fn asks(&self, (method, path): (&str, &str), body: &str, more: &str) -> Said {
        let answer = rest_of(&asking_with(
            self.port,
            &self.token,
            (method, path, body),
            more,
        ));
        let answer = answer.ok().and_then(|whole| read_answer(&whole));
        answer.map_or((0, "no answer".to_owned()), |answer| {
            let body = String::from_utf8_lossy(&answer.body).into_owned();
            (answer.status, body)
        })
    }

    /// The command `n` of the person on `path`.
    fn commands(&self, n: usize, path: &str, body: &str) -> Said {
        let id = format!("Hive-Command: 019af463-8f9b-7001-8203-{n:012x}\r\n");
        self.asks(("POST", path), body, &id)
    }

    fn launches(&self, n: usize) -> Said {
        let none = serde_json::Value::Null;
        let body = serde_json::json!({
            "project": TILL, "run": none, "role": none, "brief": "go",
            "workspace": self.workspace,
        });
        self.commands(n, LAUNCHES.1, &body.to_string())
    }

    fn turns_off(&self) -> Said {
        self.asks(("POST", STEER_OFF), "", "")
    }

    /// The kinds of the events of the log, in its order.
    fn log(&self) -> Vec<String> {
        let (status, body) = self.asks(("GET", "/v1/events?limit=1000"), "", "");
        assert_eq!(status, 200, "{body}");
        let page: serde_json::Value = serde_json::from_str(&body).expect("a page");
        let kind = |item: &serde_json::Value| item["event"]["kind"].as_str().map(str::to_owned);
        let items = page["items"].as_array().expect("items").iter();
        items.map(|item| kind(item).expect("a kind")).collect()
    }
}

/// A daemon with steer on whose launches wait at a point, and what came of each request to it.
struct Steered {
    over: OverHttp,
    asker: Asker,
    launches: Launches,
    came: mpsc::Receiver<()>,
    goes: mpsc::Sender<()>,
    tells: mpsc::Sender<(&'static str, Said)>,
    told: mpsc::Receiver<(&'static str, Said)>,
}

impl Steered {
    fn holding(word: &str, at: At) -> Self {
        Self::within(word, at, WAIT)
    }

    /// One in which a turn off waits for `steer` at most.
    fn within(word: &str, at: At, steer: Duration) -> Self {
        let bounds = Bounds {
            steer,
            ..Bounds::DAEMON
        };
        let over = OverHttp::started_within(word, bounds);
        let (came, comes) = mpsc::channel();
        let (goes, go) = mpsc::channel();
        let gate = Arc::new(Gate {
            at,
            came,
            goes: Mutex::new(go),
        });
        let (tells, told) = mpsc::channel();
        let till = over.home.folder().join("till");
        for (folder, file, text) in [
            (".git", "HEAD", "ref: refs/heads/main\n".to_owned()),
            (
                ".hive",
                "project.toml",
                format!("id = \"{TILL}\"\nname = \"till\"\n"),
            ),
        ] {
            fs::create_dir_all(till.join(folder)).expect("a folder of the test");
            fs::write(till.join(folder).join(file), text).expect("a file of the test");
        }
        let till = Folder::new(till.display().to_string()).expect("a folder");
        let till = Disk.resolve(&till).resolved.expect("the folder stands");
        let ids = read_ids(over.home.folder()).expect("the ids read");
        let node = ids.expect("the home has ids").node;
        let asker = Asker {
            port: over.port,
            token: over.token.clone(),
            workspace: till.workspace(node),
            node,
        };
        // The log says that steer is on, and so does this daemon, as after the start that follows.
        let on = asker.asks(("POST", STEER_ON), "", "");
        assert_eq!(on.0, 200, "the premise: {on:?}");
        let launches = Launches {
            drawn: Arc::default(),
            gate,
        };
        {
            let mut hub = lock(&over.hub);
            hub.steers();
            hub.looked_at_by(Arc::new(Left(till)));
            hub.steered_by(Box::new(launches.clone()));
        }
        Self {
            over,
            asker,
            launches,
            came: comes,
            goes,
            tells,
            told,
        }
    }

    /// Runs `what` on a thread of its own, which says as `name` what it gave.
    fn goes_on(&self, name: &'static str, what: impl FnOnce(Asker) -> Said + Send + 'static) {
        let (tells, asker) = (self.tells.clone(), self.asker.clone());
        thread::spawn(move || tells.send((name, what(asker))));
    }

    /// Launches a session by a command, and waits until its job is at the point of the gate.
    fn launches(&self, n: usize) {
        self.goes_on("launch", move |asker| asker.launches(n));
        self.is_at_the_gate();
    }

    /// The same by a part of the daemon (`served.rs`, A part that decides), which is told what a command is answered.
    fn launches_by_a_part(&self) {
        let (hub, launches) = (Arc::clone(&self.over.hub), self.launches.clone());
        self.goes_on("launch", move |asker| {
            let part = Through(hub);
            let mut body = LaunchBody::new(TILL.parse().expect("a project"), "go".to_owned());
            body.workspace = Some(asker.workspace);
            let laid = part.reads_for_launch(&body).expect("the hub has a router");
            let job = launches.job(true, asker.node);
            let decided = part.decide(Box::new(move |deciding| {
                deciding.goes_by(laid);
                job(deciding)
            }));
            match decided {
                Ok(Decided::Recorded { .. }) => (202, String::new()),
                Ok(Decided::Refused(answer)) => (
                    answer.status,
                    String::from_utf8_lossy(&answer.body).into_owned(),
                ),
                Err(_) => (500, "the job is not kept".to_owned()),
            }
        });
        self.is_at_the_gate();
    }

    fn is_at_the_gate(&self) {
        self.came
            .recv_timeout(WAIT)
            .expect("the job of the launch runs");
    }

    /// Turns steer off on a thread of its own, and waits until the daemon holds it, where it comes to that.
    fn turns_off_beside(&self) {
        self.goes_on("off", |asker| asker.turns_off());
        let hub = Arc::clone(&self.over.hub);
        let is_off = || hub.try_lock().is_ok_and(|hub| !hub.door().steer);
        let _ = comes(is_off);
    }

    /// What those that were asked say, by their names, as far as they end: fewer than `names` say that the daemon
    /// stands still.
    fn all(&self, names: usize) -> BTreeMap<&'static str, Said> {
        (0..names)
            .map_while(|_| self.told.recv_timeout(STILL).ok())
            .collect()
    }

    /// Ends the daemon, where none of `names` is missing in `said`. One that stands still is left as it is: its end
    /// would wait for good.
    fn ends(self, names: &[&str], said: &BTreeMap<&'static str, Said>) {
        if names.iter().any(|name| !said.contains_key(name)) {
            std::mem::forget(self.over);
            panic!("the daemon stands still, and these ended alone: {said:?}: {RULES}");
        }
        let OverHttp {
            home,
            hub,
            stop,
            served,
            ..
        } = self.over;
        // Windows removes no home whose store is open.
        drop(hub);
        stop_serving(stop, &served);
        drop(home);
    }
}

/// Whether `said` is the refusal of a command that had not acted as the person turned steer off.
fn went_off(said: &Said) -> bool {
    said.0 == 422 && said.1.contains("Steer was turned off")
}

/// The person turns steer off while the job of a launch runs: before it asks for its place, right before its record
/// goes to the log, and right after. Both are answered. What had not acted is refused and nothing is left of it, neither
/// in the log nor of the name that its run had claimed, and what had acted stands in the log before the turn.
///
/// A turn off that waited for the job while it had the hub and the projections, for which the job waits, stood still for
/// good, and the daemon with it.
#[test]
fn a_turn_off_beside_the_job_of_a_launch_ends_and_so_does_the_launch() {
    let points = [At::Starts, At::Placed, At::Acted].into_iter();
    for (at, by_a_part) in points.flat_map(|at| [(at, false), (at, true)]) {
        let steered = Steered::holding("http-off-beside", at);
        if by_a_part {
            steered.launches_by_a_part();
        } else {
            steered.launches(1);
        }
        steered.turns_off_beside();
        steered.goes.send(()).expect("the job goes on");
        let said = steered.all(2);
        if let (Some(launch), Some(off)) = (said.get("launch"), said.get("off")) {
            let acted = at == At::Acted;
            assert_eq!(launch.0 == 202, acted, "{at:?}: {launch:?}: {RULES}");
            assert_eq!(went_off(launch), !acted, "{at:?}: {launch:?}: {RULES}");
            assert_eq!(off.0, 200, "{at:?}: {off:?}: {RULES}");
            let log = steered.asker.log();
            let of_steer = ["session.launched", "steer.switched"];
            let is_of_steer = |kind: &&String| of_steer.contains(&kind.as_str());
            let log: Vec<_> = log.iter().filter(is_of_steer).collect();
            // The turn on is the first one of each.
            let after: &[&str] = if acted { &of_steer } else { &of_steer[1..] };
            assert_eq!(log, [&of_steer[1..], after].concat(), "{at:?}: {RULES}");
            if at == At::Placed {
                lock(&steered.over.hub).steers();
                steered.launches(2);
                steered.goes.send(()).expect("the job goes on");
                let next = steered.all(1);
                let launch = next.get("launch").expect("the next launch ends");
                assert_eq!(launch.0, 202, "it has the same name: {launch:?}: {RULES}");
            }
        }
        steered.ends(&["launch", "off"], &said);
    }
}

/// The job of a launch hangs, and the writer of the store with it. The person who turns steer off is answered all
/// the same, that steer is off in this daemon and the log does not hold it yet, and so is who asks how it stands. A
/// page is read meanwhile. Once the job goes on it does nothing, and neither does a launch that waits behind it. The log
/// has the turn then. Both commands can go once steer is on again.
#[test]
fn a_launch_that_hangs_keeps_nobody_waiting_and_does_nothing_once_steer_is_off() {
    for (at, by_a_part) in [
        (At::Starts, false),
        (At::Placed, false),
        (At::Starts, true),
        (At::Placed, true),
    ] {
        let steered = Steered::within("http-off-hangs", at, SOON);
        if by_a_part {
            steered.launches_by_a_part();
        } else {
            steered.launches(1);
        }
        steered.goes_on("launch behind", |asker| asker.launches(2));
        let jobs = lock(&steered.over.hub).flight().watch();
        assert!(
            comes(|| jobs.borrow().jobs > 1),
            "{at:?}: the job of the second launch waits"
        );
        steered.goes_on("page", |asker| asker.asks(("GET", "/v1/sessions"), "", ""));
        steered.goes_on("off", |asker| asker.turns_off());
        let said = steered.all(2);
        if said.len() == 2 {
            let may = Through(Arc::clone(&steered.over.hub)).steers();
            assert!(!may, "{at:?}: a part starts nothing: {RULES}");
            assert_eq!(said["page"].0, 200, "{at:?}: {said:?}");
            let off = &said["off"];
            let holds = off.0 == 503 && off.1.contains(OFF_NOT_WRITTEN);
            assert!(holds, "{at:?}: {off:?}: {RULES}");
            let asked = steered.asker.asks(("GET", STEER), "", "");
            assert_eq!(asked.0, 503, "{at:?}: {asked:?}: {RULES}");
            steered.goes.send(()).expect("the job goes on");
            let launches = steered.all(2);
            assert_eq!(launches.len(), 2, "{at:?}: {launches:?}: {RULES}");
            assert!(
                went_off(&launches["launch"]),
                "{at:?}: {launches:?}: {RULES}"
            );
            assert!(
                launches["launch behind"].0 >= 400,
                "{at:?}: {launches:?}: {RULES}"
            );
            assert!(
                steered.came.try_recv().is_err(),
                "{at:?}: the second ran: {RULES}"
            );
            let turned = || {
                let log = steered.asker.log();
                log.iter().filter(|kind| *kind == "steer.switched").count() == 2
            };
            assert!(comes(turned), "{at:?}: the log has the turn: {RULES}");
            let log = steered.asker.log();
            let launched = log.contains(&"session.launched".to_owned());
            assert!(!launched, "{at:?}: {log:?}: {RULES}");
            // Neither counts as a command that was answered, so the same ones go once steer is on again: the one that
            // was undone where it acts, and the one that was refused as its job began. Where a launch waits with its
            // place, both ask for one name, which the one that was undone does not have any more.
            lock(&steered.over.hub).steers();
            for n in if at == At::Placed { 2..=2 } else { 1..=2 } {
                steered.goes.send(()).expect("its job goes on");
                let again = steered.asker.launches(n);
                assert_eq!(again.0, 202, "{at:?}: {n}: {again:?}");
            }
        }
        steered.ends(&["page", "off"], &said);
    }
}

/// A call has the turn at the projections and does not let it go. The person who turns steer off is answered: the log
/// has the turn, and the sessions that Hive launched are not known by then.
#[test]
fn a_turn_off_waits_for_nobody_who_has_the_projections() {
    // A machine at other work may take longer than the first to write the turn, and has the bound of the daemon then.
    for most in [SOON, Bounds::DAEMON.steer] {
        let steered = Steered::within("http-off-turn", At::Never, most);
        // The first job with a view of the log takes the projections for it, and would wait for the turn with the turn
        // off behind it. So it ends before, whoever asked for it.
        let record = EventId::new(Timestamp::MIN, [0x41; RANDOM_BYTES]);
        let _ = Through(Arc::clone(&steered.over.hub)).gives_still(record);
        let said = has_the_turn(&steered.over.hub, || {
            steered.goes_on("off", |asker| asker.turns_off());
            steered.all(1)
        });
        let off = said.get("off").cloned().unwrap_or_default();
        steered.ends(&["off"], &said);
        if off.0 == 503 && most == SOON {
            continue;
        }
        assert_eq!(off.0, 200, "{off:?}: {RULES}");
        let said: serde_json::Value = serde_json::from_str(&off.1).expect("how steer stands");
        let flags = ["holds", "next", "launched_known", "launched_late"];
        let flags = flags.map(|name| said[name].as_bool());
        assert_eq!(
            flags,
            [false, false, false, true].map(Some),
            "{said}: {RULES}"
        );
        return;
    }
}

/// The queue of the writer is full behind a job that runs. The turn off waits for room, so that the log has it behind
/// what acted before it, and is answered once the log has it.
#[test]
fn a_turn_off_waits_for_room_in_the_queue_behind_the_job_that_runs() {
    let steered = Steered::holding("http-off-full", At::Acted);
    steered.launches(1);
    let hands = || lock(&steered.over.hub).write(Box::new(|_| Ok(())));
    let handed: Vec<_> = std::iter::from_fn(|| hands().ok()).collect();
    assert!(!handed.is_empty(), "the premise: the queue took jobs");
    steered.turns_off_beside();
    assert!(steered.told.try_recv().is_err(), "nobody is answered yet");
    steered.goes.send(()).expect("the job goes on");
    let said = steered.all(2);
    if said.len() == 2 {
        let statuses = [said["launch"].0, said["off"].0];
        assert_eq!(statuses, [202, 200], "{said:?}: {RULES}");
    }
    steered.ends(&["launch", "off"], &said);
}

/// A part asks whether steer is on while a call has the turn at the projections with the hub free, as a catch up
/// after a kept job has, and comes for the hub again. The job of a launch asks for its place meanwhile. All end.
#[test]
fn a_part_that_asks_for_steer_beside_a_catch_up_and_a_launch_ends() {
    let steered = Steered::holding("http-off-asks", At::Starts);
    steered.launches(1);
    let (hub, goes) = (Arc::clone(&steered.over.hub), steered.goes.clone());
    steered.goes_on("catch up", move |_| {
        has_the_turn(&hub, || {
            let asks = Through(Arc::clone(&hub));
            let (asked, answers) = mpsc::channel();
            thread::spawn(move || asked.send(asks.steers()));
            let on = answers.recv_timeout(TICK * 10);
            let _ = goes.send(());
            drop(lock(&hub));
            (u16::from(on == Ok(true)), String::new())
        })
    });
    let said = steered.all(2);
    if said.len() == 2 {
        assert_eq!(said["catch up"].0, 1, "the part is told that steer is on");
        assert_eq!(said["launch"].0, 202, "{said:?}");
    }
    steered.ends(&["launch", "catch up"], &said);
}

/// A launch and a prompt are in the log, and the person turns steer off before the part that starts the one and writes
/// the other asks whether it may (`launched/part.rs`, whose tests hold that it does nothing on a no). It is told no,
/// and the log keeps what it has. The same of an answer is `between_two_tries_an_answer_is_let_go_only_while_it_stands`
/// of `hub/inboxed/sent.rs`.
#[test]
fn a_part_is_told_that_steer_went_off_between_its_record_and_its_act() {
    let session = SessionId::new(Timestamp::MIN, [0x42; RANDOM_BYTES]);
    let prompt = format!("/v1/sessions/{session}/prompt");
    for path in [None, Some(prompt)] {
        let steered = Steered::holding("http-off-acts", At::Never);
        let steers = || Through(Arc::clone(&steered.over.hub)).steers();
        let recorded = match &path {
            None => steered.asker.launches(1),
            Some(path) => steered.asker.commands(1, path, r#"{"text":"Go on."}"#),
        };
        assert_eq!(recorded.0, 202, "{path:?}: {recorded:?}");
        assert!(steers(), "{path:?}: it may as long as steer is on");
        let off = steered.asker.turns_off();
        assert_eq!(off.0, 200, "{path:?}: {off:?}");
        assert!(!steers(), "{path:?}: {RULES}");
        let log = steered.asker.log();
        let has = log.contains(&"session.launched".to_owned());
        assert!(has, "{path:?}: what is recorded stays: {log:?}");
        steered.ends(&[], &BTreeMap::new());
    }
}

/// The session toward which a part acts.
fn acted_on() -> SessionId {
    SessionId::new(Timestamp::MIN, [0x42; RANDOM_BYTES])
}

/// A part of the daemon of `steered` that acts toward a session by now, as it starts a process or writes a line
/// (`launched/acts.rs`). The act is over once the sender goes, and the thread dies over it where `dies`.
fn acts(steered: &Steered, dies: bool) -> (mpsc::Sender<()>, thread::JoinHandle<()>) {
    let part = Through(Arc::clone(&steered.over.hub));
    let ((goes, go), (began, begins)) = (mpsc::channel::<()>(), mpsc::channel());
    let acting = thread::spawn(move || {
        let _acts = part.acts(acted_on()).expect("steer is on");
        began.send(()).expect("the test waits");
        let _ = go.recv();
        assert!(!dies, "the premise: the part dies as it acts");
    });
    begins.recv_timeout(WAIT).expect("the act begins");
    (goes, acting)
}

/// Steer goes off while a part acts toward a session. The turn off is answered once that is over, also where the thread
/// that did it died, and none begins after it.
#[test]
fn a_turn_off_is_answered_once_what_is_under_way_to_a_session_is_over() {
    for dies in [false, true] {
        let steered = Steered::holding("http-off-act-ends", At::Never);
        let (goes, acting) = acts(&steered, dies);
        steered.turns_off_beside();
        let none = Through(Arc::clone(&steered.over.hub)).acts(acted_on());
        assert!(none.is_none(), "no act begins any more: {RULES}");
        let early = steered.told.recv_timeout(SOON);
        assert!(early.is_err(), "answered over an act: {early:?}: {RULES}");
        drop(goes);
        assert_eq!(acting.join().is_err(), dies);
        let said = steered.all(1);
        let off = said.get("off").cloned().unwrap_or_default();
        steered.ends(&["off"], &said);
        let whole: serde_json::Value = serde_json::from_str(&off.1).unwrap_or_default();
        let told = (off.0, &whole["holds"], &whole["still_out"]);
        let (no, null) = (serde_json::json!(false), serde_json::Value::Null);
        assert_eq!(told, (200, &no, &null), "{dies}: {off:?}");
    }
}

/// What the daemon says while the act toward [`acted_on`] hangs.
fn one_is_out() -> String {
    let session = acted_on();
    format!("One act was already on its way and may still arrive: {session}.")
}

/// An act that hangs holds up nobody: the turn off is answered at its bound, and names the session that something may
/// still reach. So it is where the log does not hold the turn either, since the job of a launch hangs, and where the
/// queue behind that job has no room for the turn.
#[test]
fn a_turn_off_names_the_session_toward_which_an_act_hangs() {
    let hangs = |at, most| {
        let steered = Steered::within("http-off-act-hangs", at, most);
        let (goes, acting) = acts(&steered, false);
        let names: &[&str] = match at {
            At::Placed | At::Acted => &["off", "launch"],
            _ => &["off"],
        };
        if names.len() > 1 {
            steered.launches(1);
        }
        if at == At::Acted {
            let hands = || lock(&steered.over.hub).write(Box::new(|_| Ok(())));
            let handed = std::iter::from_fn(|| hands().ok()).count();
            assert!(handed > 0, "the premise: the queue took jobs");
        }
        steered.goes_on("off", |asker| asker.turns_off());
        let mut said = steered.all(1);
        let off = said.get("off").cloned().unwrap_or_default();
        let is_on = Through(Arc::clone(&steered.over.hub)).steers();
        drop(goes);
        let _ = steered.goes.send(());
        acting.join().expect("the act ends");
        said.extend(steered.all(names.len() - 1));
        steered.ends(names, &said);
        assert!(off.1.contains(&one_is_out()), "{at:?}: {off:?}: {RULES}");
        assert!(!is_on, "{at:?}: it is off all the same: {RULES}");
        (off.0, off.1.contains(OFF_NOT_WRITTEN))
    };
    for at in [At::Placed, At::Acted] {
        assert_eq!(hangs(at, SOON), (503, true), "{at:?}: {RULES}");
    }
    // A machine at other work may take longer than that to write the turn, and has the bound of the daemon then.
    let written = match hangs(At::Never, SOON) {
        (503, _) => hangs(At::Never, Bounds::DAEMON.steer),
        written => written,
    };
    assert_eq!(written, (200, false), "{RULES}");
}

/// An act that hangs takes nothing from the answer: the sessions that Hive launched and that run on are named beside what
/// may still arrive, and the daemon is not said to be late with them. Who asks how steer stands while the act hangs reads
/// the same at once, and nothing of an act while steer is on, nor once the act is over.
#[test]
fn an_answer_names_those_that_run_on_beside_an_act_that_hangs() {
    // A machine at other work may take longer than the first to write the turn, and has the bound of the daemon then.
    for most in [SOON, Bounds::DAEMON.steer] {
        let steered = Steered::within("http-off-act-names", At::Never, most);
        let launched = steered.asker.launches(1);
        assert_eq!(launched.0, 202, "the premise: {launched:?}");
        let (goes, acting) = acts(&steered, false);
        let asks = |method, path| {
            let (status, body) = steered.asker.asks((method, path), "", "");
            let said: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
            let names = ["launched", "launched_known", "launched_late", "still_out"];
            (status, names.map(|name| said[name].clone()))
        };
        let on = asks("GET", STEER);
        let off = asks("POST", STEER_OFF);
        let stands = asks("GET", STEER);
        drop(goes);
        acting.join().expect("the act ends");
        let over = asks("GET", STEER);
        steered.ends(&[], &BTreeMap::new());
        let is_late = [&on, &off, &stands, &over]
            .iter()
            .any(|(status, said)| *status == 503 || said[2] == true);
        if is_late && most == SOON {
            continue;
        }
        let one = on.1[0].clone();
        assert_eq!(one.as_array().map(Vec::len), Some(1), "{on:?}: {RULES}");
        let says = |out: serde_json::Value| (200, [one.clone(), true.into(), false.into(), out]);
        let none = says(serde_json::Value::Null);
        let out = says(one_is_out().into());
        assert_eq!(
            [on, off, stands, over],
            [none.clone(), out.clone(), out, none],
            "{RULES}"
        );
        return;
    }
}

/// How often each thread of the drawn test asks.
const ROUNDS: usize = 5;

/// Launches, prompts, answers, hooks, the questions of a part and of a page, and steer turned on and off, each on a
/// thread of its own and as fast as they go: nobody stands still. Once a turn off is answered that the log has, no
/// command by steer comes to the log until steer is on again.
#[test]
fn nobody_stands_still_where_all_of_it_comes_at_once() {
    let steered = Steered::holding("http-off-drawn", At::Never);
    let (hub, asker) = (&steered.over.hub, steered.asker.clone());
    let commands = Arc::new(AtomicUsize::new(1));
    let fires = |asker: &Asker, point: &str, more: &str| {
        let body = format!(
            r#"{{"hook_event_name":"{point}","session_id":"s","prompt_id":"p1","cwd":"/work/shop"{more}}}"#
        );
        asker.asks(("POST", "/hooks/claude-code"), &body, "")
    };
    fires(&asker, "SessionStart", r#","source":"startup""#);
    let (ticks, ticked) = mpsc::channel::<&'static str>();
    let session = SessionId::new(
        Timestamp::from_unix_millis(FIRED).expect("a time"),
        [0x40; RANDOM_BYTES],
    );
    let launched = |asker: &Asker| {
        let is_one = |kind: &&String| *kind == "session.launched";
        asker.log().iter().filter(is_one).count()
    };
    let threads = {
        let goes = |name: &'static str, round: Box<dyn Fn(usize) + Send>| {
            let ticks = ticks.clone();
            thread::spawn(move || {
                for n in 0..ROUNDS {
                    round(n);
                    let _ = ticks.send(name);
                }
            })
        };
        let mut all = Vec::new();
        for name in ["launches", "launches too"] {
            let (asker, commands) = (asker.clone(), Arc::clone(&commands));
            let round = move |_| {
                let _ = asker.launches(commands.fetch_add(1, Ordering::SeqCst));
            };
            all.push(goes(name, Box::new(round)));
        }
        let (prompts, next) = (asker.clone(), Arc::clone(&commands));
        let path = format!("/v1/sessions/{session}/prompt");
        let round = move |_| {
            let n = next.fetch_add(1, Ordering::SeqCst);
            let _ = prompts.commands(n, &path, r#"{"text":"Go on."}"#);
        };
        all.push(goes("prompts", Box::new(round)));
        let (answers, next) = (asker.clone(), Arc::clone(&commands));
        let round = move |n: usize| {
            let call = format!(
                r#","tool_name":"Bash","tool_use_id":"toolu_{n}","tool_input":{{"command":"ls {n}"}}"#
            );
            fires(&answers, "PreToolUse", &call);
            fires(&answers, "PermissionRequest", &call);
            let (_, inbox) = answers.asks(("GET", "/v1/inbox"), "", "");
            let inbox: serde_json::Value = serde_json::from_str(&inbox).unwrap_or_default();
            for item in inbox["items"].as_array().into_iter().flatten().take(2) {
                let path = format!("/v1/inbox/{}/answer", item["item"].as_str().expect("an id"));
                let n = next.fetch_add(1, Ordering::SeqCst);
                let _ = answers.commands(n, &path, r#"{"choice":0}"#);
            }
        };
        all.push(goes("answers", Box::new(round)));
        let asks = Through(Arc::clone(hub));
        let record = EventId::new(Timestamp::MIN, [0x41; RANDOM_BYTES]);
        let round = move |_| {
            let _ = (asks.steers(), asks.gives_still(record));
        };
        all.push(goes("a part", Box::new(round)));
        let pages = asker.clone();
        let round = move |_| {
            for path in ["/v1/sessions", "/v1/inbox", "/v1/installation", STEER] {
                let (status, body) = pages.asks(("GET", path), "", "");
                // The inbox is served while steer is on.
                let is_served =
                    [200, 503].contains(&status) || (status, path) == (501, "/v1/inbox");
                assert!(is_served, "{path}: {status}: {body}");
            }
        };
        all.push(goes("pages", Box::new(round)));
        let (turns, switches) = (asker.clone(), Arc::clone(hub));
        let round = move |_| {
            let off = turns.turns_off();
            assert_eq!(off.0, 200, "{off:?}");
            let before = launched(&turns);
            // The log takes it until the hooks tell of a session whose process nobody named, which may be who asks.
            let on = turns.asks(("POST", STEER_ON), "", "");
            assert!([200, 422].contains(&on.0), "{on:?}");
            assert_eq!(launched(&turns), before, "after the answer: {RULES}");
            lock(&switches).steers();
        };
        all.push(goes("turns steer", Box::new(round)));
        all
    };
    drop(ticks);
    let mut came = Vec::new();
    let is_over = loop {
        match ticked.recv_timeout(STILL) {
            Ok(one) => came.push(one),
            Err(why) => break why == mpsc::RecvTimeoutError::Disconnected,
        }
    };
    let went: Vec<_> = (threads.into_iter().filter(|_| is_over))
        .map(|one| one.join().is_ok())
        .collect();
    let said = is_over.then(|| ("all", (0, String::new())));
    steered.ends(&["all"], &said.into_iter().collect());
    assert!(went.iter().all(|went| *went), "{went:?}: {came:?}");
}
