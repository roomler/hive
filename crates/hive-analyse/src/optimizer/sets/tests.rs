use hive_core::clock::Draw;
use hive_core::event::{KindName, ReportKey, Source};
use hive_store::contract::{
    Counts, Difference, KindOrFamily, MemoryStore, Page, Position, ReadError, Reader, Scope,
    Store as _, StoreError, StoreId, Writer as _, rebuild,
};
use serde_json::{Value, json};

use super::*;

/// A log, written event by event.
#[derive(Default)]
struct Log {
    texts: Vec<String>,
    made: usize,
    /// The run in which it is written.
    run: usize,
}

/// A made id that no other number has.
fn made(n: usize) -> String {
    format!("01b90620-0000-7000-8000-{n:012x}")
}

fn minute(minute: usize) -> Timestamp {
    Timestamp::from_unix_millis(1_900_000_000_000 + minute as i64 * 60_000).expect("a time")
}

/// A list of names as a report holds it.
fn list(names: &[&str]) -> Value {
    let stored = names.iter().map(|name| ExternalId::from_reported(name));
    json!(stored.collect::<Result<Vec<_>, _>>().expect("names"))
}

const RUN: usize = 0x1000;
const AGENT: usize = 0x2000;
const SESSION: usize = 0x3000;

/// Where an event stands: its agent and its session.
type At = (Option<usize>, Option<usize>);

impl Log {
    /// A log of one run of the first project.
    fn new() -> Self {
        let mut log = Self::default();
        log.run_of(1);
        log
    }

    /// A run of a project, in which the log goes on.
    fn run_of(&mut self, project: usize) {
        self.run = project;
        let data = json!({
            "project": made(project), "name": "one", "trigger": "person", "parent": null, "step": null,
            "loop": null, "shape": null, "ticket": null, "owner": made(9),
        });
        self.push(0, "run.started", (None, None), data);
    }

    /// An event of this build, and its id.
    fn push(&mut self, at: usize, kind: &str, of: At, data: Value) -> String {
        self.made += 1;
        let id = made(0x9000 + self.made);
        self.push_as(&id, at, kind, of, data);
        id
    }

    fn push_as(&mut self, id: &str, at: usize, kind: &str, of: At, data: Value) {
        let version = if kind == "model_request.completed" {
            2
        } else {
            1
        };
        let text = self.text(id, at, kind, version, of, data);
        let read = ReadEvent::from_text(serde_json::from_str(&text).expect("JSON"));
        assert!(matches!(read, Ok(ReadEvent::Read(_))), "{read:?}");
        self.texts.push(text);
    }

    /// An event of a version that this build does not know, with a run where it states one.
    fn unread(&mut self, kind: &str, of: At, has_run: bool) {
        self.made += 1;
        let text = self.text(&made(0x9000 + self.made), 1, kind, 9, of, json!({}));
        let mut event: Value = serde_json::from_str(&text).expect("JSON");
        if !has_run {
            event["run"] = Value::Null;
        }
        let text = event.to_string();
        let read = ReadEvent::from_text(serde_json::from_str(&text).expect("JSON"));
        assert!(matches!(read, Ok(ReadEvent::Unread(_))), "{read:?}");
        self.texts.push(text);
    }

    fn text(
        &self,
        id: &str,
        at: usize,
        kind: &str,
        version: u32,
        (agent, session): At,
        data: Value,
    ) -> String {
        let is_turn = ["tool.", "skill.", "model_request."]
            .iter()
            .any(|of| kind.starts_with(of));
        let actor = kind == "run.started" || kind == "agent.started";
        let event = json!({
            "id": id, "at": minute(at), "node": made(8), "source": "hive", "run": made(RUN + self.run),
            "agent": agent.map(|n| made(AGENT + n)), "session": session.map(|n| made(SESSION + n)),
            "turn": is_turn.then(|| made(7)),
            "actor": actor.then(|| json!({ "kind": "person", "person": made(9) })),
            "kind": kind, "version": version, "data": data,
        });
        event.to_string()
    }

    /// An agent, hosted in the session of `host` where there is one.
    fn agent(&mut self, n: usize, role: Option<Value>, host: Option<usize>) {
        let hosting = if host.is_some() {
            "in_session"
        } else {
            "own_session"
        };
        let data = json!({
            "parent": host.map(|n| made(AGENT + n)), "step": null, "template": null,
            "name": format!("worker-{n}"), "role": role, "hosting": hosting, "brief": null, "worker": null,
        });
        self.push(0, "agent.started", (Some(n), None), data);
    }

    /// The session `n` of the agent `agent`, which is told what it was given in the order tools,
    /// servers and skills.
    fn session(&mut self, n: usize, agent: usize, at: usize, given: Option<[Value; 3]>) -> String {
        let of = (Some(agent), Some(n));
        let data = json!({ "harness": "claude-code", "workspace": made(6), "harness_id": null });
        let start = self.push(at, "session.started", of, data);
        if let Some(given) = given {
            self.reported(&start, of, "hive", given);
        }
        start
    }

    /// What one source says that the session of a start was given.
    fn reported(
        &mut self,
        start: &str,
        of: At,
        source: &str,
        [tools, servers, skills]: [Value; 3],
    ) {
        let about: EventId = start.parse().expect("an id");
        let key = ReportKey {
            about,
            kind: KindName::try_from("session.given".to_owned()).expect("a kind"),
            source: serde_json::from_value::<Source>(json!(source)).expect("a source"),
        };
        let on = json!({
            "kind": "started", "tools": tools, "servers": servers, "skills": skills,
            "permission_mode": null,
        });
        let id = EventId::reported(&key).to_string();
        self.push_as(
            &id,
            1,
            "session.given",
            of,
            json!({ "about": about, "on": on }),
        );
    }

    /// A call of a tool, by the name that the harness gives it, with the harness's id of the call.
    fn called_as(&mut self, of: (usize, usize), id: Option<&str>, tool: &str, class: Option<&str>) {
        let tool = ExternalId::from_reported(tool).expect("a name");
        let data = json!({ "harness_id": id, "tool": tool, "class": class });
        self.push(1, "tool.called", (Some(of.0), Some(of.1)), data);
    }

    fn called(&mut self, of: (usize, usize), tool: &str, class: Option<&str>) {
        self.called_as(of, None, tool, class);
    }

    fn loaded_as(&mut self, of: (usize, usize), id: Option<&str>, skill: &str) {
        let skill = ExternalId::from_reported(skill).expect("a name");
        let data = json!({ "harness_id": id, "skill": skill });
        self.push(1, "skill.loaded", (Some(of.0), Some(of.1)), data);
    }

    fn loaded(&mut self, of: (usize, usize), skill: &str) {
        self.loaded_as(of, None, skill);
    }

    fn asked(&mut self, agent: usize, session: usize) {
        let tokens = json!({ "input": 1, "output": 1, "cache_read": 0, "cache_write": [] });
        let billing = json!({ "conditions": [], "uses": [], "uses_unreported": true });
        let data = json!({ "harness_id": null, "model": "deep-model", "tokens": tokens, "billing": billing });
        self.push(
            1,
            "model_request.completed",
            (Some(agent), Some(session)),
            data,
        );
    }

    fn store(&self) -> MemoryStore {
        let mut store = MemoryStore::new(StoreId::new(Draw::given(minute(0), [7; 10])));
        let mut texts = self.texts.clone();
        // The order of arrival says nothing.
        texts.reverse();
        store.append(texts).expect("the store in memory appends");
        store
    }

    /// The log folded for the sessions since a minute.
    fn sets(&self, since: usize) -> Sets {
        let mut sets = Sets::since(minute(since));
        rebuild(&mut sets, &self.store().reader()).expect("the store in memory reads");
        sets
    }
}

fn role(name: &str) -> Option<Value> {
    Some(json!({ "kind": "role", "role": name }))
}

/// As many sessions of a role as are enough, each of an agent of its own from `from` on and with one request.
fn enough(log: &mut Log, from: usize, role: Option<Value>, given: &[Value; 3]) {
    some(log, from..from + SESSIONS_AT_LEAST as usize, role, given);
}

fn some(log: &mut Log, all: std::ops::Range<usize>, role: Option<Value>, given: &[Value; 3]) {
    for n in all {
        log.agent(n, role.clone(), None);
        log.session(n, n, 1, Some(given.clone()));
        log.asked(n, n);
    }
}

fn server(name: &str) -> Gift {
    Gift::Server(name.into())
}

fn skill(name: &str) -> Gift {
    Gift::Skill(name.into())
}

fn tool(name: &str) -> Gift {
    Gift::Tool(name.into())
}

/// What the first set names, each thing once.
fn unused(sets: &[RoleSet]) -> Vec<Gift> {
    let of = sets.first().into_iter().flat_map(|set| &set.unused);
    of.map(|one| one.gift.clone()).collect()
}

/// Two servers, two skills and the tools of the harness and of the servers.
fn full() -> [Value; 3] {
    let tools = [
        "Bash",
        "Edit",
        "mcp__shop-press__post",
        "mcp__shop-press__draft",
        "mcp__tracker__find",
    ];
    [
        list(&tools),
        list(&["shop-press", "tracker"]),
        list(&["deploy", "review"]),
    ]
}

#[test]
fn a_role_is_told_what_none_of_its_sessions_used_and_what_that_was_sent_with() {
    let mut log = Log::new();
    enough(&mut log, 1, role("reviewer"), &full());
    // One of them was given less of a server, and others of the role other things.
    let start = log.session(26, 26, 1, None);
    let less = [
        list(&["Bash", "Edit", "mcp__shop-press__post"]),
        list(&["shop-press"]),
        json!(null),
    ];
    log.agent(26, role("reviewer"), None);
    log.reported(&start, (Some(26), Some(26)), "hive", less);
    log.asked(26, 26);
    let notes = [
        list(&["Bash", "mcp__notes__find"]),
        list(&["notes"]),
        json!(null),
    ];
    some(&mut log, 21..26, role("reviewer"), &notes);
    // One that says nothing of what it was given.
    some(
        &mut log,
        27..28,
        role("reviewer"),
        &[(); 3].map(|()| json!(null)),
    );
    log.asked(1, 1);
    log.asked(21, 21);
    // A request counts also where only its session is known, which this build does not read as an event.
    log.unread("model_request.completed", (None, Some(2)), true);
    log.called((1, 1), "Bash", Some("execute"));
    log.called((2, 2), "mcp__tracker__find", Some("connector:tracker"));
    log.loaded((3, 3), "review");
    // Another role, one that only the harness names, which has the same name, and another project.
    enough(&mut log, 101, role("developer"), &full());
    log.called((101, 101), "mcp__shop-press__post", None);
    let told = json!({ "kind": "reported", "name": "reviewer" });
    enough(&mut log, 201, Some(told.clone()), &full());
    log.called((201, 201), "Edit", Some("write"));
    log.run_of(2);
    enough(&mut log, 301, role("reviewer"), &full());
    log.loaded((301, 301), "deploy");

    let sets = log.sets(0).of_roles();
    let of = |project: usize, role: Option<Value>| {
        let mut sets = sets.iter();
        sets.find(|set| {
            let is = serde_json::to_value(&set.role).expect("a role");
            set.project.to_string() == made(project) && is == json!(role)
        })
        .expect("a set of the role")
    };
    assert_eq!(sets.len(), 4, "{sets:?}");
    let reviewer = of(1, role("reviewer"));
    assert_eq!(reviewer.sessions, SESSIONS_AT_LEAST + 6);
    let one = |gift, more, tools, elsewhere| Needless {
        gift,
        sessions: SESSIONS_AT_LEAST + more,
        requests: SESSIONS_AT_LEAST + more + 2,
        tools,
        elsewhere,
    };
    assert_eq!(
        reviewer.unused,
        [
            one(server("shop-press"), 1, 2, true),
            one(skill("deploy"), 0, 0, false),
            one(tool("Edit"), 1, 0, true),
        ],
        "the tools of a server are told with it, and those of one that is used not at all"
    );
    let unused = |project, role| {
        let set = &of(project, role).unused;
        set.iter().map(|one| one.gift.clone()).collect::<Vec<_>>()
    };
    let (press, tracker, bash, edit) = (
        server("shop-press"),
        server("tracker"),
        tool("Bash"),
        tool("Edit"),
    );
    let (deploy, review) = (skill("deploy"), skill("review"));
    let all = [&tracker, &deploy, &review, &bash, &edit].map(Clone::clone);
    assert_eq!(unused(1, role("developer")), all);
    let all = [&press, &tracker, &deploy, &review, &bash].map(Clone::clone);
    assert_eq!(unused(1, Some(told)), all);
    let all = [press.clone(), tracker, review, bash, edit];
    assert_eq!(unused(2, role("reviewer")), all);

    // The same counts, for the finder of what nobody in the project uses.
    let carried = log.sets(0).carried();
    let of = |project: usize, gift: Gift| {
        let mut all = carried.iter();
        let one = all.find(|one| one.gift == gift && one.project.to_string() == made(project));
        let one = one.expect("it was given");
        (one.given, one.used)
    };
    assert_eq!(of(1, press), (3 * SESSIONS_AT_LEAST + 1, 1));
    assert_eq!(of(1, deploy.clone()), (3 * SESSIONS_AT_LEAST, 0));
    assert_eq!(of(2, deploy), (SESSIONS_AT_LEAST, 1));
}

#[test]
fn one_session_too_few_or_one_that_started_before_says_nothing() {
    let given = [json!(null), list(&["shop-press"]), json!(null)];
    let mut log = Log::new();
    enough(&mut log, 1, None, &given);
    assert_eq!(unused(&log.sets(1).of_roles()), [server("shop-press")]);
    assert_eq!(log.sets(1).of_roles()[0].role, None);
    assert!(log.sets(2).of_roles().is_empty(), "each started before");

    // The same number of sessions, of which one says nothing of what it was given.
    let mut less = Log::new();
    enough(&mut less, 1, None, &given);
    let of_kind = |kind: &str| {
        let kind = format!("\"{kind}\"");
        move |text: &String| text.contains(&kind)
    };
    let report = less.texts.iter().position(of_kind("session.given"));
    less.texts.remove(report.expect("a report"));
    assert!(less.sets(1).of_roles().is_empty());

    // Or one that made no request. What it used is used all the same.
    let mut less = Log::new();
    enough(&mut less, 1, None, &given);
    let request = less
        .texts
        .iter()
        .position(of_kind("model_request.completed"));
    less.texts.remove(request.expect("a request"));
    assert!(less.sets(1).of_roles().is_empty());
    assert_eq!(less.sets(1).carried()[0].given, SESSIONS_AT_LEAST - 1);
    some(&mut less, 21..22, None, &given);
    assert_eq!(less.sets(1).of_roles()[0].sessions, SESSIONS_AT_LEAST);
    less.called((1, 1), "mcp__shop-press__post", None);
    assert!(less.sets(1).of_roles().is_empty());
    let carried = &less.sets(1).carried()[0];
    assert_eq!((carried.given, carried.used), (SESSIONS_AT_LEAST + 1, 1));
}

#[test]
fn a_use_by_a_worker_in_the_session_of_another_is_a_use_of_that_one() {
    let given = [json!(null), list(&["shop-press"]), list(&["deploy"])];
    // The worker of a worker: in a session of its own id, in one that the log does not hold, and in that of
    // the one that hosts it.
    for session in [901, 950, 1] {
        for is_known in [true, false] {
            let mut log = Log::new();
            enough(&mut log, 1, role("lead"), &given);
            enough(&mut log, 101, role("checker"), &given);
            if is_known {
                log.agent(900, role("scout"), Some(1));
                log.agent(901, role("scout"), Some(900));
            }
            if session == 901 {
                log.session(901, 901, 1, None);
            }
            // The run of another project, in which the same is used by nobody.
            log.run_of(2);
            enough(&mut log, 301, role("lead"), &given);
            log.run = 1;
            let class = Some("connector:shop-press");
            log.called((901, session), "mcp__shop-press__post", class);
            log.loaded((901, session), "deploy");
            // Of a worker that the log does not know only the session says whose it was, and where it does
            // not, the use counts for all of its run.
            let sets = log.sets(0).of_roles();
            let of: Vec<_> = (sets.iter())
                .map(|set| (set.project.to_string(), json!(set.role)))
                .collect();
            let mut left = vec![(made(2), json!(role("lead")))];
            if is_known || session == 1 {
                left.insert(0, (made(1), json!(role("checker"))));
            }
            assert_eq!(of, left, "{session} {is_known}");
        }
    }
    // Two that name each other as parents are under nobody, and the count ends.
    let mut log = Log::new();
    log.agent(1, None, Some(2));
    log.agent(2, None, Some(1));
    log.session(1, 1, 1, Some(given));
    assert!(log.sets(0).of_roles().is_empty());
}

/// Where the person goes on with a session by hand and it keeps its id, it is of two agents.
#[test]
fn a_use_in_a_session_counts_for_each_agent_that_had_it() {
    let given = [json!(null), list(&["shop-press"]), json!(null)];
    // Its id stands before that of the first or behind it.
    for other in [0, 900] {
        let mut log = Log::new();
        enough(&mut log, 1, role("lead"), &given);
        log.agent(other, None, None);
        log.session(1, other, 2, None);
        assert_eq!(unused(&log.sets(0).of_roles()), [server("shop-press")]);
        log.called((other, 1), "mcp__shop-press__post", None);
        assert!(log.sets(0).of_roles().is_empty());
    }
}

/// Two sources say what a session was given, and each says a part of it.
#[test]
fn two_reports_on_a_session_are_taken_together() {
    let mut log = Log::new();
    let nothing = || json!(null);
    for n in 1..=SESSIONS_AT_LEAST as usize {
        log.agent(n, None, None);
        let start = log.session(n, n, 1, Some([nothing(), list(&["shop-press"]), nothing()]));
        let other = [nothing(), nothing(), list(&["deploy"])];
        log.reported(&start, (Some(n), Some(n)), "hook", other);
        log.asked(n, n);
    }
    let sets = log.sets(0).of_roles();
    assert_eq!(unused(&sets), [server("shop-press"), skill("deploy")]);
    assert_eq!(sets[0].unused[0].sessions, SESSIONS_AT_LEAST);
}

/// What is told as unused where one session of enough made these calls and loads.
fn after(given: [&[&str]; 3], uses: &[Use]) -> Vec<Gift> {
    unused(&sets_after(given, uses))
}

fn sets_after(given: [&[&str]; 3], uses: &[Use]) -> Vec<RoleSet> {
    let mut log = Log::new();
    enough(&mut log, 1, None, &given.map(list));
    for one in uses {
        match one {
            Use::Call(tool, class) => log.called((1, 1), tool, *class),
            Use::Load(skill) => log.loaded((1, 1), skill),
            Use::Wants(id) => log.called_as((1, 1), *id, "Skill", None),
            Use::Loads(id, skill) => log.loaded_as((1, 1), Some(id), skill),
        }
    }
    log.sets(0).of_roles()
}

/// One use of a session.
enum Use {
    /// A call of a tool with the class of the call.
    Call(&'static str, Option<&'static str>),
    /// A load of a skill that no call made.
    Load(&'static str),
    /// A call for a skill, by the harness's id of it.
    Wants(Option<&'static str>),
    /// What that call loaded.
    Loads(&'static str, &'static str),
}

/// The harness writes the name of a server with underscores in the names of its tools.
#[test]
fn a_server_is_known_by_its_tools_however_its_name_is_written() {
    for (name, tool) in [
        ("shop-press", "mcp__shop-press__post"),
        ("plugin:shop:press", "mcp__plugin_shop_press__post"),
        ("Shop.Press", "mcp__Shop_Press__post"),
        ("claude.ai Shop", "mcp__claude_ai_Shop__post"),
        ("büro", "mcp__b_ro__post"),
        ("shop__press", "mcp__shop__press__post"),
        ("100% shop", "mcp__100__shop__post"),
    ] {
        let given: [&[&str]; 3] = [&[tool, "mcp__tracker__find"], &[name, "tracker"], &[]];
        let mut log = Log::new();
        enough(&mut log, 1, None, &given.map(list));
        let sets = log.sets(0).of_roles();
        let servers: Vec<_> = (sets[0].unused.iter())
            .map(|one| (one.gift.clone(), one.tools))
            .collect();
        // By the name that the person gave it, and its tool not by itself.
        let mut both = [(server(name), 1), (server("tracker"), 1)];
        both.sort();
        assert_eq!(servers, both, "{name}");
        let left = after(given, &[Use::Call(tool, None)]);
        assert_eq!(left, [server("tracker")], "{name}");
        // Where the class says the server.
        let left = after(given, &[Use::Call("find", Some("connector:tracker"))]);
        assert_eq!(left, [server(name)], "{name}");
    }
    // One without a letter that could be compared is told never.
    for name in ["---", "日本"] {
        assert_eq!(after([&["Edit"], &[name], &[]], &[]), [tool("Edit")]);
        let left = after([&["Edit", "mcp______find"], &[name], &[]], &[]);
        assert_eq!(left, [tool("Edit")], "{name}");
    }
}

/// It brought no tool, so no request carried one and nobody could call one.
#[test]
fn a_server_that_did_not_connect_is_not_told() {
    let left = after([&["Edit"], &["notes"], &[]], &[]);
    assert_eq!(left, [tool("Edit")]);
    // Where the session does not list its tools, nobody can say that it did not.
    let mut log = Log::new();
    let given = [json!(null), list(&["notes"]), json!(null)];
    enough(&mut log, 1, None, &given);
    assert_eq!(unused(&log.sets(0).of_roles()), [server("notes")]);
    // One that connected later is used by a call all the same, and by no other server's.
    let given: [&[&str]; 3] = [&["mcp__tracker__find"], &["notes", "tracker"], &[]];
    let left = after(given, &[Use::Call("mcp__notes__find", None)]);
    assert_eq!(left, [server("tracker")]);
}

/// Where no list names the servers, their tools are told one by one, and a call that names none of them may be
/// one of any.
#[test]
fn the_tools_of_servers_that_no_list_names_are_told_by_themselves() {
    let given = [
        list(&["Edit", "mcp__shop-press__post", "mcp__tracker__find"]),
        json!(null),
        json!(null),
    ];
    let mut log = Log::new();
    enough(&mut log, 1, None, &given);
    log.called((1, 1), "mcp__tracker__find", None);
    let left = [tool("Edit"), tool("mcp__shop-press__post")];
    assert_eq!(unused(&log.sets(0).of_roles()), left);
    log.called((1, 1), "mcp__other__find", None);
    assert_eq!(unused(&log.sets(0).of_roles()), left[..1]);
}

/// The harness may say what a session was given before its servers are there.
#[test]
fn a_use_of_a_server_that_the_list_of_the_session_lacks_is_a_use_of_it() {
    let early = [list(&["Bash", "Edit"]), json!([]), json!(null)];
    let mut log = Log::new();
    enough(&mut log, 1, role("reviewer"), &full());
    some(&mut log, 21..22, role("reviewer"), &early);
    enough(&mut log, 101, role("developer"), &full());
    let of = |log: &Log| {
        let sets = log.sets(0).of_roles();
        let reviewer = sets
            .into_iter()
            .find(|set| json!(set.role) == json!(role("reviewer")));
        let unused = reviewer.expect("a set").unused.into_iter();
        let servers = unused.filter(|one| matches!(one.gift, Gift::Server(_)));
        servers
            .map(|one| (one.gift, one.sessions))
            .collect::<Vec<_>>()
    };
    let both = ["shop-press", "tracker"].map(|name| (server(name), SESSIONS_AT_LEAST));
    assert_eq!(of(&log), both, "it counts for none of them");
    let mut named = Log {
        texts: log.texts.clone(),
        ..log
    };
    log.called((21, 21), "mcp__shop-press__post", None);
    assert_eq!(of(&log), both[1..]);
    let carried = log.sets(0).carried();
    let press = carried.iter().find(|one| one.gift == server("shop-press"));
    let press = press.expect("it was given");
    assert_eq!((press.given, press.used), (2 * SESSIONS_AT_LEAST + 1, 1));
    // One of another role is told beside it, and one that no list names may be any.
    named.called((101, 101), "mcp__other__post", None);
    let sets = named.sets(0).of_roles();
    let (developer, reviewer) = (&sets[0], &sets[1]);
    assert!(
        developer
            .unused
            .iter()
            .all(|one| !matches!(one.gift, Gift::Server(_)))
    );
    assert_eq!(of(&named), both);
    let elsewhere: Vec<_> = reviewer.unused.iter().map(|one| one.elsewhere).collect();
    assert_eq!(elsewhere, [true, true, false, false, false, false]);
}

/// Each use that names nothing which was given counts as one of everything that it may have been.
#[test]
fn each_doubt_about_a_use_is_a_use() {
    use Use::{Call, Load, Loads, Wants};
    let given: [&[&str]; 3] = [
        &[
            "Edit",
            "ReadMcpResourceTool",
            "Skill",
            "Task",
            "mcp__shop-press__post",
            "mcp__tracker__find",
        ],
        &["shop-press", "tracker"],
        &["deploy", "shop-tools:review"],
    ];
    let servers = [server("shop-press"), server("tracker")];
    let skills = [skill("deploy"), skill("shop-tools:review")];
    let own = ["Edit", "ReadMcpResourceTool", "Skill", "Task"].map(tool);
    let without = |gone: &[Gift]| {
        let all = servers.iter().chain(&skills).chain(&own);
        let left = all.filter(|one| !gone.contains(one));
        left.cloned().collect::<Vec<_>>()
    };
    let (press, tracker) = (servers[0].clone(), servers[1].clone());
    let (deploy, review) = (skills[0].clone(), skills[1].clone());
    let (edit, loads, task) = (own[0].clone(), own[2].clone(), own[3].clone());
    let reads = own[1].clone();
    let press_and_tracker = [press.clone(), tracker.clone()];
    for (says, uses, gone) in [
        ("nothing is used", vec![], vec![]),
        (
            "the list has another name of the tool that starts a worker",
            vec![Call("Agent", Some("delegate"))],
            vec![task.clone()],
        ),
        (
            "a skill of a server",
            vec![Load("shop-press:draft")],
            vec![press.clone()],
        ),
        (
            "a tool that reads the resources of servers",
            vec![Call("ReadMcpResourceTool", Some("read"))],
            [&press_and_tracker[..], std::slice::from_ref(&reads)].concat(),
        ),
        (
            "a tool of a server that is not in the list",
            vec![Call("mcp__other__post", None)],
            press_and_tracker.to_vec(),
        ),
        (
            "a tool of one that only the class names",
            vec![Call("post", Some("connector:other"))],
            press_and_tracker.to_vec(),
        ),
        (
            "a tool of the harness that is not in the list",
            vec![Call("Execute", Some("execute"))],
            own.to_vec(),
        ),
        (
            "a tool that is not in the list and has no class",
            vec![Call("TodoWrite", None)],
            own.to_vec(),
        ),
        (
            "a tool that waits for servers and reads none",
            vec![Call("WaitForMcpServers", None)],
            own.to_vec(),
        ),
        (
            "a tool that the harness gave the name of a server without its class",
            vec![Call("shop__other__post", None)],
            press_and_tracker.to_vec(),
        ),
        (
            "a skill without what the harness puts before it",
            vec![Load("review")],
            vec![review.clone()],
        ),
        (
            "a skill with it",
            vec![Load("shop:deploy")],
            vec![deploy.clone()],
        ),
        (
            "a skill that is not in the list",
            vec![Load("preview")],
            skills.to_vec(),
        ),
        (
            "one that may be of a server",
            vec![Load("other:preview")],
            [&skills[..], &press_and_tracker].concat(),
        ),
        (
            "a call that loaded a skill",
            vec![Wants(Some("toolu_1")), Loads("toolu_1", "deploy")],
            vec![deploy.clone(), loads.clone()],
        ),
        (
            "one beside it that loaded none",
            vec![
                Wants(Some("toolu_1")),
                Loads("toolu_1", "deploy"),
                Wants(Some("toolu_2")),
            ],
            [
                &skills[..],
                &press_and_tracker,
                std::slice::from_ref(&loads),
            ]
            .concat(),
        ),
        (
            "a call without an id",
            vec![Wants(None), Loads("toolu_1", "deploy")],
            [
                &skills[..],
                &press_and_tracker,
                std::slice::from_ref(&loads),
            ]
            .concat(),
        ),
        (
            "tools and skills by their names",
            vec![Call("Edit", Some("write")), Load("deploy")],
            vec![edit.clone(), deploy.clone()],
        ),
    ] {
        assert_eq!(after(given, &uses), without(&gone), "{says}");
    }
}

/// What a doubt held back is counted, and the doubt is named: nothing told is not nothing unused.
#[test]
fn a_role_says_what_a_doubt_held_back_and_which_doubt() {
    use Use::{Call, Load, Loads, Wants};
    let given: [&[&str]; 3] = [
        &[
            "Edit",
            "Skill",
            "mcp__shop-press__post",
            "mcp__tracker__find",
        ],
        &["shop-press", "tracker"],
        &["deploy", "review"],
    ];
    let held = |uses: &[Use]| {
        let sets = sets_after(given, uses);
        let [set] = sets.as_slice() else {
            panic!("one role: {sets:?}");
        };
        (set.unused.len(), set.held.clone())
    };
    let by = |things: u64, by: &[Doubt]| Held {
        things,
        by: by.iter().cloned().collect(),
    };
    let named = |name: &str| Doubt::Tool(name.to_owned());
    assert_eq!(held(&[]), (6, Held::default()));
    assert_eq!(held(&[Call("Edit", None)]), (5, Held::default()));
    // The tool that loads skills was used, and four things may have been.
    let wants = [Wants(Some("toolu_1"))];
    assert_eq!(held(&wants), (1, by(4, &[Doubt::Wanted])));
    // What was used for sure is held back by nothing.
    let and_used = [
        Wants(Some("toolu_1")),
        Call("mcp__tracker__find", None),
        Load("review"),
    ];
    assert_eq!(held(&and_used), (1, by(2, &[Doubt::Wanted])));
    let resolved = [Wants(Some("toolu_1")), Loads("toolu_1", "deploy")];
    assert_eq!(held(&resolved), (4, Held::default()));
    // One thing is counted once, whatever holds it back.
    let several = [
        Call("mcp__other__post", None),
        Call("ReadMcpResourceTool", None),
        Load("other:draft"),
        Call("TodoWrite", None),
    ];
    let doubts = [
        Doubt::Resources,
        Doubt::Skill("other:draft".to_owned()),
        named("TodoWrite"),
        named("mcp__other__post"),
    ];
    // Nothing is left to tell, and the role is there all the same.
    assert_eq!(held(&several), (0, by(6, &doubts)));

    // What too few sessions were given would not be told, so nothing holds it back.
    let mut log = Log::new();
    enough(&mut log, 1, None, &given.map(list));
    let more = [json!(null), list(&["notes"]), json!(null)];
    some(&mut log, 21..22, None, &more);
    log.called((1, 1), "mcp__other__post", None);
    assert_eq!(
        log.sets(0).of_roles()[0].held,
        by(2, &[named("mcp__other__post")])
    );
    // For the finder of what nobody uses, what may have been used was.
    let carried = log.sets(0).carried();
    let used = |gift: Gift| {
        carried
            .iter()
            .find(|one| one.gift == gift)
            .map(|one| one.used)
    };
    assert_eq!(used(server("tracker")), Some(1));
    assert_eq!(used(tool("Edit")), Some(0));
    let mut few = Log::new();
    some(&mut few, 1..3, None, &given.map(list));
    few.called((1, 1), "mcp__other__post", None);
    assert_eq!(few.sets(0).of_roles(), []);
}

/// What another project was given says nothing of a use in this one.
#[test]
fn a_use_is_held_against_what_its_own_project_was_given() {
    let mut log = Log::new();
    enough(
        &mut log,
        1,
        None,
        &[list(&["Edit"]), list(&["tracker"]), json!(null)],
    );
    log.run_of(2);
    let given = [json!(null), list(&["press"]), json!(null)];
    enough(&mut log, 101, None, &given);
    log.called((101, 101), "mcp__tracker__find", None);
    let sets = log.sets(0).of_roles();
    let of = sets.iter().find(|set| set.project.to_string() == made(2));
    let of = of.expect("the second project");
    let doubt = Doubt::Tool("mcp__tracker__find".to_owned());
    assert_eq!((of.unused.len(), of.held.things), (0, 1));
    assert_eq!(of.held.by, BTreeSet::from([doubt]));
}

/// Where no list names the servers, a doubt about them holds back their tools.
#[test]
fn a_doubt_about_servers_holds_back_the_tools_of_those_that_no_list_names() {
    use Use::{Load, Wants};
    let given: [&[&str]; 3] = [&["Edit", "Skill", "mcp__tracker__find"], &[], &[]];
    let (edit, loads) = (tool("Edit"), tool("Skill"));
    let all = [edit.clone(), loads.clone(), tool("mcp__tracker__find")];
    assert_eq!(after(given, &[]), all);
    assert_eq!(after(given, &[Wants(None)]), [tool("Edit")]);
    assert_eq!(after(given, &[Load("other:draft")]), [edit, loads]);
    // One that names no server may be one of none.
    assert_eq!(after(given, &[Load("draft")]), all);
}

/// The name of a server in a list and in the name of a tool may differ in its case and in its signs.
#[test]
fn a_server_is_known_by_its_letters() {
    let given: [&[&str]; 3] = [&["mcp__Shop_Press__post"], &["shop-press"], &[]];
    let press = server("shop-press");
    assert!(after(given, &[]).contains(&press));
    let called = [Use::Call("mcp__Shop_Press__post", None)];
    assert!(!after(given, &called).contains(&press));
}

#[test]
fn two_skills_that_share_the_last_part_of_their_names_are_two() {
    let given: [&[&str]; 3] = [&[], &[], &["books:deploy", "shop:deploy"]];
    let left = after(given, &[Use::Load("shop:deploy")]);
    assert_eq!(left, [skill("books:deploy")]);
    // By the last part alone it may be either.
    assert_eq!(after(given, &[Use::Load("deploy")]), []);
}

/// One source lists the tools of a session, and another its servers. The order of the two says nothing.
#[test]
fn a_server_brought_no_tool_where_any_report_lists_the_tools() {
    for (first, second) in [("hive", "hook"), ("hook", "hive")] {
        let mut log = Log::new();
        // The reports of a session are read in no order, so of many sessions either is the last one of enough.
        for n in 1..=3 * SESSIONS_AT_LEAST as usize {
            log.agent(n, None, None);
            let start = log.session(n, n, 1, None);
            let of = (Some(n), Some(n));
            let tools = [list(&["Edit"]), json!(null), json!(null)];
            log.reported(&start, of, first, tools);
            let servers = [json!(null), list(&["notes"]), json!(null)];
            log.reported(&start, of, second, servers);
            log.asked(n, n);
        }
        assert_eq!(unused(&log.sets(0).of_roles()), [tool("Edit")], "{first}");
    }
}

/// The hook that writes the load may know less of where it stands than the call does.
#[test]
fn a_load_at_another_place_of_the_agent_ends_the_doubt_of_its_call() {
    let mut log = Log::new();
    enough(&mut log, 1, None, &full());
    log.agent(50, None, Some(1));
    log.called_as((50, 1), Some("toolu_1"), "Skill", None);
    assert!(log.sets(0).of_roles()[0].held.things > 0);
    log.loaded_as((1, 1), Some("toolu_1"), "deploy");
    let sets = log.sets(0).of_roles();
    assert!(!sets[0].held.by.contains(&Doubt::Wanted), "{sets:?}");
    assert!(unused(&sets).contains(&skill("review")));
}

#[test]
fn an_event_that_this_build_cannot_read_is_a_use_of_everything() {
    for kind in ["tool.called", "skill.loaded"] {
        // Its session, its run and nothing of it are known, and of how many of three runs something is told then.
        for (of, has_run, told) in [
            ((Some(1), Some(1)), true, 2),
            ((None, Some(1)), true, 2),
            ((None, None), true, 2),
            ((None, None), false, 0),
        ] {
            let mut log = Log::new();
            enough(&mut log, 1, None, &full());
            for project in [2, 3] {
                log.run_of(project);
                enough(&mut log, 100 * project, None, &full());
            }
            log.run = 1;
            assert_eq!(log.sets(0).of_roles().len(), 3);
            log.unread(kind, of, has_run);
            let sets = log.sets(0).of_roles();
            let of_all = sets.iter().filter(|set| !set.unused.is_empty());
            assert_eq!(of_all.count(), told, "{kind} {of:?} {has_run}: {sets:?}");
            let held = sets
                .iter()
                .filter(|set| set.held.by.contains(&Doubt::Unread));
            assert_eq!(held.count(), 3 - told, "{kind} {of:?} {has_run}: {sets:?}");
        }
    }
    // A request that it cannot read is a request.
    let mut log = Log::new();
    enough(&mut log, 1, None, &full());
    log.unread("model_request.completed", (Some(1), Some(1)), true);
    let sets = log.sets(0).of_roles();
    assert_eq!(sets[0].unused[0].requests, SESSIONS_AT_LEAST + 1);
}

/// The log may be read again from its start.
#[test]
fn what_was_folded_before_a_new_start_is_not_counted_twice() {
    let mut log = Log::new();
    enough(&mut log, 1, None, &full());
    let once = log.sets(0);
    let mut twice = once.clone();
    rebuild(&mut twice, &log.store().reader()).expect("the store in memory reads");
    assert_eq!(twice, once);
}

/// A reader that writes down which kinds were asked for and how many of their events it gave.
struct Watched<R> {
    reader: R,
    gave: std::cell::RefCell<Vec<(String, usize)>>,
}

impl<R: Reader> Reader for Watched<R> {
    fn store(&self) -> StoreId {
        self.reader.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: core::num::NonZeroUsize,
    ) -> Result<Page, ReadError> {
        self.reader.read(scope, after, limit)
    }

    fn of_kinds(
        &self,
        kinds: &[KindOrFamily],
        after: Option<&Position>,
        limit: core::num::NonZeroUsize,
    ) -> Result<Page, ReadError> {
        let page = self.reader.of_kinds(kinds, after, limit)?;
        let gave = (format!("{kinds:?}"), page.entries.len());
        self.gave.borrow_mut().push(gave);
        Ok(page)
    }

    fn get(&self, id: uuid::Uuid) -> Result<Option<Stored>, StoreError> {
        self.reader.get(id)
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.reader.counts()
    }

    fn difference(&self, id: uuid::Uuid) -> Result<Option<Difference>, StoreError> {
        self.reader.difference(id)
    }

    fn run_named(
        &self,
        project: ProjectId,
        name: &hive_core::name::RunName,
    ) -> Result<Option<RunId>, StoreError> {
        self.reader.run_named(project, name)
    }
}

/// A log of three runs of a role, whose sessions started in the minutes 1, 10 and 20. The agents of the first
/// have a session each in the minute 20 as well.
fn of_three_runs() -> Log {
    let mut log = Log::default();
    for (run, at) in [(1, 1), (2, 10), (3, 20)] {
        log.run_of(run);
        for n in 0..SESSIONS_AT_LEAST as usize {
            let n = run * 100 + n;
            log.agent(n, role("reviewer"), None);
            log.session(n, n, at, Some(full()));
            log.asked(n, n);
            log.called((n, n), "Bash", None);
        }
    }
    log.run = 1;
    for n in 100..100 + SESSIONS_AT_LEAST as usize {
        log.session(n + 1_000, n, 20, Some(full()));
        log.asked(n, n + 1_000);
    }
    log.called((100, 100), "mcp__tracker__find", None);
    log
}

/// A store with the events in the order of the log, or the other way round.
fn stored(log: &Log, is_turned: bool) -> MemoryStore {
    let mut store = MemoryStore::new(StoreId::new(Draw::given(minute(0), [7; 10])));
    let mut texts = log.texts.clone();
    if is_turned {
        texts.reverse();
    }
    store.append(texts).expect("the store in memory appends");
    store
}

/// The count of a store, by the shorter read, and what each read gave.
fn counted(store: &MemoryStore, since: usize) -> (Sets, Vec<(String, usize)>) {
    let watched = Watched {
        reader: store.reader(),
        gave: std::cell::RefCell::default(),
    };
    let sets = Sets::counted(&watched, minute(since), &mut || true);
    let sets = sets.expect("the store in memory reads");
    (sets.expect("it was not told to end"), watched.gave.take())
}

/// A use of an agent in an earlier session of it counts for the later one, so what a role is told is the same as
/// where every event was read, in whatever order they came.
#[test]
fn a_count_by_the_shorter_read_tells_what_the_whole_log_tells() {
    let log = of_three_runs();
    for is_turned in [false, true] {
        let store = stored(&log, is_turned);
        for since in [0, 5, 15, 20, 30] {
            let mut whole = Sets::since(minute(since));
            rebuild(&mut whole, &store.reader()).expect("the store in memory reads");
            let (sets, _) = counted(&store, since);
            assert_eq!(sets.of_roles(), whole.of_roles(), "{since} {is_turned}");
            assert_eq!(sets.carried(), whole.carried(), "{since} {is_turned}");
        }
    }
}

#[test]
fn the_uses_before_the_first_run_that_counts_are_not_read_and_none_where_no_session_counts() {
    let mut log = of_three_runs();
    let of_a_run = SESSIONS_AT_LEAST as usize * 2;
    // Without the later sessions of the first run.
    log.texts
        .truncate(log.texts.len() - 1 - SESSIONS_AT_LEAST as usize * 3);
    let store = stored(&log, false);
    let uses = |since: usize| -> Option<usize> {
        let (_, gave) = counted(&store, since);
        let gave = gave
            .iter()
            .filter(|(kinds, _)| kinds.contains("tool.called"));
        gave.map(|(_, events)| *events)
            .reduce(|one, other| one + other)
    };
    // The two uses of the last session before stand behind its start, from which on they are read.
    assert_eq!(uses(0), Some(of_a_run * 3));
    assert_eq!(uses(5), Some(of_a_run * 2 + 2));
    assert_eq!(uses(15), Some(of_a_run + 2));
    assert_eq!(uses(30), None, "nobody asks what no counted session used");
}

/// The start of a run may come again with another text, and then stands behind the uses of its run.
#[test]
fn a_run_whose_start_came_again_is_read_from_its_first_event() {
    let mut log = of_three_runs();
    let start = log.texts.remove(0);
    log.texts.push(start);
    let store = stored(&log, false);
    let mut whole = Sets::since(minute(15));
    rebuild(&mut whole, &store.reader()).expect("the store in memory reads");
    let (sets, _) = counted(&store, 15);
    assert_eq!(sets.of_roles(), whole.of_roles());
    assert!(!unused(&sets.of_roles()).contains(&server("tracker")));
}

/// A worker uses the set of the session that hosts it, also where its own events are of an earlier run.
#[test]
fn the_uses_of_a_worker_are_read_from_the_beginning_of_its_own_run() {
    let mut log = Log::default();
    log.run_of(1);
    log.agent(900, role("helper"), Some(101));
    log.called((900, 101), "mcp__tracker__find", None);
    // The start of another stands between that use and the run of the session.
    log.agent(901, None, None);
    log.run_of(2);
    enough(&mut log, 101, role("reviewer"), &full());
    let store = stored(&log, false);
    let mut whole = Sets::since(minute(0));
    rebuild(&mut whole, &store.reader()).expect("the store in memory reads");
    let (sets, _) = counted(&store, 0);
    assert_eq!(sets.of_roles(), whole.of_roles());
    let unused = unused(&sets.of_roles());
    assert!(unused.contains(&server("shop-press")), "{unused:?}");
    assert!(!unused.contains(&server("tracker")), "{unused:?}");
}

#[test]
fn a_count_that_nobody_waits_for_ends_with_nothing_between_any_two_pages() {
    let store = stored(&of_three_runs(), false);
    let mut asked = 0_usize;
    let all = Sets::counted(&store.reader(), minute(5), &mut || {
        asked += 1;
        true
    });
    assert!(all.expect("the store in memory reads").is_some());
    assert!(asked > 3, "{asked}");
    for most in 0..asked {
        let mut left = most;
        let none = Sets::counted(&store.reader(), minute(5), &mut || {
            let goes_on = left > 0;
            left = left.saturating_sub(1);
            goes_on
        });
        assert_eq!(none.expect("the store in memory reads"), None, "{most}");
    }
}

#[test]
fn the_two_reads_are_of_every_kind_that_is_counted() {
    let two = window::STARTS.iter().chain(&window::USES);
    let two: BTreeSet<&str> = two.copied().collect();
    assert_eq!(two, KINDS.iter().copied().collect());
}
