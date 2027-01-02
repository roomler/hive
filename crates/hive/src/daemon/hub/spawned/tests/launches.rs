//! The job of a launch and the enforcement of the router (the module doc of `spawned.rs`, A launch): the
//! person launches sessions over the route of the API, a part of the test writes what the part of the
//! sessions writes in its job, and no harness starts.

use hive_api::contract::command::command_id;
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::resource::Resource;
use hive_api::server::{Answer, Asking, problem};
use hive_core::actor::Actor;
use hive_core::event::budget::{self, BudgetPlace, BudgetUnit};
use hive_core::event::{
    EventFields, EventId, KindName, ReportKey, Source, Who, agent, run, session,
};
use hive_core::id::{PersonId, WorkspaceId};
use hive_core::placement::{AccountRef, Tier, TierSource};
use hive_core::spine::{EndCause, Hosting, Shape, Trigger};
use hive_registry::kinds::project::ProjectPath;
use hive_router::enforce::account_of;
use hive_router::rules::stood::Stood;
use hive_store::contract::{Store as _, StoreError, StoreId};
use hive_store::ingest::places::{Disk as OnDisk, Resolve as _};

use super::*;
use crate::daemon::once::{self, Acted, Once};
use crate::daemon::parts::Serve;
use crate::daemon::placing::door::testing::by_the_places;
use crate::daemon::placing::laid::{LAUNCHES, Looked, Looks, OtherFiles, Said, read_here};
use crate::daemon::placing::lost::Lost;
use crate::daemon::placing::world::{
    UNFILED, account_id, agent_id, at, declares, held, link_to_folder, run_id, session_id, unlink,
};
use crate::daemon::served::{Command, Decided as Done, Deciding, Reply, Sent, Serving};
use crate::daemon::steered::Withdrawn;
use crate::enforce::launch::Left;

mod by_the_order;
mod into_a_checkout;
mod metered;

/// The commands of the sessions, as far as a launch: the launch `n` is of the session, the agent and the
/// run `100 + n`.
struct Launching {
    next: Arc<AtomicUsize>,
    /// The words with which a check after the placing refuses each launch, where one does.
    later: Arc<Mutex<Option<&'static str>>>,
    /// What the last job read that its session is not held to, and what it may spend.
    read: Arc<Mutex<Option<(String, Left)>>>,
    /// What the last job read of the look before it.
    looked: Arc<Mutex<Option<Looked>>>,
    /// Gets a word from each job that recorded a launch.
    steps: Arc<Mutex<Vec<&'static str>>>,
    /// What the person turns off once the next job has its place, and before it writes.
    turns: Arc<Mutex<Option<Withdrawn>>>,
    /// Gets the account of each launch that was placed, at every level.
    on: Arc<Mutex<Vec<Option<AccountRef>>>>,
    /// Gets of each launch that was placed whether it pays by a key.
    pays: Arc<Mutex<Vec<bool>>>,
}

impl Serve for Launching {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::Sessions]
    }

    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        let body: Value = serde_json::from_slice(asking.body).expect("a body of a test");
        let n = u8::try_from(self.next.fetch_add(1, Ordering::SeqCst)).expect("few launches");
        let actor = serving.actor.cloned().expect("the person asks");
        let Actor::Person { person } = &actor else {
            panic!("the person launches in a test");
        };
        let tier: Option<Tier> = serde_json::from_value(body["tier"].clone()).expect("a tier");
        let joins: Option<RunId> = serde_json::from_value(body["run"].clone()).expect("a run");
        let asked = ToPlace {
            project: serde_json::from_value(body["project"].clone()).expect("a project"),
            role: serde_json::from_value(body["role"].clone()).expect("a role"),
            tier: tier.map(|tier| (tier, *person)),
            node: serving.state.installation.node,
            run: joins.unwrap_or_else(|| run_id(100 + n)),
            opens: joins.is_none(),
            cap: None,
            knows: serde_json::from_value(body["unknown_events"].clone()).expect("a number"),
            agent: agent_id(100 + n),
            session: session_id(100 + n),
        };
        let later = *lock(&self.later);
        let (read, looked) = (Arc::clone(&self.read), Arc::clone(&self.looked));
        let (steps, turns) = (Arc::clone(&self.steps), Arc::clone(&self.turns));
        let (on, pays) = (Arc::clone(&self.on), Arc::clone(&self.pays));
        let job = move |deciding: &mut dyn Deciding| {
            *lock(&looked) = deciding.looked().cloned();
            let became = deciding.places(&asked)?;
            if let Ok(placement) = &became.placed {
                lock(&on).push(account_of(placement).cloned());
                lock(&pays).push(became.pays);
            }
            if let Some(steer) = lock(&turns).take() {
                steer.says();
            }
            let unasked = became.unasked.clone().unwrap_or_default();
            *lock(&read) = Some((unasked, became.left.clone()));
            let decided = written(deciding, became, (&asked, &actor), later)?;
            if matches!(decided, Done::Recorded { .. }) {
                lock(&steps).push("recorded");
            }
            Ok(decided)
        };
        let conflict = refusal("the id is of another command");
        Reply::Command(Command::deciding(job, conflict))
    }
}

fn refusal(words: &str) -> Answer {
    problem(&Problem::new(ErrorCode::CommandRefused, words), &[])
}

/// What the job of the launch `asked` writes once it `became` placed or not, as that of the part of the sessions
/// does.
fn written(
    deciding: &mut dyn Deciding,
    became: Became,
    (asked, actor): (&ToPlace, &Actor),
    later: Option<&str>,
) -> Result<Done, StoreError> {
    let text = |event: &Event| serde_json::to_string(event).expect("an event writes");
    let mut texts: Vec<String> = became.events.iter().map(text).collect();
    if let Err(no) = became.placed {
        if !texts.is_empty() {
            deciding.writer().append(texts)?;
        }
        return Ok(Done::Refused(refusal(&no.words)));
    }
    if let Some(words) = later {
        return Ok(Done::Refused(refusal(words)));
    }
    let Actor::Person { person } = actor else {
        panic!("the person launches in a test");
    };
    let mut starts = Vec::new();
    if asked.opens {
        let started = run::Started {
            project: asked.project,
            name: "a-launch".parse().expect("a name"),
            trigger: Trigger::Person,
            parent: None,
            step: None,
            r#loop: None,
            shape: Some(Shape::OneAgent {}),
            ticket: None,
            owner: *person,
        };
        starts.push(event_of(asked, 1, (None, None), started.into()));
    }
    let started = agent::Started {
        parent: None,
        step: None,
        template: None,
        name: "root".parse().expect("a name"),
        role: None,
        hosting: Hosting::OwnSession,
        brief: None,
        worker: None,
    };
    let agent = Some(asked.agent);
    starts.push(event_of(asked, 2, (agent, None), started.into()));
    let launched = session::Launched {
        rotation: None,
        carry: None,
        continues: None,
    };
    let of_session = (agent, Some(asked.session));
    let launched = event_of(asked, 3, of_session, launched.into());
    let id = launched.id;
    texts.splice(0..0, starts.iter().map(text));
    texts.push(text(&launched));
    let appended = deciding.writer().append(texts)?;
    let Some(Appended::New(at)) = appended.last() else {
        panic!("the store keeps a launch: {appended:?}");
    };
    Ok(Done::Recorded { event: id, at: *at })
}

/// The event `n` of the launch `asked`. It names a person where its kind has to name who caused it.
fn event_of(
    asked: &ToPlace,
    n: u8,
    (agent, session): (Option<AgentId>, Option<SessionId>),
    data: Data,
) -> Event {
    let mut random = [n; RANDOM_BYTES];
    random[1] = asked.session.to_string().bytes().fold(0, u8::wrapping_add);
    let person = PersonId::new(at(0), [7; RANDOM_BYTES]);
    let is_caused = matches!(data.who(), Who::Needed);
    let fields = EventFields {
        id: EventId::new(at(0), random),
        at: at(0),
        node: asked.node,
        source: Source::Hive,
        run: Some(asked.run),
        agent,
        session,
        turn: None,
        actor: is_caused.then_some(Actor::Person { person }),
        data,
    };
    Event::new(fields).expect("an event of a test holds together")
}

/// A hub over `home` whose file of rules sets the router to `level`, and which launches sessions.
struct Hive {
    played: Played,
    later: Arc<Mutex<Option<&'static str>>>,
    read: Arc<Mutex<Option<(String, Left)>>>,
    looked: Arc<Mutex<Option<Looked>>>,
    steps: Arc<Mutex<Vec<&'static str>>>,
    turns: Arc<Mutex<Option<Withdrawn>>>,
    on: Arc<Mutex<Vec<Option<AccountRef>>>>,
    pays: Arc<Mutex<Vec<bool>>>,
    /// What the body of a launch names beside its project, its run and its brief.
    names: Value,
    /// How many commands were sent.
    commands: u8,
}

/// What the person reads of a launch: the status and the text of its answer.
type Read = (u16, String);

impl Hive {
    fn over(home: Homely, level: Option<Level>) -> Self {
        let mut played = played(home, level);
        let (later, read, looked) = (Arc::default(), Arc::default(), Arc::default());
        let (steps, turns, on) = (Arc::default(), Arc::default(), Arc::default());
        let pays = Arc::default();
        played.hubbed.hub.steers();
        played.hubbed.hub.steered_by(Box::new(Launching {
            next: Arc::new(AtomicUsize::new(1)),
            later: Arc::clone(&later),
            read: Arc::clone(&read),
            looked: Arc::clone(&looked),
            steps: Arc::clone(&steps),
            turns: Arc::clone(&turns),
            on: Arc::clone(&on),
            pays: Arc::clone(&pays),
        }));
        Self {
            played,
            later,
            read,
            looked,
            steps,
            turns,
            on,
            pays,
            names: json!({}),
            commands: 0,
        }
    }

    /// The person turns steer off once the job of the next launch has its place, right before it writes.
    fn turns_off_in_the_job(&self) {
        *lock(&self.turns) = Some(self.played.hubbed.hub.withdrawn.clone());
    }

    /// The person launches a session into the project 2, in the run `run` or in one of its own.
    fn launches(&mut self, run: Option<RunId>) -> Read {
        self.commands += 1;
        self.sends(self.commands, run, None)
    }

    /// The id of the command `n` of the person, with its body.
    fn asks(&self, n: u8, run: Option<RunId>) -> (EventId, String) {
        let mut body = json!({ "project": project_id(2), "run": run, "role": null, "brief": "go" });
        for (name, value) in self.names.as_object().expect("the members of a body") {
            body[name.as_str()] = value.clone();
        }
        (EventId::new(at(0), [n; RANDOM_BYTES]), body.to_string())
    }

    /// The command `n` of the person, for which `laid` was read, or what the listener reads where that is `None`.
    fn sends(&mut self, n: u8, run: Option<RunId>, laid: Option<Laid>) -> Read {
        let (id, body) = self.asks(n, run);
        let (method, path, _) = LAUNCHES;
        let (id, token) = (id.to_string(), self.played.hubbed.token.clone());
        let host = format!("127.0.0.1:{PORT}");
        let headers = [
            ("Host", host.as_str()),
            ("Authorization", token.as_str()),
            ("Hive-Command", id.as_str()),
            ("Content-Type", "application/json"),
        ];
        let request = Request {
            method,
            path,
            query: "",
            headers: &headers,
            body: body.as_bytes(),
        };
        let hub = &mut self.played.hubbed.hub;
        let laid = laid.or_else(|| {
            let asked = hive_api::contract::door::Asked {
                method,
                path,
                headers: &headers,
            };
            let reading = hub.reads_launch(&asked, request.body)?.reading;
            Some(reading?.read(&SoFar::default()))
        });
        let since = Since {
            at: hub.clock.now(),
            most: WITHIN,
        };
        let laid = laid.map(Arc::new);
        let laid = (laid.as_ref(), AskedBefore::default());
        let ready = (Ready::default(), &UNASKED);
        let served = hub.serve_laid(&request, since, None, laid, ready);
        let answer = match served.unwrap_or_else(|_| panic!("a launch wants no rows")) {
            Served::Waits(waiting) => hub.answer_kept(waiting.kept_now()),
            Served::Whole(answer) => answer,
            _ => panic!("a launch is a command"),
        };
        let text = String::from_utf8(answer.body.clone()).expect("a text");
        (answer.status, text)
    }

    /// What the files of the project 2 say as they are read for a launch into it now.
    fn reads(&self) -> Laid {
        self.reading(None).read(&SoFar::default())
    }

    /// What is to be read for a launch into the project 2, in the run `run` or in one of its own.
    fn reading(&self, run: Option<RunId>) -> Reading {
        let (method, path, _) = LAUNCHES;
        let host = format!("127.0.0.1:{PORT}");
        let token = self.played.hubbed.token.clone();
        let headers = [("Host", host.as_str()), ("Authorization", token.as_str())];
        let asked = hive_api::contract::door::Asked {
            method,
            path,
            headers: &headers,
        };
        let (_, body) = self.asks(0, run);
        let ahead = self.played.hubbed.hub.reads_launch(&asked, body.as_bytes());
        let reading = ahead.expect("a launch is read ahead").reading;
        reading.expect("few are under way")
    }

    /// What the last job read that its session is not held to, and what it may spend.
    fn read(&self) -> (String, Left) {
        lock(&self.read).take().expect("a job placed a launch")
    }

    /// What a launch says while the folder of `session` is read, whose project no file names: the id that the log
    /// has of it.
    fn reads_of(&self, session: &Event) -> String {
        let events = self.played.events();
        let started = events.iter().find_map(|event| match &event.data {
            Data::RunStarted(started) if event.run == session.run => Some(started.project),
            _ => None,
        });
        let project = started.expect("the start of its run");
        format!("It now reads a folder of the project {project}.")
    }

    /// Whether `text` names a folder of the home of the test, under which its checkouts lie.
    fn names_a_folder(&self, text: &str) -> bool {
        let home = self.played.home.home.folder().file_name();
        text.contains(home.and_then(|name| name.to_str()).expect("a name"))
    }

    /// How many holds stand.
    fn held(&self) -> usize {
        self.played.desk.stands().1
    }

    /// The sessions that the log holds a launch of.
    fn launched(&self) -> Vec<SessionId> {
        let events = self.played.events();
        let launched = events
            .iter()
            .filter(|event| matches!(event.data, Data::SessionLaunched(_)));
        launched.filter_map(|event| event.session).collect()
    }
}

/// A home whose budget of a day leaves the price of one session on the tier that a launch gets, and not that of
/// one more on any tier.
fn for_one_session(name: &str) -> Homely {
    let home = Homely::new(name);
    let cap = home.price("sonnet") + 1;
    let (whole, micros) = (cap / 1_000_000, cap % 1_000_000);
    home.limits(&format!(
        "[limits]\nbudget_per_day_usd = {whole}.{micros:06}\n"
    ));
    home
}

/// The words of a budget whose money is held for other work.
const HELD: &str = "has not spent yet";

#[test]
fn a_launch_is_decided_at_its_level_and_its_decision_stands_before_its_session() {
    for (level, decides) in [
        (None, false),
        (Some(Level::Advise), true),
        (Some(Level::Enforce), true),
    ] {
        let case = format!("{level:?}: {RULES}");
        let mut hive = Hive::over(Homely::new("launch-decided"), level);
        let (status, text) = hive.launches(None);
        assert_eq!(status, 202, "{case}: {text}");
        assert_eq!(hive.launched(), [session_id(101)], "{case}");
        // The shipped cap of a day holds it from its first moment, where the router is on.
        assert_eq!(hive.held(), usize::from(decides), "{case}");
        let events = hive.played.events();
        let is_own = |event: &&Event| event.session == Some(session_id(101));
        let of_session: Vec<&Event> = events.iter().filter(is_own).collect();
        let decided = of_session.iter().find_map(|event| match &event.data {
            Data::PlacementDecided(decided) => Some((event.agent, decided.level)),
            _ => None,
        });
        let wanted = level.map(|level| (Some(agent_id(101)), level));
        assert_eq!(decided, wanted, "{case}");
        let last = of_session.last().map(|event| &event.data);
        assert!(matches!(last, Some(Data::SessionLaunched(_))), "{case}");
    }
}

#[test]
fn of_two_launches_at_the_last_of_a_budget_the_second_reads_what_is_held_for_the_first() {
    let mut hive = Hive::over(for_one_session("launch-last"), Some(Level::Enforce));
    assert_eq!(hive.launches(None).0, 202, "{RULES}");
    // The log holds its launch and no start of it, so it is not over.
    for _ in 0..2 {
        let (status, text) = hive.launches(None);
        assert!(
            status == 422 && text.contains(HELD),
            "{RULES}: {status} {text}"
        );
        assert_eq!(hive.held(), 1, "a refusal holds nothing: {RULES}");
    }
    assert_eq!(hive.launched(), [session_id(101)], "{RULES}");
    assert_eq!(
        hive.played.enforced(),
        ["decided"],
        "no budget is reached: {RULES}"
    );
    // It did not begin, which its part writes as its end.
    let asked = ToPlace {
        project: project_id(2),
        role: None,
        tier: None,
        node: hive.played.events()[0].node,
        run: run_id(101),
        opens: true,
        cap: None,
        knows: None,
        agent: agent_id(101),
        session: session_id(101),
    };
    let ended = session::Ended {
        cause: EndCause::Lost {},
        harness_id: None,
    };
    let of = (Some(asked.agent), Some(asked.session));
    let ended = event_of(&asked, 9, of, ended.into());
    let ended = serde_json::to_value(&ended).expect("an event writes");
    hive.played.keeps(&ended);
    let (status, text) = hive.launches(None);
    assert_eq!(status, 202, "{RULES}: {text}");
    assert_eq!(
        hive.held(),
        1,
        "the one of the launch that goes on: {RULES}"
    );
}

#[test]
fn a_hold_for_a_launch_that_never_spends_ends_by_its_time() {
    let mut hive = Hive::over(for_one_session("launch-time"), Some(Level::Enforce));
    assert_eq!(hive.launches(None).0, 202, "{RULES}");
    for (minutes, status) in [(9, 422), (1, 202)] {
        let clock = Arc::clone(&hive.played.clock);
        clock.advance(Duration::from_millis(minutes * 60_000).expect("a duration"));
        assert_eq!(
            hive.launches(None).0,
            status,
            "after {minutes} more: {RULES}"
        );
    }
}

#[test]
fn a_launch_and_a_worker_do_not_both_take_the_last_of_a_budget() {
    let mut hive = Hive::over(for_one_session("launch-first"), Some(Level::Enforce));
    assert_eq!(hive.launches(None).0, 202, "{RULES}");
    let told = hive.played.spawns("toolu_1");
    assert_eq!(told["permissionDecision"], "deny", "{RULES}: {told}");

    let mut hive = Hive::over(for_one_session("worker-first"), Some(Level::Enforce));
    let told = hive.played.spawns("toolu_1");
    assert_ne!(told["permissionDecision"], "deny", "{RULES}: {told}");
    let (status, text) = hive.launches(None);
    assert!(
        status == 422 && text.contains(HELD),
        "{RULES}: {status} {text}"
    );
    assert!(hive.launched().is_empty(), "{RULES}");
}

#[test]
fn a_reached_budget_refuses_a_launch_in_its_words_and_the_log_names_it_once() {
    for level in [Level::Advise, Level::Enforce] {
        let mut hive = Hive::over(for_one("launch-reached"), Some(level));
        hive.played.spawns("toolu_1");
        hive.played.requested("a1");
        let ran = model("opus");
        hive.played.posts(result("toolu_1", "a1", ran.as_str()));
        let before = hive.played.events().len();
        for _ in 0..2 {
            let (status, text) = hive.launches(None);
            assert_eq!(status, 422, "{level:?}: {RULES}: {text}");
            for says in ["the budget of the day", "project.toml"] {
                assert!(text.contains(says), "{says}, {level:?}: {RULES}: {text}");
            }
        }
        let events = hive.played.events();
        let names = |event: &Event| match &event.data {
            Data::BudgetReached(_) => "reached",
            Data::BudgetRefused(_) => "refused",
            Data::NeedsYouRaised(_) => "raised",
            _ => "another",
        };
        let of_launches: Vec<_> = events[before..].iter().map(names).collect();
        assert_eq!(
            of_launches,
            ["reached", "refused", "raised", "refused"],
            "{level:?}: {RULES}"
        );
        let runs = events[before..].iter().filter_map(|event| event.run);
        assert_eq!(runs.count(), 0, "no run was opened, {level:?}: {RULES}");
    }
}

/// A budget and its day have one item, whether a launch meets the budget first or a worker of a session does. Its
/// words are of what met it, and those of a launch are of the workers too. They say what of the spend is an estimate.
#[test]
fn a_reached_budget_raises_one_item_whether_a_launch_or_a_worker_meets_it_first() {
    let new = "claude-opus-99";
    for (is_launch_first, ran) in [
        (true, model("opus").as_str()),
        (true, new),
        (false, model("opus").as_str()),
        (false, new),
    ] {
        let case = format!("a launch first: {is_launch_first}, {ran}: {RULES}");
        let mut hive = Hive::over(for_one("launch-item"), Some(Level::Enforce));
        hive.played.spawns("toolu_1");
        hive.played.requested_of("a1", ran);
        let ended = result("toolu_1", "a1", model("opus").as_str());
        hive.played.posts(ended);
        assert_eq!(hive.played.items(), [], "nothing met it yet, {case}");
        for is_launch in [is_launch_first, !is_launch_first, is_launch_first] {
            if is_launch {
                let (status, text) = hive.launches(None);
                assert_eq!(status, 422, "{case}: {text}");
            } else {
                let call = format!("toolu_{}", hive.played.next);
                let told = hive.played.spawns(&call);
                assert_eq!(told["permissionDecision"], "deny", "{case}: {told}");
            }
            let events = hive.played.events();
            let reached: Vec<EventId> = (events.iter())
                .filter(|event| matches!(event.data, Data::BudgetReached(_)))
                .map(|event| event.id)
                .collect();
            let items = hive.played.items();
            let [(of, words)] = &items[..] else {
                panic!("one item, {case}: {items:?}");
            };
            assert_eq!(reached, [*of], "{case}");
            let says = "Hive launches no session under it";
            assert_eq!(words.contains(says), is_launch_first, "{case}: {words}");
            assert!(words.contains("no new worker starts"), "{case}: {words}");
            let price = format!("{new} has a price that takes the place of the estimate");
            assert_eq!(words.contains(&price), ran == new, "{case}: {words}");
        }
    }
}

/// The files of a home that declare these folders for each project, and give each another place than the one that
/// the home keeps of it where `moved` says so.
struct Elsewhere {
    of: Arc<dyn Grounds>,
    folders: Vec<&'static str>,
    moved: bool,
}

impl Grounds for Elsewhere {
    fn stands(&self, place: Option<&Place>) -> Stands {
        let stands = self.of.stands(place);
        if !self.moved {
            return stands;
        }
        let stood = Stood {
            path: ProjectPath::new("shop/web").expect("a path"),
            above: vec![project_id(9)],
        };
        let stood = [2, 3].map(|n| (project_id(n), stood.clone())).into();
        let door = by_the_places(&stands.snapshot, project_id(UNFILED), stood);
        Stands { door, ..stands }
    }

    fn types(&self, place: Option<&Place>, config: Option<&Path>) -> Types {
        self.of.types(place, config)
    }

    fn folders(&self, _: ProjectId, here: NodeId) -> Vec<Place> {
        let of = self.of.folders(project_id(2), here).remove(0);
        let one = |folder: &&str| Place {
            key: (*folder).to_owned(),
            workspace: hive_core::id::WorkspaceId::derived(here, folder),
            folder: Folder::new((*folder).to_owned()).expect("a folder"),
            ..of.clone()
        };
        self.folders.iter().map(one).collect()
    }
}

/// The files of `hive` declare `folders` from now on, and the home keeps another place of each project where
/// `moved` says so.
fn elsewhere(hive: &mut Hive, folders: Vec<&'static str>, moved: bool) {
    let placing = hive.played.hubbed.hub.placing.as_mut();
    let placing = placing.expect("the hub places workers");
    let of = Arc::clone(&placing.grounds);
    placing.grounds = Arc::new(Elsewhere { of, folders, moved });
}

/// A folder is named by the id of any of its spellings that the daemon has: that of the project file, and that of a
/// session which was there, both through a link here. A harness may write the folder in another way with no link as
/// well: with a separator at the end, and on Windows with `/` or a small letter of the drive. What counts is where each
/// leads now. A launch runs in the folder that the file declares, as the disk has it, and one that names a folder to
/// which nothing of the project leads is refused, as one that names a folder which nobody spelled is. So is one that
/// names the folder of a session whose place a link has taken since.
#[test]
fn a_launch_takes_the_folder_to_which_the_spelling_that_it_names_leads_now() {
    let mut hive = Hive::over(Homely::new("launch-linked"), Some(Level::Enforce));
    let home = hive.played.home.home.folder().to_owned();
    let [work, other, away, taken] = ["work", "other", "away", "taken"].map(|name| {
        let name = format!("linked-{name}");
        let folder = home.join(name);
        std::fs::create_dir_all(&folder).expect("a folder of the test");
        folder
    });
    let [of_the_file, of_a_session, beside] =
        ["linked-1", "linked-2", "linked-3"].map(|name| home.join(name));
    link_to_folder(&work, &of_the_file);
    link_to_folder(&work, &of_a_session);
    link_to_folder(&away, &beside);
    let declared = format!(
        "[[workspace]]\npath = '{}'\n[[workspace]]\npath = '{}'\n",
        of_the_file.display(),
        other.display()
    );
    let file = "projects/shop/web/project.toml";
    hive.played.home.writes(file, &declares(2, &declared));
    hive.starts_over_files();
    let here = hive.played.hubbed.hub.installation.node;
    let text = |folder: &Path| Folder::new(folder.display().to_string()).expect("a folder");
    let as_the_system = |folder: &Path| {
        let folder = OnDisk.resolve(&text(folder)).resolved.expect("it stands");
        std::path::PathBuf::from(folder.as_str())
    };
    let resolved = |folder: &Path| text(&as_the_system(folder)).workspace(here);
    let (taken, target) = (as_the_system(&taken), work.clone());
    let written = as_the_system(&work).display().to_string();
    let (work, other) = (resolved(&work), resolved(&other));
    let workspace = |start: &Event| match &start.data {
        Data::SessionStarted(started) => started.workspace,
        data => panic!("the start of a session: {data:?}"),
    };
    let through = workspace(&hive.meets("s5", &of_a_session));
    let outside = workspace(&hive.meets("s6", &beside));
    let stood = workspace(&hive.meets("s7", &taken));
    assert_eq!(stood, resolved(&taken), "the premise: {RULES}");
    let as_the_file = text(&of_the_file).workspace(here);
    let mut spelled = vec![through, as_the_file];
    let mut others = vec![("s8", format!("{written}/"))];
    if cfg!(windows) {
        let small = written[..1].to_lowercase() + &written[1..];
        others.extend([("s9", written.replace('\\', "/")), ("s10", small)]);
    }
    for (name, folder) in others {
        spelled.push(workspace(&hive.meets(name, Path::new(&folder))));
    }
    assert!(!spelled.contains(&work), "the premise: {RULES}");

    let runs_in = |hive: &mut Hive, named, folder: Option<_>| {
        hive.names = json!({ "workspace": named });
        let before = placed_in(hive).len();
        let (status, text) = hive.launches(None);
        let placed = placed_in(hive).split_off(before);
        if let Some(folder) = folder {
            assert_eq!((status, placed), (202, vec![folder]), "{RULES}: {text}");
        } else {
            let says = text.contains("no project file declares the folder of this launch");
            assert!(status == 422 && says, "{RULES}: {status} {text}");
            assert!(placed.is_empty(), "{RULES}");
        }
    };
    runs_in(&mut hive, work, Some(work));
    for named in spelled {
        runs_in(&mut hive, named, Some(work));
    }
    runs_in(&mut hive, other, Some(other));
    let unknown = hive_core::id::WorkspaceId::derived(here, "elsewhere");
    runs_in(&mut hive, outside, None);
    runs_in(&mut hive, unknown, None);
    // The link of the session leads to a folder now that no file declares.
    unlink(&of_a_session);
    link_to_folder(&away, &of_a_session);
    runs_in(&mut hive, through, None);
    // A link to the folder of the project stands where another session was.
    std::fs::remove_dir(&taken).expect("the folder goes");
    link_to_folder(&target, &taken);
    runs_in(&mut hive, stood, None);
}

/// The folders in which the launches of the log were placed.
fn placed_in(hive: &Hive) -> Vec<hive_core::id::WorkspaceId> {
    let events = hive.played.events();
    let placed = events.iter().filter_map(|event| match &event.data {
        Data::PlacementDecided(decided) => Some(decided.placement.workspace),
        _ => None,
    });
    placed.collect()
}

/// A refusal is the answer to a command, so its words name none of the folders to choose from.
#[test]
fn a_launch_with_more_than_one_folder_to_run_in_is_refused_and_names_none_of_them() {
    let mut hive = Hive::over(Homely::new("launch-two-folders"), Some(Level::Enforce));
    elsewhere(&mut hive, vec!["/work/shop", "/work/other"], false);
    let (status, text) = hive.launches(None);
    let says = text.contains("more than one folder on this node. You can name the one");
    assert!(status == 422 && says, "{RULES}: {status} {text}");
    assert!(!text.contains("/work"), "no folder: {RULES}: {text}");
    let page = "docs/concepts/project.md";
    assert!(text.contains(page), "where they are: {RULES}: {text}");
}

/// A launch that is refused, since its run is of another project, leaves nothing of the asked project beside that
/// run: its files would hold the run from then on, and its budgets count what the run spent.
#[test]
fn a_launch_into_a_run_of_another_project_leaves_that_run_as_it_was() {
    let mut hive = Hive::over(for_one("launch-other-run"), Some(Level::Enforce));
    let registry = hive.played.home.registry();
    let files = registry.current();
    let mut projects = files.all::<ProjectKind>().into_iter();
    let web = projects.find(|one| one.definition.id == project_id(2));
    let web = web.expect("the file of the project 2").origin.clone();
    let ground = Ground {
        registry: Mutex::new(registry),
        home: hive.played.home.home.folder().to_owned(),
        asked: Arc::clone(&hive.played.asked),
        worktree: Some(("/work/shop", web)),
    };
    let desk = Arc::clone(&hive.played.desk);
    let hub = &mut hive.played.hubbed.hub;
    hub.place_workers(desk, Arc::new(ground));
    // The session s2 runs in the project 3, which stands below nothing.
    hive.played.session = "s2";
    hive.played.posts(json!({
        "hook_event_name": "SessionStart",
        "cwd": "/work/till",
        "source": "startup",
        "model": model("opus").as_str(),
    }));
    hive.played.posts(json!({
        "hook_event_name": "PreToolUse",
        "prompt_id": "p1",
        "tool_name": "Bash",
        "tool_use_id": "toolu_1",
        "tool_input": { "command": "ls" },
    }));
    let events = hive.played.events();
    let of_till = events.iter().find_map(|event| match &event.data {
        Data::RunStarted(started) if started.project == project_id(3) => event.run,
        _ => None,
    });
    let of_till = of_till.expect("a run of the project 3");
    let holds = |hive: &Hive| {
        let placing = hive.played.hubbed.hub.placing.as_ref();
        lock(&placing.expect("the hub places workers").held).of(of_till, project_id(3))
    };
    assert_eq!(holds(&hive), [project_id(3)], "{RULES}");
    let (status, text) = hive.launches(Some(of_till));
    assert!(
        status == 422 && text.contains("as one of its project"),
        "{RULES}: {status} {text}"
    );
    assert_eq!(holds(&hive), [project_id(3)], "{RULES}");
}

impl Hive {
    /// The event of the kind of `data` of the run `run`, by `actor`, as the event `n` that a test puts into the log.
    /// The projections of the hub have it then.
    fn keeps_of(&mut self, n: u8, run: RunId, actor: Actor, data: Data) {
        let fields = EventFields {
            id: EventId::new(at(0), [n; RANDOM_BYTES]),
            at: at(0),
            node: self.played.hubbed.hub.installation.node,
            source: Source::Hive,
            run: Some(run),
            agent: None,
            session: None,
            turn: None,
            actor: Some(actor),
            data,
        };
        let event = Event::new(fields).expect("an event of a test holds together");
        let event = serde_json::to_value(&event).expect("an event writes");
        self.played.keeps(&event);
        self.played.hubbed.hub.catch_up_under_the_lock();
    }

    /// A minute passes.
    fn waits_a_minute(&self) {
        let minute = Duration::from_millis(60_000).expect("a duration");
        self.played.clock.advance(minute);
    }

    /// The daemon starts over the checkouts of the home, of which it has read none.
    fn starts_over_checkouts(&mut self) {
        let checkouts = Checkouts::of(&self.played);
        let desk = Arc::clone(&self.played.desk);
        let hub = &mut self.played.hubbed.hub;
        hub.place_workers(desk, Arc::new(checkouts));
    }

    /// The daemon starts over the files of the home, and asks the disk for the folders that they name.
    fn starts_over_files(&mut self) -> Arc<dyn Grounds> {
        let facts = &self.played.hubbed.hub.installation;
        let ids = hive_store::ingest::Home {
            node: facts.node,
            person: facts.person,
            unfiled: project_id(9),
        };
        let watching = crate::daemon::defined::Watching::load(
            self.played.home.home.folder(),
            ids,
            Arc::clone(&self.played.clock) as _,
            Arc::new(Disk),
            Arc::new(OnDisk),
            None,
        );
        let desk = Arc::clone(&self.played.desk);
        let hub = &mut self.played.hubbed.hub;
        let grounds = watching.grounds(None);
        hub.place_workers(desk, Arc::clone(&grounds));
        grounds
    }

    /// The daemon starts over the files of the home and what the home keeps of a start before.
    fn starts_again(&mut self) {
        let facts = &self.played.hubbed.hub.installation;
        let ids = hive_store::ingest::Home {
            node: facts.node,
            person: facts.person,
            unfiled: project_id(UNFILED),
        };
        let watching = crate::daemon::defined::Watching::load(
            self.played.home.home.folder(),
            ids,
            Arc::clone(&self.played.clock) as _,
            Arc::new(Disk),
            Arc::new(OnDisk),
            None,
        );
        let (said, _) = crate::daemon::diagnostics::Diagnostics::new();
        let log = MemoryStore::new(StoreId::from_uuid(uuid::Uuid::nil()));
        let mut watching = watching.keeping(&said, || Box::new(log.reader()));
        watching.known();
        let desk = Arc::clone(&self.played.desk);
        let hub = &mut self.played.hubbed.hub;
        hub.place_workers(desk, watching.grounds(None));
    }

    /// The person starts the session `name` in `folder`, and it runs a command there: the event of its start.
    fn meets(&mut self, name: &'static str, folder: &Path) -> Event {
        self.meets_by("startup", name, folder)
    }

    /// [`Self::meets`], where the harness says that it starts the session by `source`.
    fn meets_by(&mut self, source: &str, name: &'static str, folder: &Path) -> Event {
        self.played.session = name;
        self.played.posts(json!({
            "hook_event_name": "SessionStart",
            "cwd": folder,
            "source": source,
            "model": model("opus").as_str(),
        }));
        self.played.posts(json!({
            "hook_event_name": "PreToolUse",
            "prompt_id": "p1",
            "cwd": folder,
            "tool_name": "Bash",
            "tool_use_id": "toolu_0",
            "tool_input": { "command": "ls" },
        }));
        self.played.session = "s1";
        let is_its_start = |event: &Event| match &event.data {
            Data::SessionStarted(started) => {
                let of = started.harness_id.as_ref();
                of.is_some_and(|of| of.as_str() == name)
            }
            _ => false,
        };
        let started = self.played.events().into_iter().find(is_its_start);
        started.expect("the log holds its start")
    }

    /// The transcript says that the session which `start` began continues the session `other`, so the run of that one
    /// takes in its own.
    fn continues(&mut self, start: Event, other: &str) {
        let source = Source::TranscriptImport;
        let key = ReportKey {
            about: start.id,
            kind: KindName::of::<session::Reported>(),
            source: source.clone(),
        };
        let continues = session::Derivation {
            how: session::DerivedHow::Resumed,
            session: ExternalId::from_reported(other).expect("an id"),
        };
        let reported = session::Reported {
            about: start.id,
            on: session::ReportOn::Started {
                model: None,
                effort: None,
                account: None,
                derived_from: Some(vec![continues]),
            },
        };
        let reported = EventFields {
            id: EventId::reported(&key),
            source,
            data: reported.into(),
            ..start.into_fields()
        };
        let reported = Event::new(reported).expect("an event of a test holds together");
        let reported = serde_json::to_value(&reported).expect("an event writes");
        self.played.keeps(&reported);
    }

    /// The run `n` of the project 2 is started below the run of the event `above`, by the agent of that one.
    fn starts_below(&mut self, n: u8, above: &Event) -> RunId {
        let started = run::Started {
            project: project_id(2),
            name: "below".parse().expect("a name"),
            trigger: Trigger::Run,
            parent: above.run,
            step: None,
            r#loop: None,
            shape: None,
            ticket: None,
            owner: PersonId::new(at(0), [7; RANDOM_BYTES]),
        };
        let agent = above.agent.expect("an agent of its run starts it");
        self.keeps_of(n, run_id(n), Actor::Agent { agent }, started.into());
        run_id(n)
    }
}

/// The run of a session of the project 3 stands above the run that the launch joins, and Hive read no file of that
/// project when it asked the place of that session.
fn below_till(name: &str, level: Level) -> (Hive, Event, std::path::PathBuf) {
    let mut hive = Hive::over(Homely::new(name), Some(level));
    let till = hive.played.home.home.folder().join("till");
    std::fs::create_dir_all(&till).expect("a folder of a test");
    hive.starts_over_checkouts();
    let above = hive.meets("s2", &till);
    let reading = hive.played.hubbed.hub.learns_ahead();
    let reading = reading.expect("its place is to be asked");
    assert_eq!(reading.learns(), Some(true), "{RULES}");
    (hive, above, till)
}

/// A cap of a run holds the runs below it as well. So where nothing stood at the folder of a run, the budget of one below
/// it says so.
#[test]
fn the_budget_of_a_run_names_the_one_above_it_whose_folder_is_away() {
    let mut hive = Hive::over(Homely::new("hub-above-away"), Some(Level::Enforce));
    hive.starts_over_checkouts();
    let away = hive.played.home.home.folder().join("away");
    let above = hive.meets("s2", &away);
    let below = hive.starts_below(50, &above);
    let place = json!({ "kind": "run", "run": below });
    let (status, answer) = hive.played.sets(1, &place, Some(1));
    assert_eq!(status, 202, "{answer}: {RULES}");
    let named = json!({ "kind": "run_folder", "run": above.run });
    let unweighed = answer["unweighed"].as_array();
    let is_named = unweighed.is_some_and(|each| each.contains(&named));
    assert!(is_named, "{answer}: {RULES}");
}

/// Writes the file of the project 3 into the folder `till` of `hive`, with this cap for each of its runs.
fn caps_till(hive: &Hive, cap: &str) {
    let text = format!("name = \"till\"\n[limits]\nbudget_per_run_usd = {cap}\n");
    let home = &hive.played.home;
    home.writes("till/.hive/project.toml", &world::declares(3, &text));
}

/// The files of the checkouts of a home, where the reading of one place waits until the test lets it go.
struct Slow {
    of: Checkouts,
    /// How the folder of that place ends.
    at: &'static str,
    began: Mutex<mpsc::Sender<()>>,
    goes: Mutex<mpsc::Receiver<()>>,
}

impl Grounds for Slow {
    fn stands(&self, place: Option<&Place>) -> Stands {
        if place.is_some_and(|place| Path::new(place.folder.as_str()).ends_with(self.at)) {
            // Once the test is done with this place nothing waits here.
            let _ = lock(&self.began).send(());
            let _ = lock(&self.goes).recv_timeout(WITHIN);
        }
        self.of.stands(place)
    }

    fn types(&self, place: Option<&Place>, config: Option<&Path>) -> Types {
        self.of.types(place, config)
    }

    fn folders(&self, project: ProjectId, here: NodeId) -> Vec<Place> {
        self.of.folders(project, here)
    }
}

/// The hand of a test on its slow place, and the reading that is at it.
struct Hand {
    begins: mpsc::Receiver<()>,
    go: mpsc::Sender<()>,
    so_far: SoFar,
    reader: Option<std::thread::JoinHandle<Laid>>,
}

impl Hand {
    /// Begins `reading`, until it is at the slow place.
    fn begins(&mut self, reading: Reading) {
        self.so_far = SoFar::default();
        let told = self.so_far.clone();
        self.reader = Some(std::thread::spawn(move || reading.read(&told)));
        let begun = self.begins.recv_timeout(WITHIN);
        begun.expect("that place is read");
    }

    /// Lets the reading go on to its end.
    fn ends(&mut self) -> Laid {
        self.go.send(()).expect("the reading waits");
        let reader = self.reader.take().expect("a reading is under way");
        reader.join().expect("it ends")
    }
}

impl Hive {
    /// The daemon starts over the checkouts of the home, and reads for a launch into the run `run`, or into one of
    /// its own, until it is at the folder `at`, where it stays.
    fn reads_slowly(&mut self, run: Option<RunId>, at: &'static str) -> Hand {
        let (began, begins) = mpsc::channel();
        let (go, goes) = mpsc::channel();
        let slow = Slow {
            of: Checkouts::of(&self.played),
            at,
            began: Mutex::new(began),
            goes: Mutex::new(goes),
        };
        let desk = Arc::clone(&self.played.desk);
        let hub = &mut self.played.hubbed.hub;
        hub.place_workers(desk, Arc::new(slow));
        let mut hand = Hand {
            begins,
            go,
            so_far: SoFar::default(),
            reader: None,
        };
        hand.begins(self.reading(run));
        hand
    }

    /// The daemon has read the files of the project 3, as after a scan.
    fn knows_till(&mut self) {
        let mut tree = world::tree_of_projects();
        tree.push(world::project_of_tree(3, "till", None));
        let world = World {
            projects: vec![(None, tree)],
            accounts: Homely::accounts(),
            ..first_world()
        };
        let prices = self.played.home.prices();
        self.played.hubbed.hub.define(world, Some(prices));
    }
}

/// Before the job Hive reads the folder of a run above the launch anew. So a file that came there since holds the
/// launch, and one that is not there refuses it at `enforce`, with that folder and what helps.
#[test]
fn a_launch_is_held_by_the_cap_that_a_file_gives_a_run_above_it() {
    for is_gone in [false, true] {
        let case = format!("{is_gone}: {RULES}");
        let (mut hive, above, till) = below_till("launch-below", Level::Enforce);
        let below = hive.starts_below(55, &above);
        if is_gone {
            std::fs::remove_dir(&till).expect("a folder of a test goes");
        }
        let (status, text) = hive.launches(Some(below));
        assert_eq!(status, 422, "{case}: {text}");
        for says in [
            "of which Hive could read no file",
            "till, where it works, and above",
            "You can launch this into a run of its own.",
        ] {
            assert!(text.contains(says), "{says}: {case}: {text}");
        }
        assert_eq!((hive.held(), hive.launched()), (0, Vec::new()), "{case}");
        // In a run of its own it goes.
        let (status, text) = hive.launches(None);
        assert_eq!(status, 202, "{case}: {text}");
        caps_till(&hive, "0.01");
        let (status, text) = hive.launches(Some(below));
        let says = "the budget of the run leaves too little for it";
        assert!(status == 422 && text.contains(says), "{case}: {text}");
    }
    let (mut hive, above, _) = below_till("launch-below-wide", Level::Enforce);
    let below = hive.starts_below(55, &above);
    caps_till(&hive, "1000");
    let (status, text) = hive.launches(Some(below));
    assert_eq!(status, 202, "{RULES}: {text}");
    let (said, left) = hive.read();
    let thousand = Money::from_micros(1_000_000_000).expect("a cap");
    assert_eq!((&*said, left), ("", Left::Within(thousand)), "{RULES}");
}

#[test]
fn at_advise_a_launch_below_a_run_whose_files_do_not_read_goes_and_says_so() {
    let (mut hive, above, _) = below_till("launch-below-advise", Level::Advise);
    let below = hive.starts_below(55, &above);
    hive.played.said.taken();
    let (status, text) = hive.launches(Some(below));
    assert_eq!(status, 202, "{RULES}: {text}");
    let (read, left) = hive.read();
    assert_eq!(left, Left::Unheld, "{RULES}");
    for text in [hive.played.said.taken(), read] {
        let says = "where a run above this one works, so the launch was not held to any cap";
        assert!(text.contains(says), "{RULES}: {text}");
        let knows = text.contains("No budget holds this session");
        assert!(!knows, "nobody knows that: {RULES}: {text}");
    }
    // Its files are read at this level too.
    let (mut hive, above, _) = below_till("launch-below-advise-cap", Level::Advise);
    let below = hive.starts_below(55, &above);
    caps_till(&hive, "0.01");
    let (status, text) = hive.launches(Some(below));
    assert_eq!(status, 202, "{RULES}: {text}");
    let cent = Money::from_micros(10_000).expect("a cap");
    assert_eq!(hive.read().1, Left::Within(cent), "{RULES}");
}

/// What a reading did not look at may say more once it is asked again. What it looked at does not.
#[test]
fn a_launch_waits_where_a_run_above_it_came_after_its_files_were_read() {
    for level in [Level::Advise, Level::Enforce] {
        let case = format!("{level:?}: {RULES}");
        let (mut hive, above, _) = below_till("launch-below-late", level);
        let laid = hive.reading(Some(run_id(55))).read(&SoFar::default());
        let below = hive.starts_below(55, &above);
        let (status, text) = hive.sends(1, Some(below), Some(laid));
        let waits = text.contains("still reads where each run works");
        let is_enforced = level == Level::Enforce;
        assert_eq!(
            (status == 422, waits),
            (is_enforced, is_enforced),
            "{case}: {text}"
        );
        let (status, text) = hive.sends(2, Some(below), None);
        let is_refused = text.contains("of which Hive could read no file");
        assert_eq!(
            (status == 422, is_refused),
            (is_enforced, is_enforced),
            "{case}: {text}"
        );
    }
}

/// The words of a launch that waits for the places of the other runs.
const READS: &str = "still reads where each run works";

/// The words that no launch has while nobody knows whether they are true.
const UNHELD: &str = "No budget holds this session";

/// Two launches at once below a run whose checkout holds the one file of its project, which gives it a cap. The first
/// one reads it, so the daemon knows that project by the job of the second, which found the first at the reading.
#[test]
fn of_two_launches_at_once_below_a_run_neither_passes_the_cap_that_the_first_one_reads() {
    let (mut hive, above, _) = below_till("launch-below-two", Level::Enforce);
    let below = hive.starts_below(55, &above);
    caps_till(&hive, "0.01");
    let mut first = hive.reads_slowly(Some(below), "till");
    let second = hive.reading(Some(below)).read(&SoFar::default());
    let capped = "the budget of the run leaves too little for it";
    for (n, laid, says) in [
        (1, Some(first.ends()), capped),
        (2, Some(second), READS),
        (3, None, capped),
    ] {
        let (status, text) = hive.sends(n, Some(below), laid);
        assert!(
            status == 422 && text.contains(says),
            "{n}: {RULES}: {status} {text}"
        );
    }
    assert_eq!((hive.held(), hive.launched()), (0, Vec::new()), "{RULES}");
}

/// One launch alone, whose time is over once its reading was in the folder of the run above and is held up by
/// another place. The daemon knows the project of that folder by then, by a scan or by the reading alone.
#[test]
fn a_launch_whose_time_ends_after_the_folder_of_a_run_above_was_read_waits_for_its_cap() {
    for is_scanned in [false, true] {
        let case = format!("{is_scanned}: {RULES}");
        let (mut hive, above, _) = below_till("launch-below-alone", Level::Enforce);
        let below = hive.starts_below(55, &above);
        caps_till(&hive, "0.01");
        let so_far = SoFar::default();
        let whole = hive.reading(Some(below)).read(&so_far);
        assert!(whole.files().is_ok_and(|files| files.all), "{case}");
        if is_scanned {
            hive.knows_till();
        }
        for (n, laid, says) in [
            (1, Some(so_far.taken()), READS),
            (2, None, "the budget of the run leaves too little for it"),
        ] {
            let (status, text) = hive.sends(n, Some(below), laid);
            assert!(
                status == 422 && text.contains(says),
                "{n}: {case}: {status} {text}"
            );
        }
        assert_eq!((hive.held(), hive.launched()), (0, Vec::new()), "{case}");
    }
}

/// Two checkouts of one project, as two branches of it. The one without a cap was read, and the one of the run above,
/// which has a cap, is on a disk that is slow to answer.
#[test]
fn a_launch_below_a_run_in_a_checkout_that_is_still_read_waits_or_says_so_whatever_another_one_says()
 {
    for level in [Level::Advise, Level::Enforce] {
        let case = format!("{level:?}: {RULES}");
        let mut hive = Hive::over(Homely::new("launch-branches"), Some(level));
        let capped = "name = \"till\"\n[limits]\nbudget_per_run_usd = 0.01\n";
        for (checkout, text) in [("one/till", "name = \"till\"\n"), ("two/till", capped)] {
            let file = format!("{checkout}/.hive/project.toml");
            hive.played.home.writes(&file, &world::declares(3, text));
        }
        hive.starts_over_checkouts();
        let root = hive.played.home.home.folder().to_owned();
        hive.meets("s4", &root.join("one/till"));
        let above = hive.meets("s2", &root.join("two/till"));
        let below = hive.starts_below(55, &above);
        let mut slow = hive.reads_slowly(Some(below), "two/till");
        hive.knows_till();
        hive.played.said.taken();
        for n in 1..3 {
            let laid = hive.reading(Some(below)).read(&SoFar::default());
            let (status, text) = hive.sends(n, Some(below), Some(laid));
            let reads = if level == Level::Enforce {
                assert_eq!(status, 422, "{case}: {text}");
                let helps = "You can launch this into a run of its own.";
                assert!(text.contains(helps), "{case}: {text}");
                vec![text]
            } else {
                assert_eq!(status, 202, "{case}: {text}");
                let (read, left) = hive.read();
                assert_eq!(left, Left::Unheld, "{case}");
                vec![read, hive.played.said.taken()]
            };
            // The daemon says what it said already once.
            for text in reads.into_iter().take(if n == 1 { 2 } else { 1 }) {
                for says in [READS, "It now reads a folder of the project till."] {
                    assert!(text.contains(says), "{n}: {says}: {case}: {text}");
                }
                assert!(!hive.names_a_folder(&text), "{n}: {case}: {text}");
                assert!(!text.contains(UNHELD), "{n}: {case}: {text}");
            }
        }
        // One in a run of its own is held by nothing there, so it waits for nothing.
        let laid = hive.reading(None).read(&SoFar::default());
        let (status, text) = hive.sends(3, None, Some(laid));
        assert_eq!(status, 202, "{case}: {text}");
        assert!(hive.read().0.contains(UNHELD), "{case}");
        slow.ends();
        // What is held for those that went is over by its time.
        for _ in 0..11 {
            hive.waits_a_minute();
        }
        let (status, text) = hive.sends(4, Some(below), None);
        if level == Level::Enforce {
            let says = "the budget of the run leaves too little for it";
            assert!(status == 422 && text.contains(says), "{case}: {text}");
        } else {
            assert_eq!(status, 202, "{case}: {text}");
            let cent = Money::from_micros(10_000).expect("a cap");
            assert_eq!(hive.read().1, Left::Within(cent), "{case}");
        }
    }
}

/// The folder of a run above holds no file, and takes longer each time than a launch waits. Each launch below it
/// reads it anew, so each is asked for again, and reads of which project it is and what goes at once. No file names
/// that project, so the words have its id.
#[test]
fn a_launch_below_a_run_whose_folder_is_slow_to_answer_reads_what_helps() {
    for is_held in [false, true] {
        let case = format!("{is_held}: {RULES}");
        let home = Homely::new("launch-below-slow");
        if is_held {
            home.limits("[limits]\nbudget_per_day_usd = 1000\n");
        }
        let mut hive = Hive::over(home, Some(Level::Enforce));
        let root = hive.played.home.home.folder().to_owned();
        for name in ["till", "attic"] {
            std::fs::create_dir_all(root.join(name)).expect("a folder of a test");
        }
        hive.starts_over_checkouts();
        let above = hive.meets("s2", &root.join("till"));
        let reads = hive.reads_of(&above);
        let below = hive.starts_below(55, &above);
        let mut slow = hive.reads_slowly(Some(below), "till");
        for n in 1..3 {
            if n > 1 {
                slow.begins(hive.reading(Some(below)));
            }
            let (status, text) = hive.sends(n, Some(below), Some(slow.so_far.taken()));
            assert_eq!(status, 422, "{case}: {text}");
            for says in [READS, &reads, "You can launch this into a run of its own."] {
                assert!(text.contains(says), "{n}: {says}: {case}: {text}");
            }
            assert!(!hive.names_a_folder(&text), "{n}: {case}: {text}");
            slow.ends();
        }
        drop(slow);
        let (status, text) = hive.sends(3, None, None);
        assert_eq!(status, 202, "in a run of its own: {case}: {text}");
        // The folder of a run beside it is read once, and a budget waits for it in each run.
        let beside = hive.meets("s4", &root.join("attic"));
        let reads = hive.reads_of(&beside);
        let mut slow = hive.reads_slowly(Some(below), "attic");
        let (_, text) = hive.sends(4, Some(below), Some(slow.so_far.taken()));
        let helps = text.contains("You can launch this into a run of its own.");
        assert!(
            text.contains(&reads) && !hive.names_a_folder(&text) && helps != is_held,
            "{case}: {text}"
        );
        slow.ends();
    }
}

/// The run above is of a project that the home gives, so no wait and no other look says more of it.
#[test]
fn a_launch_below_a_run_whose_project_a_file_gives_goes_each_time() {
    let home = Homely::new("launch-below-given");
    let text = world::declares(3, "name = \"till\"\n");
    home.writes("projects/till/project.toml", &text);
    let mut hive = Hive::over(home, Some(Level::Enforce));
    let till = hive.played.home.home.folder().join("till");
    std::fs::create_dir_all(&till).expect("a folder of a test");
    hive.starts_over_checkouts();
    let above = hive.meets("s2", &till);
    let below = hive.starts_below(55, &above);
    for n in 0..2 {
        let (status, text) = hive.launches(Some(below));
        assert_eq!(status, 202, "{n}: {RULES}: {text}");
        let (read, _) = hive.read();
        assert!(read.starts_with(UNHELD), "{n}: {RULES}: {read}");
    }
}

/// The folder of the run above holds a value of the vault, and a hook named it since the start, so it was read. It
/// holds no file. That the folder of another run is one that nobody knows changes nothing of that.
#[test]
fn a_folder_with_a_value_that_was_read_refuses_a_launch_below_it_beside_one_that_nobody_knows() {
    use crate::sanitizer::tests::{HANDLE, guarding};
    for is_beside in [false, true] {
        let case = format!("{is_beside}: {RULES}");
        let mut hive = Hive::over(Homely::new("launch-known-value"), Some(Level::Enforce));
        let (sanitizer, told, _) = guarding();
        told.guards(&[
            (HANDLE, "planted-value-02"),
            ("vault:acme/attic", "planted-value-03"),
        ]);
        sanitizer.ready();
        hive.played.hubbed.hub.guard = Some(sanitizer);
        let root = hive.played.home.home.folder().to_owned();
        let [till, attic] =
            ["planted-value-02/till", "planted-value-03/attic"].map(|at| root.join(at));
        for folder in [&till, &attic] {
            std::fs::create_dir_all(folder).expect("a folder of a test");
        }
        hive.starts_over_checkouts();
        let above = hive.meets("s2", &till);
        let below = hive.starts_below(55, &above);
        if is_beside {
            hive.meets("s4", &attic);
        }
        let hub = &mut hive.played.hubbed.hub;
        let node = hub.installation.node;
        hub.says = Says::new(&hub.diagnostics, node, &hub.clock, &hub.entropy);
        hive.starts_over_checkouts();
        let (status, text) = hive.launches(Some(below));
        assert_eq!(status, 202, "nobody knows that one yet: {case}: {text}");
        hive.played.session = "s2";
        hive.played.posts(json!({
            "hook_event_name": "PreToolUse",
            "prompt_id": "p2",
            "cwd": till,
            "tool_name": "Bash",
            "tool_use_id": "toolu_9",
            "tool_input": { "command": "ls" },
        }));
        hive.played.session = "s1";
        let (status, text) = hive.launches(Some(below));
        assert_eq!(status, 422, "{case}: {text}");
        for says in [
            "of which Hive could read no file",
            "till, where it works, and above",
        ] {
            assert!(text.contains(says), "{says}: {case}: {text}");
        }
        assert!(!text.contains("planted-value-02"), "{case}: {text}");
    }
}

/// The folder of another run holds a value of the vault, and the daemon started again, so nobody knows where it is.
/// What was spent there may be missing in the budgets of a launch, and a run above it may have a cap that a file
/// there says. No wait mends either, so the launch goes and says so. The files of the other places are read all
/// the same, so a cap that one of them gives holds a launch.
#[test]
fn a_launch_beside_a_run_in_a_folder_that_nobody_knows_goes_and_so_does_one_below_it() {
    use crate::sanitizer::tests::{HANDLE, guarding};
    for level in [Level::Advise, Level::Enforce] {
        let home = Homely::new("launch-value");
        home.limits("[limits]\nbudget_per_day_usd = 1000\n");
        let mut hive = Hive::over(home, Some(level));
        let (sanitizer, told, _) = guarding();
        told.guards(&[(HANDLE, "planted-value-02")]);
        sanitizer.ready();
        hive.played.hubbed.hub.guard = Some(sanitizer);
        let till = hive.played.home.home.folder().join("planted-value-02/till");
        std::fs::create_dir_all(&till).expect("a folder of a test");
        hive.starts_over_checkouts();
        let above = hive.meets("s2", &till);
        let below = hive.starts_below(55, &above);
        let limits = "name = \"api\"\n[limits]\nbudget_per_run_usd = 0.01\n";
        let home = &hive.played.home;
        home.writes("api/.hive/project.toml", &world::declares(4, limits));
        let api = home.home.folder().join("api");
        let above = hive.meets("s3", &api);
        let below_api = hive.starts_below(56, &above);
        let hub = &mut hive.played.hubbed.hub;
        let node = hub.installation.node;
        hub.says = Says::new(&hub.diagnostics, node, &hub.clock, &hub.entropy);
        hive.starts_over_checkouts();

        let case = format!("{level:?}: {RULES}");
        let (status, text) = hive.launches(None);
        assert_eq!(status, 202, "{case}: {text}");
        let (read, left) = hive.read();
        let says = "in a folder whose path holds a value of the vault";
        assert!(read.contains(says), "{case}: {read}");
        assert!(matches!(left, Left::Within(_)), "{case}: {left:?}");
        let (status, text) = hive.launches(Some(below));
        assert_eq!(status, 202, "{case}: {text}");
        let (read, _) = hive.read();
        for says in [says, "where a run above this one works, so the launch"] {
            assert!(read.contains(says), "{case}: {says}: {read}");
        }
        assert!(!read.contains("planted-value-02"), "{case}: {read}");
        if level == Level::Advise {
            continue;
        }
        hive.starts_over_checkouts();
        let (status, text) = hive.launches(Some(below_api));
        let says = "the budget of the run leaves too little for it";
        assert!(status == 422 && text.contains(says), "{case}: {text}");
    }
}

/// The words with a launch name the file of a budget, whose path may hold a value of the vault.
#[test]
fn what_a_launch_is_not_held_to_and_what_nobody_knows_of_its_budget_hold_no_value() {
    use crate::sanitizer::tests::{HANDLE, guarding};
    let home = Homely::new("planted-value-02");
    home.limits("[limits]\nbudget_per_day_usd = 1000\n");
    let mut hive = Hive::over(home, Some(Level::Advise));
    let (sanitizer, told, _) = guarding();
    told.guards(&[(HANDLE, "planted-value-02")]);
    sanitizer.ready();
    hive.played.hubbed.hub.guard = Some(sanitizer);
    let looks = || {
        json!({
            "hook_event_name": "PreToolUse",
            "prompt_id": "p1",
            "tool_name": "Bash",
            "tool_use_id": "toolu_0",
            "tool_input": { "command": "ls" },
        })
    };
    hive.played.posts(looks());
    hive.played.said.taken();
    let (status, text) = hive.launches(None);
    assert_eq!(status, 202, "{RULES}: {text}");
    let (read, left) = hive.read();
    assert!(matches!(left, Left::Within(_)), "{left:?}: {RULES}");
    // A request that names no tokens, on a condition that no price knows.
    hive.played.requested_but(Some("w1"), (None, 1), |request| {
        request["billing"]["conditions"] = json!([{ "name": "speed", "setting": "strange" }]);
        request["tokens"] = json!({ "input": 0, "output": 0, "cache_read": 0, "cache_write": [] });
    });
    hive.played.posts(looks());
    let said = hive.played.said.taken();
    let (status, text) = hive.launches(None);
    assert_eq!(status, 202, "{RULES}: {text}");
    let (again, left) = hive.read();
    let Left::Unknown(why) = left else {
        panic!("{left:?}: {RULES}");
    };
    let helps = "You can take that budget away, or launch this again the next day.";
    assert!(why.contains(helps), "{why}: {RULES}");
    for text in [read, said, again, why] {
        let is_masked = text.contains(HANDLE) && !text.contains("planted-value-02");
        assert!(is_masked, "{text}: {RULES}");
    }
    // While the vault cannot be asked, fixed words stand there.
    told.closes(Some("locked"));
    told.guards(&[(HANDLE, "planted-value-02")]);
    let guard = hive.played.hubbed.hub.guard.as_ref();
    guard.expect("the hub has a sanitizer").ready();
    let (status, text) = hive.launches(None);
    assert_eq!(status, 202, "{RULES}: {text}");
    let (_, left) = hive.read();
    let Left::Unknown(why) = left else {
        panic!("{left:?}: {RULES}");
    };
    let is_fixed = why.starts_with(NOT_KNOWN) && why.contains("hive secrets check");
    let is_named = why.contains(HANDLE) || why.contains("planted-value-02");
    assert!(is_fixed && !is_named, "{why}: {RULES}");
}

/// Nobody can say whether a value stands in the words with a launch while the vault cannot be asked. So the person
/// reads fixed words, which say the kind of the reason and what helps. What becomes of the launch stays.
#[test]
fn the_words_with_a_launch_name_nothing_of_it_while_the_vault_cannot_be_asked() {
    use crate::sanitizer::tests::{HANDLE, guarding};
    let helps = "The command hive secrets check says why the vault does not answer";
    let value = "planted-value-02";
    // Whether the vault is open, each time that it is asked: closed from the first on, or its values were known.
    for opens in [&[][..], &[true], &[false], &[true, false]] {
        let is_closed = opens.last() == Some(&false);
        let over = |level: Level, limits: &str| {
            let home = Homely::new(value);
            home.limits(limits);
            let mut hive = Hive::over(home, Some(level));
            if !opens.is_empty() {
                let (sanitizer, told, _) = guarding();
                for is_open in opens {
                    told.closes((!is_open).then_some("locked"));
                    told.guards(&[(HANDLE, value)]);
                    sanitizer.ready();
                }
                hive.played.hubbed.hub.guard = Some(sanitizer);
            }
            hive
        };
        let is_fixed = |text: &str, kind: &str| {
            let case = format!("{opens:?}: {RULES}: {text}");
            let is_said = text.contains(kind) && text.contains(helps);
            assert_eq!(is_said, is_closed, "{case}");
            let is_named = ["shop", value, HANDLE]
                .iter()
                .any(|name| text.contains(name));
            assert!(!(is_closed && is_named), "{case}");
        };
        let logged = |hive: &Hive| {
            let events = serde_json::to_string(&hive.played.events()).expect("events write");
            let said = hive.played.said.taken();
            if !opens.is_empty() {
                assert!(!said.contains(value), "{opens:?}: {RULES}: {said}");
            }
            let of_launch =
                events.contains("placement.decided") || events.contains("budget.refused");
            assert!(
                of_launch && !events.contains(value),
                "{opens:?}: {RULES}: {events}"
            );
        };

        // A budget whose file has a path that holds the value.
        let mut hive = over(Level::Enforce, "[limits]\nbudget_per_day_usd = 0.01\n");
        let (status, text) = hive.launches(None);
        assert_eq!(status, 422, "{opens:?}: {RULES}: {text}");
        is_fixed(&text, Kind::Budget.says());
        logged(&hive);

        // One that goes, held by such a budget.
        let mut hive = over(Level::Advise, "[limits]\nbudget_per_day_usd = 1000\n");
        let (status, text) = hive.launches(None);
        assert_eq!(status, 202, "{opens:?}: {RULES}: {text}");
        is_fixed(&hive.read().0, NOT_HELD);
        logged(&hive);

        // The folders of its project hold the value.
        let mut hive = over(Level::Enforce, "");
        elsewhere(
            &mut hive,
            vec!["/work/shop", "/work/planted-value-02"],
            false,
        );
        let (status, text) = hive.launches(None);
        assert_eq!(status, 422, "{opens:?}: {RULES}: {text}");
        is_fixed(&text, Kind::Folder.says());
    }
}

/// A session continues another one, whose run takes in the one that Hive opened around it. A launch that names the
/// run that is no more joins the one that took it in, and that one's budget holds it.
#[test]
fn a_launch_into_a_run_that_another_one_took_in_is_held_by_the_budgets_of_that_one() {
    let mut hive = Hive::over(Homely::new("launch-took-in"), Some(Level::Enforce));
    let shop = Path::new("/work/shop");
    // The hook of a fork names no session that this one continues. Its transcript does, and that one began before.
    let first = hive.meets("s2", shop);
    hive.waits_a_minute();
    let second = hive.meets_by("fork", "s3", shop);
    let runs = [&first, &second].map(|one| one.run.expect("a session has a run"));
    assert_ne!(runs[0], runs[1], "{RULES}");
    let person = PersonId::new(at(0), [7; RANDOM_BYTES]);
    let set = budget::Set {
        budget: BudgetPlace::Run {},
        cap: Some(Money::from_micros(1).expect("a cap")),
        unit: BudgetUnit::Money,
    };
    hive.keeps_of(201, runs[0], Actor::Person { person }, set.into());
    let (status, text) = hive.launches(Some(runs[1]));
    assert_eq!(status, 202, "a run of its own: {RULES}: {text}");
    hive.continues(second, "s2");
    let (status, text) = hive.launches(Some(runs[1]));
    let says = "the budget of the run leaves too little for it";
    assert!(status == 422 && text.contains(says), "{RULES}: {text}");
}

/// What is held for a launch counts in the budget of the run that took in the one of the launch since, as what its
/// session spends does.
#[test]
fn what_is_held_for_a_launch_follows_its_run_into_the_one_that_took_it_in() {
    for into_the_first in [false, true] {
        let case = format!("{into_the_first}: {RULES}");
        let mut hive = Hive::over(Homely::new("launch-held-took-in"), Some(Level::Enforce));
        let shop = Path::new("/work/shop");
        let first = hive.meets("s2", shop);
        hive.waits_a_minute();
        let second = hive.meets_by("fork", "s3", shop);
        let runs = [&first, &second].map(|one| one.run.expect("a session has a run"));
        let person = PersonId::new(at(0), [7; RANDOM_BYTES]);
        let set = budget::Set {
            budget: BudgetPlace::Run {},
            cap: Some(Money::from_micros(hive.played.home.price("sonnet") + 1).expect("a cap")),
            unit: BudgetUnit::Money,
        };
        hive.keeps_of(201, runs[0], Actor::Person { person }, set.into());
        let (status, text) = hive.launches(Some(runs[1]));
        assert_eq!(status, 202, "a run of its own: {case}: {text}");
        hive.continues(second, "s2");
        let into = runs[usize::from(!into_the_first)];
        let (status, text) = hive.launches(Some(into));
        assert!(
            status == 422 && text.contains(HELD),
            "{case}: {status} {text}"
        );
        assert_eq!(hive.held(), 1, "{case}");
    }
}

/// The daemon knows where the project of the launch stood, and its file names it elsewhere since.
#[test]
fn what_holds_a_launch_though_no_file_names_it_there_is_said() {
    let mut hive = Hive::over(for_one_session("launch-left"), Some(Level::Enforce));
    let says = "the limits of shop hold a launch whose project stood below";
    // This one is refused after it was placed.
    *lock(&hive.later) = Some("no program is here");
    let (status, text) = hive.launches(None);
    assert_eq!(status, 422, "{RULES}: {text}");
    let said = hive.played.said.taken();
    assert!(!said.contains(says), "{RULES}: {said}");
    *lock(&hive.later) = None;
    let apart = [(1, "shop"), (2, "web")].map(|(n, name)| world::project_of_tree(n, name, None));
    let world = World {
        projects: vec![(None, apart.to_vec())],
        accounts: Homely::accounts(),
        ..first_world()
    };
    let home = &hive.played.home;
    let below = home.home.folder().join("projects/shop/web");
    std::fs::remove_dir_all(below).expect("a folder of a test goes");
    home.writes("projects/web/project.toml", &world::declares(2, ""));
    let ground = Ground {
        registry: Mutex::new(home.registry()),
        home: home.home.folder().to_owned(),
        asked: Arc::clone(&hive.played.asked),
        worktree: None,
    };
    let prices = home.prices();
    let hub = &mut hive.played.hubbed.hub;
    hub.define(world, Some(prices));
    let placing = hub.placing.as_mut().expect("the hub places workers");
    placing.grounds = Arc::new(ground);
    let (status, text) = hive.launches(None);
    assert_eq!(status, 202, "{RULES}: {text}");
    let said = hive.played.said.taken();
    assert!(said.contains(says), "{RULES}: {said}");
}

/// The place of another run is on a disk that does not answer. Each launch that a budget holds waits for it, and
/// reads of which project it is.
#[test]
fn a_launch_that_waits_for_a_place_that_does_not_answer_names_its_project() {
    let mut hive = Hive::over(for_one("launch-hangs"), Some(Level::Enforce));
    let (began, begins) = mpsc::channel();
    let (go, goes) = mpsc::channel();
    let halts = Halts {
        ground: Ground {
            registry: Mutex::new(hive.played.home.registry()),
            home: hive.played.home.home.folder().to_owned(),
            asked: Arc::clone(&hive.played.asked),
            worktree: None,
        },
        began: Mutex::new(began),
        goes: Mutex::new(goes),
    };
    let desk = Arc::clone(&hive.played.desk);
    let hub = &mut hive.played.hubbed.hub;
    hub.place_workers(desk, Arc::new(halts));
    hive.played.session = "s2";
    hive.played.posts(json!({
        "hook_event_name": "SessionStart",
        "cwd": OTHER,
        "source": "startup",
        "model": model("opus").as_str(),
    }));
    let so_far = SoFar::default();
    let (first, told) = (hive.reading(None), so_far.clone());
    let learner = std::thread::spawn(move || first.read(&told));
    begins
        .recv_timeout(WITHIN)
        .expect("the place of s2 is read");
    // The time of the first is over, and the second finds the first at it.
    for (n, laid) in [(1, so_far.taken()), (2, hive.reads())] {
        let (status, text) = hive.sends(n, None, Some(laid));
        let is_named = text.contains("It now reads a folder of the project ");
        assert!(status == 422 && is_named, "{n}: {RULES}: {status} {text}");
        assert!(!text.contains(OTHER), "{n}: no folder: {RULES}: {text}");
    }
    go.send(()).expect("the reading waits");
    learner.join().expect("it ends");
    let (status, text) = hive.sends(3, None, None);
    assert_eq!(status, 202, "{RULES}: {text}");
}

/// The files were read in shadow, which asks for no other place, and the router enforces by the time of the job.
#[test]
fn a_launch_whose_files_were_read_in_shadow_waits_where_a_budget_holds_it_by_then() {
    for (home, is_held) in [
        (Homely::new("launch-switched"), false),
        (for_one("launch-switched-held"), true),
    ] {
        let mut hive = Hive::over(home, None);
        let laid = hive.reads();
        hive.played.lists(Some(Level::Enforce));
        let (status, text) = hive.sends(1, None, Some(laid));
        let waits = text.contains("still reads where each run works");
        assert_eq!(
            (status == 422, waits),
            (is_held, is_held),
            "{RULES}: {text}"
        );
        // Asked again, the places are read.
        let (status, text) = hive.sends(2, None, None);
        assert_eq!(status, 202, "{RULES}: {text}");
    }
}

#[test]
fn a_launch_waits_where_its_project_has_not_the_place_that_the_home_keeps_of_it() {
    let mut hive = Hive::over(for_one_session("launch-moved"), Some(Level::Enforce));
    elsewhere(&mut hive, vec!["/work/shop"], true);
    let (status, text) = hive.launches(None);
    assert!(
        status == 422 && text.contains("has other projects above it than it had"),
        "{RULES}: {status} {text}"
    );
    assert_eq!((hive.held(), hive.launched()), (0, Vec::new()), "{RULES}");
}

/// The daemon starts again, and the home keeps that the project stood below another one than its file says now. Its
/// launches wait for the person, and so does a worker of its session. While the file that keeps the places cannot be
/// read nobody knows where the project stood, and both wait as well.
#[test]
fn a_launch_and_a_worker_wait_for_the_place_that_the_home_keeps_over_a_restart() {
    let mut hive = Hive::over(Homely::new("launch-kept"), Some(Level::Enforce));
    let till = hive.played.home.home.folder().join("till");
    std::fs::create_dir(&till).expect("a folder of the test");
    let listed = format!("[[workspace]]\npath = '{}'\n", till.display());
    let file = "projects/shop/till/project.toml";
    hive.played.home.writes(file, &declares(3, &listed));
    hive.starts_again();
    hive.meets("s2", &till);
    hive.played
        .hubbed
        .hub
        .launched_by(Launched::with("s2", VERSION));
    hive.names = json!({ "project": project_id(3) });
    let kept = crate::daemon::defined::CHECKOUTS_FILE;
    let asks = |hive: &mut Hive, call: &str, says: Option<&str>| {
        hive.starts_again();
        let (status, text) = hive.launches(None);
        let given = (status == 422, says.is_none_or(|says| text.contains(says)));
        assert_eq!(given, (says.is_some(), true), "{RULES}: {status} {text}");
        hive.played.session = "s2";
        let worker = hive.played.spawns(call);
        hive.played.session = "s1";
        let refused = worker["permissionDecision"] == json!("deny");
        let text = worker.to_string();
        let given = (refused, says.is_none_or(|says| text.contains(says)));
        assert_eq!(given, (says.is_some(), true), "{RULES}: {text}");
    };
    let moved = "has other projects above it than it had";
    for (call, above, says) in [("t1", vec![1], None), ("t2", vec![2, 1], Some(moved))] {
        let above: Vec<_> = above.into_iter().map(project_id).collect();
        let stood = json!({ "project": project_id(3), "path": "shop/till", "above": above });
        let text = json!({ "version": 1, "checkouts": [], "projects": [stood] });
        hive.played.home.writes(kept, &text.to_string());
        asks(&mut hive, call, says);
    }
    let holds = held(&hive.played.home.home.folder().join(kept));
    asks(
        &mut hive,
        "t3",
        Some("which keeps where the projects stood"),
    );
    drop(holds);
}

#[test]
fn what_is_held_for_a_launch_is_given_back_where_its_job_refuses_it() {
    let mut hive = Hive::over(for_one_session("launch-back"), Some(Level::Enforce));
    *lock(&hive.later) = Some("no program is here");
    let (status, text) = hive.launches(None);
    assert!(
        status == 422 && text.contains("no program"),
        "{status} {text}"
    );
    assert_eq!((hive.held(), hive.launched()), (0, Vec::new()), "{RULES}");
    *lock(&hive.later) = None;
    hive.played.appends_fail.store(1, Ordering::SeqCst);
    let (status, text) = hive.launches(None);
    assert!(status >= 500, "{RULES}: {status} {text}");
    assert_eq!((hive.held(), hive.launched()), (1, Vec::new()), "{RULES}");
    // Nothing was done, so the same command runs. Once more, and it is answered as before.
    for _ in 0..2 {
        let (status, text) = hive.sends(hive.commands, None, None);
        assert_eq!(status, 202, "{RULES}: {text}");
        assert_eq!((hive.held(), hive.launched().len()), (1, 1), "{RULES}");
    }
}

/// The person turns steer off once the job of a launch has its place and before its record goes to the log. Nothing is
/// left of it: no event, no price on the desk, and the file of the commands says that nothing was done, so the same
/// command goes once steer is on again.
#[test]
fn a_launch_that_a_turn_off_stops_right_before_its_record_leaves_nothing() {
    let mut hive = Hive::over(for_one_session("launch-off"), Some(Level::Enforce));
    // The commands of a test are made at the first hour of its world.
    for _ in 0..61 {
        hive.waits_a_minute();
    }
    let (home, now) = (hive.played.home.home.folder(), hive.played.clock.now());
    let (once, _) = Once::open(home, now, || Acted::Never);
    hive.played.hubbed.hub.once = Some(Arc::new(once));
    let before = hive.played.events().len();
    hive.turns_off_in_the_job();
    let (status, text) = hive.launches(None);
    let is_said = status == 422 && text.contains("Steer was turned off");
    assert!(is_said, "{RULES}: {status} {text}");
    assert!(
        lock(&hive.turns).is_none(),
        "the premise: the job had its place"
    );
    assert!(lock(&hive.steps).is_empty(), "the job recorded a launch");
    assert_eq!((hive.held(), hive.launched()), (0, Vec::new()), "{RULES}");
    assert_eq!(hive.played.events().len(), before, "{RULES}");
    hive.played.hubbed.hub.steers();
    let (status, text) = hive.sends(hive.commands, None, None);
    assert_eq!(status, 202, "{RULES}: {text}");
    assert_eq!((hive.held(), hive.launched().len()), (1, 1), "{RULES}");
}

/// The file of the commands (`once.rs`) says of a launch that was not appended that nothing was done, so the same
/// command runs, and holds its price once. Of one whose job a killed daemon cut off it says that it began and no
/// more. That one is placed by no second command of its id, and nothing is held for it.
#[test]
fn a_launch_that_began_is_placed_again_only_where_nothing_was_done() {
    for is_known in [true, false] {
        let mut hive = Hive::over(for_one_session("launch-once"), Some(Level::Enforce));
        // The commands of a test are made at the first hour of its world.
        for _ in 0..61 {
            hive.waits_a_minute();
        }
        let (home, now) = (hive.played.home.home.folder(), hive.played.clock.now());
        let (once, said) = Once::open(home, now, || Acted::Never);
        assert_eq!(said, None, "{RULES}");
        if is_known {
            hive.played.appends_fail.store(1, Ordering::SeqCst);
        } else {
            let (id, body) = hive.asks(1, None);
            let id = command_id(&id.to_string()).expect("the id of a command");
            let sent = Sent::of(LAUNCHES.1, body.as_bytes());
            let began = once.begins(id, &sent, now, [7; RANDOM_BYTES]);
            began.expect("the file takes the beginning");
        }
        hive.played.hubbed.hub.once = Some(Arc::new(once));
        let (status, text) = hive.launches(None);
        assert!(status >= 500, "{is_known}: {RULES}: {status} {text}");
        assert_eq!(text.contains(once::UNSAID), !is_known, "{RULES}: {text}");
        let held = usize::from(is_known);
        assert_eq!(
            (hive.held(), hive.launched()),
            (held, Vec::new()),
            "{RULES}"
        );
        for _ in 0..2 {
            let (status, text) = hive.sends(1, None, None);
            assert_eq!(status == 202, is_known, "{RULES}: {status} {text}");
            assert_eq!(text.contains(once::UNSAID), !is_known, "{RULES}: {text}");
            let stands = (hive.held(), hive.launched().len());
            assert_eq!(stands, (held, held), "{is_known}: {RULES}");
        }
        // Another command takes the money where the first one holds none.
        let (status, text) = hive.launches(None);
        assert_eq!(status == 202, !is_known, "{RULES}: {status} {text}");
        assert_eq!(text.contains(HELD), is_known, "{RULES}: {text}");
        let stands = (hive.held(), hive.launched().len());
        assert_eq!(stands, (1, 1), "{is_known}: {RULES}");
    }
}

/// A commit may end in an error once the log has what it wrote, and the session is started then.
#[test]
fn what_is_held_for_a_launch_that_was_not_kept_stays_while_the_log_has_it() {
    let mut whole = Hive::over(for_one_session("launch-whole"), Some(Level::Enforce));
    let before = whole.played.events().len();
    assert_eq!(whole.launches(None).0, 202, "{RULES}");
    let written = whole.played.events().split_off(before);
    for has_it in [true, false] {
        let case = format!("{has_it}: {RULES}");
        let mut hive = Hive::over(for_one_session("launch-unsure"), Some(Level::Enforce));
        hive.played.appends_fail.store(1, Ordering::SeqCst);
        let (status, text) = hive.launches(None);
        assert!(status >= 500, "{case}: {status} {text}");
        assert_eq!(hive.held(), 1, "nobody knows yet: {case}");
        for event in written.iter().filter(|_| has_it) {
            let event = serde_json::to_value(event).expect("an event writes");
            hive.played.keeps(&event);
        }
        let (status, text) = hive.launches(None);
        if has_it {
            let waits = status == 422 && text.contains(HELD);
            assert!(waits, "{case}: {status} {text}");
            assert_eq!(hive.launched(), [session_id(101)], "{case}");
        } else {
            assert_eq!(status, 202, "{case}: {text}");
            assert_eq!(hive.launched(), [session_id(102)], "{case}");
        }
        assert_eq!(hive.held(), 1, "{case}");
    }
}

#[test]
fn a_launch_whose_files_were_not_read_or_whose_project_has_no_folder_is_refused_at_every_level() {
    for level in [None, Some(Level::Advise), Some(Level::Enforce)] {
        let mut hive = Hive::over(Homely::new("launch-late"), level);
        let nowhere = || {
            Laid::Nowhere(crate::enforce::launch::NoLaunch::saying(
                "no folder".to_owned(),
            ))
        };
        for (n, laid, says) in [
            (1, Laid::Late, "were not read in time"),
            (2, nowhere(), "no folder"),
        ] {
            let (status, text) = hive.sends(n, None, Some(laid));
            assert!(
                status == 422 && text.contains(says),
                "{level:?}: {RULES}: {text}"
            );
            assert_eq!((hive.held(), hive.launched()), (0, Vec::new()), "{RULES}");
        }
    }
}

/// The places of the other runs may be read while the person launches, and one of them may have no folder that
/// anybody knows, which no wait mends. Where no budget holds the launch, nothing of that matters.
#[test]
fn a_launch_waits_for_the_places_of_the_other_runs_where_a_budget_holds_it() {
    for level in [Level::Advise, Level::Enforce] {
        let case = format!("{level:?}: {RULES}");
        let mut hive = Hive::over(for_one("launch-reads-on"), Some(level));
        let hub = &hive.played.hubbed.hub;
        let placing = hub.placing.as_ref().expect("the hub places workers");
        let (grounds, here) = (Arc::clone(&placing.grounds), hub.installation.node);
        let laid = |late| {
            let place = grounds.folders(project_id(2), here).remove(0);
            let files = Said {
                stands: grounds.stands(Some(&place)),
                types: Types::default(),
                all: false,
                late,
                above: BTreeSet::new(),
                looked: None,
                tried: None,
            };
            Laid::Read {
                place: Some(place),
                files: Box::new(files),
            }
        };
        hive.played.said.taken();
        let lacks = "may lack what was spent there";
        let (status, text) = hive.sends(1, None, Some(laid(true)));
        let waits = text.contains("still reads where each run works");
        assert!(status == 422 && waits, "{case}: {status} {text}");
        assert_eq!((hive.held(), hive.launched()), (0, Vec::new()), "{case}");
        assert_eq!(hive.played.enforced(), Vec::<&str>::new(), "{case}");
        assert!(!hive.played.said.taken().contains(lacks), "{case}");
        let (status, text) = hive.sends(2, None, Some(laid(false)));
        assert_eq!(status, 202, "{case}: {text}");
        let said = hive.played.said.taken();
        assert!(said.contains(lacks), "{case}: {said}");
        let (read, left) = hive.read();
        assert!(read.contains(lacks), "{case}: {read}");
        let helps = "once a session works in that folder again";
        assert!(read.contains(helps), "{case}: {read}");
        assert!(matches!(left, Left::Within(_)), "{case}: {left:?}");
    }
    let mut hive = Hive::over(Homely::new("launch-no-budget"), Some(Level::Enforce));
    let hub = &hive.played.hubbed.hub;
    let grounds = Arc::clone(
        &hub.placing
            .as_ref()
            .expect("the hub places workers")
            .grounds,
    );
    let place = grounds
        .folders(project_id(2), hub.installation.node)
        .remove(0);
    let files = Box::new(Said {
        stands: grounds.stands(Some(&place)),
        types: Types::default(),
        all: false,
        late: true,
        above: BTreeSet::new(),
        looked: None,
        tried: None,
    });
    let place = Some(place);
    let (status, text) = hive.sends(1, None, Some(Laid::Read { place, files }));
    assert_eq!(status, 202, "{RULES}: {text}");
    let (read, left) = hive.read();
    let says = "No budget holds this session, so nothing stops what it spends.";
    assert_eq!((read.as_str(), left), (says, Left::Unheld), "{RULES}");
}

/// A launch asks the places of the other runs for its budgets alone.
#[test]
fn a_launch_that_no_budget_holds_has_no_other_place_read() {
    for (level, is_alone) in [
        (None, true),
        (Some(Level::Shadow), true),
        (Some(Level::Enforce), false),
    ] {
        let mut hive = Hive::over(Homely::new("launch-alone"), level);
        hive.played.session = "s2";
        hive.played.posts(json!({
            "hook_event_name": "SessionStart",
            "cwd": OTHER,
            "source": "startup",
            "model": model("opus").as_str(),
        }));
        let before = hive.played.asked.load(Ordering::SeqCst);
        let (status, text) = hive.launches(None);
        assert_eq!(status, 202, "{level:?}: {RULES}: {text}");
        let asked = hive.played.asked.load(Ordering::SeqCst) - before;
        assert_eq!(asked == 1, is_alone, "{level:?}: {asked}: {RULES}");
    }
}

/// While no account is listed nobody knows on which one a launch starts, so no budget of an account holds it. At
/// `enforce` it is refused where one stands, and at any other level it goes and says so.
#[test]
fn a_launch_that_no_budget_of_an_account_could_hold_is_refused_or_said() {
    let set = json!({
        "id": "01a24aff-0000-700e-80ff-000000000101",
        "at": "2030-01-01T07:01:00.000Z",
        "node": "01a24aff-0000-700e-80ff-0000000000fe",
        "source": "hive",
        "run": null, "agent": null, "session": null, "turn": null,
        "actor": { "kind": "person", "person": "01a24aff-0000-700e-80ff-0000000000ff" },
        "kind": "budget.set",
        "version": 1,
        "data": {
            "budget": {
                "kind": "account",
                "account": { "kind": "listed", "account": account_id(1) },
            },
            "cap": 0,
            "unit": "money",
        },
    });
    let mut hive = Hive::over(Homely::new("launch-account-set"), Some(Level::Enforce));
    hive.played.keeps(&set);
    let before = hive.played.events().len();
    let (status, text) = hive.launches(None);
    let says = text.contains("nobody knows on which account this session starts");
    assert!(status == 422 && says, "{RULES}: {status} {text}");
    let after = hive.played.events().len();
    assert_eq!((hive.held(), after), (0, before), "{RULES}");
    for (level, is_set, says) in [
        (Some(Level::Advise), true, true),
        (Some(Level::Shadow), true, true),
        (None, true, true),
        (Some(Level::Enforce), false, false),
    ] {
        let case = format!("{level:?}, {is_set}: {RULES}");
        let mut hive = Hive::over(Homely::new("launch-no-account"), level);
        if is_set {
            hive.played.keeps(&set);
        }
        hive.played.said.taken();
        let (status, text) = hive.launches(None);
        assert_eq!(status, 202, "{case}: {text}");
        let said = hive.played.said.taken();
        for text in [said, hive.read().0] {
            let is_said = text.contains("held to no budget of an account");
            assert_eq!(is_said, says, "{case}: {text}");
            // In shadow no other place is read, which is no word on where a run works.
            assert!(!text.contains("vault"), "{case}: {text}");
        }
    }
}

/// In shadow no budget is asked, so a launch that one holds is refused before anything of it is written.
#[test]
fn in_shadow_a_launch_that_a_budget_holds_is_refused_and_leaves_nothing() {
    let mut hive = Hive::over(for_one("launch-in-shadow"), None);
    let before = hive.played.events().len();
    let (status, text) = hive.launches(None);
    let says = text.contains("works in shadow") && text.contains("project.toml");
    assert!(status == 422 && says, "{RULES}: {status} {text}");
    let after = hive.played.events().len();
    assert_eq!((hive.held(), after), (0, before), "{RULES}");
    // With the two lines that the words name it goes.
    hive.played.lists(Some(Level::Enforce));
    let (status, text) = hive.launches(None);
    assert_eq!(status, 202, "{RULES}: {text}");
}

/// Where the daemon starts over a file of rules that it refuses, that file may set a level, and nobody knows
/// which. The list in force then holds each call of a worker for the person (`crate::rules::start`).
#[test]
fn a_launch_is_refused_while_the_file_of_rules_is_refused() {
    let mut hive = Hive::over(Homely::new("launch-no-rules"), Some(Level::Enforce));
    let unread = crate::rules::file::Unread::UnknownPoint("a-rule".parse().expect("a name"));
    let spawns = Arc::clone(&hive.played.desk) as Arc<dyn Spawns>;
    let home = hive.played.home.home.folder();
    let started = Rules::start_with(home, Err(unread), Arc::new(NoProfiles), false, spawns);
    let (rules, _) = started.expect("the asker of the test starts");
    hive.played.hubbed.hub.ruled_by(Arc::new(rules), WITHIN);
    let (status, text) = hive.launches(None);
    let says = text.contains("file of rules is refused") && text.contains("hive rules");
    assert!(status == 422 && says, "{RULES}: {status} {text}");
    assert_eq!((hive.held(), hive.launched()), (0, Vec::new()), "{RULES}");
    // Once the file reads again a launch is placed.
    hive.played.lists(Some(Level::Enforce));
    let (status, text) = hive.launches(None);
    assert_eq!(status, 202, "{RULES}: {text}");
}

/// Asking again gives no run that the log does not hold.
#[test]
fn a_launch_into_a_run_that_nobody_knows_is_refused_with_what_helps() {
    let mut hive = Hive::over(Homely::new("launch-no-run"), Some(Level::Enforce));
    let (status, text) = hive.launches(Some(run_id(77)));
    let says = text.contains("into another run") && !text.contains("some seconds");
    assert!(status == 422 && says, "{RULES}: {status} {text}");
}

#[test]
fn a_launch_runs_in_the_folder_and_on_the_tier_that_the_person_names() {
    let mut hive = Hive::over(Homely::new("launch-named"), Some(Level::Enforce));
    let here = hive.played.hubbed.hub.installation.node;
    let folder = |name: &str| hive_core::id::WorkspaceId::derived(here, name);
    hive.names = json!({ "workspace": folder("/work/other") });
    let (status, text) = hive.launches(None);
    assert!(
        status == 422 && text.contains("declares the folder of this launch"),
        "{RULES}: {status} {text}"
    );
    let shop = folder("/work/shop");
    hive.names = json!({ "workspace": shop, "tier": "fast" });
    let (status, text) = hive.launches(None);
    assert_eq!(status, 202, "{RULES}: {text}");
    let events = hive.played.events();
    let decided = events.iter().find_map(|event| match &event.data {
        Data::PlacementDecided(decided) => Some(&decided.placement),
        _ => None,
    });
    let decided = decided.expect("a decision");
    assert_eq!((decided.tier, decided.workspace), (Tier::Fast, shop));
    let by_the_person = matches!(decided.reason.tier, TierSource::Person { .. });
    assert!(by_the_person, "{:?}: {RULES}", decided.reason);
}

#[test]
fn the_files_are_read_for_a_launch_that_the_door_lets_in_and_for_no_other_request() {
    let hive = Hive::over(Homely::new("launch-reads"), None);
    let hub = &hive.played.hubbed.hub;
    let token = hive.played.hubbed.token.clone();
    let host = format!("127.0.0.1:{PORT}");
    let (method, path, _) = LAUNCHES;
    let body = json!({ "project": project_id(2), "run": null, "role": null, "brief": "go" });
    let body = body.to_string();
    let prompt = format!("{path}/{}/prompt", session_id(31));
    for (method, path, token, body, reads) in [
        (method, path, token.as_str(), body.as_str(), true),
        ("GET", path, token.as_str(), body.as_str(), false),
        (
            method,
            prompt.as_str(),
            token.as_str(),
            body.as_str(),
            false,
        ),
        (method, path, "Bearer of-nobody", body.as_str(), false),
        (method, path, token.as_str(), "{}", false),
    ] {
        let headers = [("Host", host.as_str()), ("Authorization", token)];
        let asked = hive_api::contract::door::Asked {
            method,
            path,
            headers: &headers,
        };
        let ahead = hub.reads_launch(&asked, body.as_bytes());
        assert_eq!(ahead.is_some(), reads, "{method} {path} {body}: {RULES}");
    }
    assert!(
        hive_api::contract::launch::COMMANDS.contains(&LAUNCHES.2),
        "the route is one of the commands of a session"
    );
}

/// A part of the daemon that launches is held to what holds the person (`served.rs`, A part that decides): its job is
/// placed by what was read for it, and is refused where nothing was. Where steer went off before the job, nothing of it
/// runs, and what a refused one held is given back, also where steer went off while it ran.
#[test]
fn a_part_launches_by_what_was_read_before_its_job() {
    let mut hive = Hive::over(Homely::new("launch-by-a-part"), Some(Level::Enforce));
    let person = PersonId::new(at(0), [7; RANDOM_BYTES]);
    let body = hive_api::contract::launch::LaunchBody::new(project_id(2), "go".to_owned());
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Off {
        Never,
        Before,
        Within,
    }
    let mut decides = |n: u8, is_read: bool, later: Option<&'static str>, off: Off| {
        let hub = &mut hive.played.hubbed.hub;
        let laid = is_read.then(|| {
            let ahead = hub.reads_for_launch(&body).expect("the hub has a router");
            read_here(ahead)
        });
        let asked = ToPlace {
            project: project_id(2),
            role: None,
            tier: None,
            node: hub.installation.node,
            run: run_id(100 + n),
            opens: true,
            cap: None,
            knows: None,
            agent: agent_id(100 + n),
            session: session_id(100 + n),
        };
        let ran = Arc::new(AtomicUsize::new(0));
        let runs = Arc::clone(&ran);
        hub.withdrawn = Withdrawn::default();
        let steer = hub.withdrawn.clone();
        let job = move |deciding: &mut dyn Deciding| {
            runs.fetch_add(1, Ordering::SeqCst);
            assert!(deciding.looked().is_none(), "nothing was read before");
            if let Some(laid) = laid {
                deciding.goes_by(laid);
            }
            let became = deciding.places(&asked)?;
            if off == Off::Within {
                steer.says();
            }
            written(deciding, became, (&asked, &Actor::Person { person }), later)
        };
        if off == Off::Before {
            hub.withdrawn.says();
        }
        hub.shadow_due = false;
        let waiting = hub.decide(Box::new(job));
        let waiting = waiting.unwrap_or_else(|_| panic!("the writer takes the job"));
        let decided = hub.decided(waiting.kept_now());
        let words = match decided.unwrap_or_else(|_| panic!("the job is kept")) {
            Done::Recorded { .. } => None,
            Done::Refused(answer) => Some(String::from_utf8(answer.body).expect("a text")),
        };
        (words, ran.load(Ordering::SeqCst), hive.held())
    };
    let (words, ran, held) = decides(1, false, None, Off::Never);
    let words = words.expect("nothing was read for it");
    assert!(words.contains("were not read in time"), "{RULES}: {words}");
    assert_eq!((ran, held), (1, 0), "{RULES}");
    for (n, off, runs) in [(2, Off::Before, 0), (5, Off::Within, 1)] {
        let (words, ran, held) = decides(n, true, None, off);
        let words = words.expect("steer is off");
        assert!(words.contains("Steer was turned off"), "{RULES}: {words}");
        assert_eq!((ran, held), (runs, 0), "{RULES}");
    }
    let (words, _, held) = decides(3, true, Some("no profile"), Off::Never);
    assert!(words.is_some_and(|words| words.contains("no profile")));
    assert_eq!(held, 0, "what it held is given back: {RULES}");
    assert_eq!(decides(4, true, None, Off::Never), (None, 1, 1), "{RULES}");
    assert!(
        hive.played.hubbed.hub.shadow_due,
        "a pass decides it: {RULES}"
    );
    assert_eq!(hive.launched(), [session_id(104)], "{RULES}");
}

/// A job starts one session. What is held for the first would be let go by the second, of whose start the log has
/// nothing yet, so once the job has a place the other one is refused. One that was refused took none.
#[test]
fn a_job_that_has_a_place_gets_no_other() {
    let person = PersonId::new(at(0), [7; RANDOM_BYTES]);
    let body = hive_api::contract::launch::LaunchBody::new(project_id(2), "go".to_owned());
    for is_refused_first in [false, true] {
        let mut hive = Hive::over(Homely::new("launch-once"), Some(Level::Enforce));
        let hub = &mut hive.played.hubbed.hub;
        let laid = read_here(hub.reads_for_launch(&body).expect("the hub has a router"));
        let asked = |n: u8, opens: bool| ToPlace {
            project: project_id(2),
            role: None,
            tier: None,
            node: hub.installation.node,
            run: run_id(100 + n),
            opens,
            cap: None,
            knows: None,
            agent: agent_id(100 + n),
            session: session_id(100 + n),
        };
        // The log holds no start of the run that the last one joins.
        let (one, two, joins) = (asked(1, true), asked(2, true), asked(3, false));
        let job = move |deciding: &mut dyn Deciding| {
            deciding.goes_by(laid);
            if is_refused_first {
                assert!(deciding.places(&joins)?.placed.is_err(), "the premise");
            }
            let became = deciding.places(&one)?;
            for again in [&two, &one] {
                let second = deciding.places(again)?;
                let words = second.placed.err().map(|no| no.words);
                assert!(
                    words.is_some_and(|words| words.contains("one session with one command")),
                    "{RULES}"
                );
                assert!(second.events.is_empty(), "{RULES}");
            }
            written(deciding, became, (&one, &Actor::Person { person }), None)
        };
        let waiting = hub.decide(Box::new(job));
        let waiting = waiting.unwrap_or_else(|_| panic!("the writer takes the job"));
        let decided = hub.decided(waiting.kept_now());
        assert!(matches!(decided, Ok(Done::Recorded { .. })), "{RULES}");
        assert_eq!((hive.held(), hive.launched().len()), (1, 1), "{RULES}");
    }
}

/// What looks at the folder of a launch is asked before its job, with the tier that the person named, and the job
/// reads what it found. Where nobody was given who looks, the job reads nothing.
#[test]
fn what_was_looked_at_before_a_launch_is_read_by_its_job() {
    struct Found;
    impl Looks for Found {
        fn looks(
            &self,
            workspace: WorkspaceId,
            tier: Option<Tier>,
            _: Option<OtherFiles>,
        ) -> Looked {
            let why = tier.map(|tier| format!("{tier:?}"));
            let on = std::collections::BTreeMap::from([("profile".into(), why)]);
            Looked {
                on,
                ..Looked::nothing_in(workspace)
            }
        }

        fn is_of_now(&self, _: &Looked) -> bool {
            true
        }
    }
    for level in [None, Some(Level::Enforce)] {
        let mut hive = Hive::over(Homely::new("launch-looked"), level);
        assert_eq!(hive.launches(None).0, 202);
        assert_eq!(*lock(&hive.looked), None, "nobody looks");
        hive.played.hubbed.hub.looked_at_by(Arc::new(Found));
        hive.names = json!({ "tier": Tier::Deep });
        assert_eq!(hive.launches(None).0, 202);
        let looked = lock(&hive.looked).take().expect("somebody looked");
        assert_eq!(looked.on[Path::new("profile")].as_deref(), Some("Deep"));
        let Laid::Read { place, .. } = hive.reads() else {
            panic!("the files of the project read");
        };
        let place = place.expect("the folder of the project");
        assert_eq!(looked.workspace, place.workspace);
    }
}

/// What a look before a launch notes: the folders that the files name for the project 3.
struct Notes {
    grounds: Arc<dyn Grounds>,
    here: NodeId,
    times: AtomicUsize,
}

impl Notes {
    fn named(&self) -> Vec<(ProjectId, Folder)> {
        let folders = self.grounds.folders(project_id(3), self.here).into_iter();
        folders.map(|one| (project_id(3), one.folder)).collect()
    }
}

impl Looks for Notes {
    fn looks(&self, workspace: WorkspaceId, _: Option<Tier>, _: Option<OtherFiles>) -> Looked {
        self.times.fetch_add(1, Ordering::SeqCst);
        Looked {
            named: self.named(),
            ..Looked::nothing_in(workspace)
        }
    }

    fn is_of_now(&self, looked: &Looked) -> bool {
        looked.named == self.named()
    }
}

/// A session ran in another checkout, which the daemon has not read since its start. The look before a launch comes first, and
/// then that checkout is read for the budgets. Where it holds a project file, that names folders of which the look did not know,
/// so the look is made once more, and the job does not refuse the launch for what was read for it.
#[test]
fn a_launch_is_looked_at_once_more_where_another_checkout_was_read_for_it() {
    for names in [false, true] {
        let mut hive = Hive::over(Homely::new("launch-looks-again"), Some(Level::Enforce));
        let home = hive.played.home.home.folder();
        let (till, shop) = (home.join("till"), home.join("looked-shop"));
        for folder in [&till.join("part"), &shop] {
            std::fs::create_dir_all(folder).expect("a folder of a test");
        }
        let declared = format!("[[workspace]]\npath = '{}'\n", shop.display());
        let file = "projects/shop/web/project.toml";
        hive.played.home.writes(file, &declares(2, &declared));
        hive.meets("s2", &till);
        if names {
            let part = till.join("part");
            let declared = format!(
                "name = \"till\"\n[[workspace]]\npath = '{}'\n",
                part.display()
            );
            let home = &hive.played.home;
            home.writes("till/.hive/project.toml", &world::declares(3, &declared));
        }
        let notes = Arc::new(Notes {
            grounds: hive.starts_over_files(),
            here: hive.played.hubbed.hub.installation.node,
            times: AtomicUsize::new(0),
        });
        assert!(notes.named().is_empty(), "the premise: {RULES}");
        (hive.played.hubbed.hub).looked_at_by(Arc::clone(&notes) as _);
        let Laid::Read { files, .. } = hive.reads() else {
            panic!("the files of the project read");
        };
        assert_eq!(!notes.named().is_empty(), names, "the premise: {RULES}");
        let looked = files.looked.expect("somebody looked");
        assert!(notes.is_of_now(&looked), "{names}: {RULES}");
        let times = notes.times.load(Ordering::SeqCst);
        assert_eq!(times, 1 + usize::from(names), "{names}: {RULES}");
    }
}

/// The refusal comes before every other, at every level, and the log gets nothing of it.
#[test]
fn while_an_event_of_the_log_is_lost_a_launch_without_a_yes_to_that_is_refused() {
    for level in [None, Some(Level::Advise), Some(Level::Enforce)] {
        let mut hive = Hive::over(for_one_session("launch-lost"), level);
        hive.played.desk.counts_lost(Lost::counted(|| 1));
        let before = hive.played.events().len();
        let (status, text) = hive.launches(None);
        assert_eq!(status, 422, "{level:?}: {text}");
        for says in [
            "What one event of Hive's log said is lost",
            "hive db check",
            "hive steer launch",
        ] {
            assert!(text.contains(says), "{level:?}: {text}");
        }
        assert_eq!(hive.launched(), [], "{level:?}: {RULES}");
        assert_eq!(hive.held(), 0, "{level:?}: {RULES}");
        assert_eq!(hive.played.events().len(), before, "{level:?}: {RULES}");
        // What a damaged index only hides is said apart.
        assert!(!text.contains("only hidden"), "{level:?}: {text}");
        hive.played.desk.counts_lost(Lost::hiding(4, 2, 0));
        let (status, text) = hive.launches(None);
        assert_eq!(status, 422, "{level:?}: {text}");
        let says = "2 of these are only hidden by a damaged index: nothing of them is lost";
        assert!(text.contains(says), "{level:?}: {text}");
    }
}

/// A yes is one to the number that the person was shown. With another number the launch is refused as without one, and
/// the next launch needs a yes of its own.
#[test]
fn a_launch_that_says_how_many_events_are_lost_goes_and_the_next_one_says_it_again() {
    let mut hive = Hive::over(for_one_session("launch-known"), Some(Level::Advise));
    hive.played.desk.counts_lost(Lost::counted(|| 2));
    for other in [1, 3] {
        hive.names["unknown_events"] = json!(other);
        let (status, text) = hive.launches(None);
        assert_eq!(status, 422, "{other}: {text}");
        assert!(text.contains("What 2 events of Hive's log said"), "{text}");
    }
    assert_eq!(hive.launched(), [], "{RULES}");
    hive.names["unknown_events"] = json!(2);
    let (status, text) = hive.launches(None);
    assert_eq!(status, 202, "{text}");
    assert_eq!(hive.launched().len(), 1, "{RULES}");
    hive.names = json!({});
    let (status, text) = hive.launches(None);
    assert_eq!(status, 422, "the yes before is not kept: {text}");
}
