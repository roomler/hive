//! The rules in force as the daemon asks them: no rule answers a session but where the person
//! confirmed it, and what nobody can place is the person's.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use hive_core::event::tool::ToolClass;
use hive_core::event::workspace::Folder;
use hive_core::id::ProjectId;
use hive_core::time::Duration;
use hive_registry::kinds::inbox::Claim;

use super::super::confirm::in_force::{Asker, InForce, Sessions};
use super::super::confirm::list::{Found, List, ListedFolder, Project};
use super::super::confirm::place::{Given, Stop, Where};
use super::super::confirm::{Declared, compare};
use super::super::due::Take;
use super::super::item::Entry;
use super::super::rules::{Call, Case, Decision, Form, Guard, Pattern, ProjectAt, Reach, Spelled};
use super::*;

fn project(n: u8) -> ProjectId {
    ProjectId::new(at(0), random(9, n))
}

/// The project `n` at a path: at the top, or below the project 1.
fn stands(n: u8, path: &str) -> ProjectAt {
    ProjectAt {
        path: path.to_owned(),
        project: project(n),
        parent: path.contains('/').then(|| project(1)),
    }
}

/// The projects `clients` and `clients/shop`, and `tools` beside them.
fn tree() -> Vec<ProjectAt> {
    vec![
        stands(1, "clients"),
        stands(2, "clients/shop"),
        stands(3, "tools"),
    ]
}

fn spelled(name: &str, holds_in: Reach, form: Form) -> Spelled {
    Spelled {
        name: name.parse().expect("a name"),
        file: "inbox.toml".to_owned(),
        project: None,
        names: Vec::new(),
        holds_in,
        form,
    }
}

fn patterns(pattern: &str) -> Vec<Pattern> {
    vec![Pattern::new(pattern).expect("a pattern")]
}

fn yes(pattern: &str) -> Form {
    Form::Yes {
        classes: vec![ToolClass::Execute],
        patterns: patterns(pattern),
        also: Vec::new(),
    }
}

fn after(minutes: u64) -> Form {
    Form::Recommended {
        kinds: vec!["question".to_owned()],
        after: Duration::from_millis(minutes * 60_000).expect("a wait"),
    }
}

/// A yes to cargo everywhere, a take after thirty minutes in the project 1 and those under it, and a
/// rule that asks about a publish.
fn rules() -> Vec<Spelled> {
    let asks = Form::Ask {
        classes: Vec::new(),
        patterns: patterns("cargo publish*"),
        consequences: Vec::new(),
    };
    vec![
        spelled("tests", Reach::Everywhere, yes("cargo*")),
        spelled(
            "later",
            Reach::Projects(vec![project(1), project(2)]),
            after(30),
        ),
        spelled("never", Reach::Everywhere, asks),
    ]
}

/// The rules over the tree, each project in a folder of its own.
fn list() -> List {
    let folder = |at: &ProjectAt| ListedFolder {
        node: None,
        folder: format!("/work/{}", at.path),
        stands: true,
        repository: None,
    };
    List {
        projects: (tree().into_iter())
            .map(|at| Project {
                folders: vec![folder(&at)],
                others: Vec::new(),
                at,
            })
            .collect(),
        rules: rules(),
    }
}

/// The rules in force where the person confirmed what stands, with what stops them.
fn stopped_by(stopped: &BTreeMap<ProjectId, Stop>) -> InForce {
    in_force(stopped, &[])
}

/// The same where the project files say `claims`.
fn in_force(stopped: &BTreeMap<ProjectId, Stop>, claims: &[Claim]) -> InForce {
    let declared = Declared {
        list: &list(),
        projects: &tree(),
        given: &Given::new(&list(), claims, &|_| None),
        reads: true,
        stopped,
        moved: &BTreeSet::new(),
        asked: &[],
    };
    compare(&list(), &BTreeMap::new(), declared).in_force
}

fn confirmed() -> InForce {
    stopped_by(&BTreeMap::new())
}

/// A session in the folder of the project `n`, which lies at `path`.
fn place_of(n: u8, path: &str) -> Where {
    let folder = PathBuf::from(format!("/work/{path}"));
    Where {
        folder: folder.clone(),
        declares: Some((folder, project(n))),
        gits: Vec::new(),
    }
}

/// What a rule answers to a call of the shell that a session of the project `run` makes, and how often
/// its place was asked.
fn answered_at(rules: &InForce, run: u8, place: Option<Where>, command: &str) -> (Decision, u32) {
    let kind: NeedsYouKind = serde_json::from_value(json!({
        "kind": "permission",
        "request": event_id(0, 77),
    }))
    .expect("a kind");
    let case = Case {
        kind: &kind,
        raised_at: at(0),
        recommended: None,
        call: Some(Call {
            tool: "Bash",
            class: Some(&ToolClass::Execute),
            asked: Some(command),
        }),
        // Who asks names the project, and what stands here is not looked at.
        projects: &[project(3)],
        reached: true,
        aside: false,
    };
    let times = Cell::new(0);
    let asker = Asker {
        run: project(run),
        at: &|| {
            times.set(times.get() + 1);
            place.clone()
        },
        found: &|_| None,
    };
    let said = rules.decide(&case, &asker, at(0));
    (said, times.get())
}

#[test]
fn a_rule_answers_a_session_only_in_the_place_that_the_person_confirmed() {
    let rules = confirmed();
    let shop = || Some(place_of(2, "clients/shop"));
    let (said, _) = answered_at(&rules, 2, shop(), "cargo test");
    assert!(
        matches!(&said, Decision::Now { rule, .. } if rule.as_str() == "tests"),
        "the premise: {said:?}"
    );
    let copied = Where {
        folder: "/tmp/copy".into(),
        declares: Some(("/tmp/copy".into(), project(2))),
        gits: Vec::new(),
    };
    for (why, run, place) in [
        ("nobody can tell where it asks", 2, None),
        (
            "it asks in a folder that the person never saw",
            2,
            Some(copied),
        ),
        ("it asks in the folder of another project", 3, shop()),
    ] {
        let (said, _) = answered_at(&rules, run, place, "cargo test");
        assert_eq!(
            said,
            Decision::Person(Guard::Place),
            "{why}, and a rule answers it"
        );
    }
    let (said, _) = answered_at(&rules, 9, shop(), "cargo test");
    assert!(
        matches!(said, Decision::Person(_)),
        "its run is of no project of the list, and a rule answers it: {said:?}"
    );
    // The file of another project names the folder as well.
    let names = |n: u8| Claim {
        file: format!("/files/{n}/.hive/project.toml"),
        checkout: Some(format!("/files/{n}").into()),
        project: project(n),
        path: format!("files/{n}"),
        folders: vec![(None, Folder::new("/work/clients/shop").expect("a folder"))],
    };
    let of_two = in_force(&BTreeMap::new(), &[names(2), names(9)]);
    let (said, _) = answered_at(&of_two, 2, shop(), "cargo test");
    assert_eq!(said, Decision::Person(Guard::Place), "whose folder it is");
    let stop = Stop {
        not_loaded: Some("/work/clients".to_owned()),
        ..Stop::default()
    };
    let above = stopped_by(&BTreeMap::from([(project(1), stop)]));
    let (said, _) = answered_at(&above, 2, shop(), "cargo test");
    assert!(
        matches!(said, Decision::Person(_)),
        "the folder of the project above it does not load, and a rule answers: {said:?}"
    );
}

/// A look at the disk for each call that no rule answers would hold up the session for nothing.
#[test]
fn the_place_is_asked_only_where_a_rule_would_answer() {
    let rules = confirmed();
    let shop = || Some(place_of(2, "clients/shop"));
    let (said, times) = answered_at(&rules, 2, shop(), "git push");
    assert_eq!((said, times), (Decision::Person(Guard::NoRule), 0));
    let (said, times) = answered_at(&rules, 2, shop(), "cargo publish");
    assert!(
        matches!(&said, Decision::Person(Guard::Ask(rule)) if rule.as_str() == "never"),
        "{said:?}"
    );
    assert_eq!(times, 0);
    let (_, times) = answered_at(&rules, 2, shop(), "cargo test");
    assert_eq!(times, 1);
}

/// The sessions as a test gives them: one project and one place for each, from when on the daemon lets a
/// rule take anything, and how often the place was asked.
struct Of {
    run: Option<ProjectId>,
    place: Option<Where>,
    lets: Option<Timestamp>,
    asked: Cell<u32>,
}

impl Of {
    fn new(run: Option<u8>, place: Option<Where>) -> Self {
        Self {
            run: run.map(project),
            place,
            lets: Some(at(0)),
            asked: Cell::new(0),
        }
    }
}

impl Sessions for Of {
    fn project_of(&self, _run: RunId) -> Option<ProjectId> {
        self.run
    }

    fn asks_at(&self, _entry: &Entry) -> Option<Where> {
        self.asked.set(self.asked.get() + 1);
        self.place.clone()
    }

    fn found(&self, _folder: &Path) -> Option<Found> {
        None
    }

    fn earliest(&self, _take: &Take) -> Option<Timestamp> {
        self.lets
    }
}

/// The inbox with the question 1 of the launched session 1, asked at the start.
fn asked() -> Inbox {
    inbox_of(&[
        launched(0, 1),
        raised(0, 1, At::Session(1), question(), None),
    ])
}

#[test]
fn a_recommendation_is_taken_only_for_a_session_in_a_confirmed_place() {
    let rules = confirmed();
    let inbox = asked();
    let entry = inbox.entry(item(1)).expect("the item");
    let shop = Of::new(Some(2), Some(place_of(2, "clients/shop")));
    let take = Take {
        item: item(1),
        rule: "later".parse().expect("a name"),
        project: None,
        choice: 0,
    };
    assert_eq!(
        rules.take_of(&inbox, &entry, &shop, at(0)),
        Some((at(30), take.clone())),
        "the timer is set from the raise"
    );
    assert_eq!(
        rules.takes(&inbox, &shop, at(30)),
        std::slice::from_ref(&take)
    );
    assert_eq!(rules.wait(&take), Duration::from_millis(1_800_000).ok());

    let elsewhere = Where {
        folder: "/tmp/copy".into(),
        ..place_of(2, "clients/shop")
    };
    for (why, sessions) in [
        (
            "nobody knows the project of its run",
            Of::new(None, Some(place_of(2, "clients/shop"))),
        ),
        ("nobody can tell where it asked", Of::new(Some(2), None)),
        (
            "it asked in a folder that the person never saw",
            Of::new(Some(2), Some(elsewhere)),
        ),
        (
            "the rule does not hold in its project",
            Of::new(Some(3), Some(place_of(3, "tools"))),
        ),
    ] {
        assert_eq!(rules.takes(&inbox, &sessions, at(30)), [], "{why}");
        assert_eq!(
            rules.take_of(&inbox, &entry, &sessions, at(0)),
            None,
            "{why}"
        );
    }
}

/// A rule that holds everywhere holds for an item of Hive itself too, but no session asks there, and
/// the person confirmed the projects of the list alone.
#[test]
fn no_rule_takes_what_no_session_asked() {
    let mut list = list();
    list.rules[1].holds_in = Reach::Everywhere;
    let declared = Declared {
        list: &list,
        projects: &tree(),
        given: &Given::default(),
        reads: true,
        stopped: &BTreeMap::new(),
        moved: &BTreeSet::new(),
        asked: &[],
    };
    let rules = compare(&list, &BTreeMap::new(), declared).in_force;
    let shop = Of::new(Some(2), Some(place_of(2, "clients/shop")));
    assert_eq!(rules.takes(&asked(), &shop, at(30)).len(), 1, "the premise");
    let of_hive = raised(0, 1, At::Installation, question(), None);
    // The item of a run whose session nobody knows.
    let mut of_a_run: Value =
        serde_json::from_str(&raised(0, 1, At::Session(1), question(), None)).expect("an event");
    of_a_run["agent"] = Value::Null;
    of_a_run["session"] = Value::Null;
    for text in [of_hive, of_a_run.to_string()] {
        let inbox = inbox_of(&[launched(0, 1), text]);
        assert_eq!(rules.takes(&inbox, &shop, at(30)), []);
        let entry = inbox.entry(item(1)).expect("the item");
        assert_eq!(entry.session, None, "the premise");
        assert_eq!(rules.take_of(&inbox, &entry, &shop, at(0)), None);
    }
}

/// Two checkouts of a project may each declare a rule of one name. The daemon leaves the person the time
/// of the one that waits longer, since a take names its rule and the project alone.
#[test]
fn the_wait_of_a_take_is_the_longest_of_the_rules_of_its_name() {
    let take = Take {
        item: item(1),
        rule: "later".parse().expect("a name"),
        project: Some(project(1)),
        choice: 0,
    };
    for minutes in [10, 45] {
        let mut list = list();
        list.rules[1].project = Some(project(1));
        let beside = Spelled {
            file: "beside/inbox.toml".to_owned(),
            form: after(minutes),
            ..list.rules[1].clone()
        };
        list.rules.push(beside);
        let declared = Declared {
            list: &list,
            projects: &tree(),
            given: &Given::default(),
            reads: true,
            stopped: &BTreeMap::new(),
            moved: &BTreeSet::new(),
            asked: &[],
        };
        let rules = compare(&list, &BTreeMap::new(), declared).in_force;
        assert_eq!(rules.names().len(), 4, "both are in force");
        let longest = Duration::from_millis(minutes.max(30) * 60_000);
        assert_eq!(rules.wait(&take), longest.ok());
    }
}

/// The daemon looks at each waiting item at every tick.
#[test]
fn the_place_of_an_item_is_asked_once_its_wait_has_passed() {
    let rules = confirmed();
    let shop = Of::new(Some(2), Some(place_of(2, "clients/shop")));
    assert_eq!(rules.takes(&asked(), &shop, at(29)), []);
    assert_eq!(shop.asked.get(), 0, "the disk is asked at every tick");
    assert_eq!(rules.takes(&asked(), &shop, at(30)).len(), 1);
    assert_eq!(shop.asked.get(), 1);
}

/// The daemon gives the person time to see an item, also where its hook dated it back. A rule waits for
/// that as well, and an item that expires before is not taken.
#[test]
fn a_rule_takes_nothing_before_the_daemon_lets_it() {
    let rules = confirmed();
    let lets = |lets: Option<i64>| Of {
        lets: lets.map(at),
        ..Of::new(Some(2), Some(place_of(2, "clients/shop")))
    };
    let takes_at = |deadline: Option<i64>, sessions: &Of| {
        let inbox = inbox_of(&[
            launched(0, 1),
            raised(0, 1, At::Session(1), question(), deadline),
        ]);
        let entry = inbox.entry(item(1)).expect("the item");
        let take = rules.take_of(&inbox, &entry, sessions, at(0));
        take.map(|(at, _)| at)
    };
    let later = lets(Some(45));
    assert_eq!(rules.takes(&asked(), &later, at(44)), []);
    assert_eq!(later.asked.get(), 0, "the disk is asked at every tick");
    assert_eq!(rules.takes(&asked(), &later, at(45)).len(), 1);
    assert_eq!(takes_at(None, &later), Some(at(45)));
    assert_eq!(takes_at(None, &lets(Some(10))), Some(at(30)));
    assert_eq!(takes_at(Some(46), &later), Some(at(45)));
    assert_eq!(
        takes_at(Some(45), &later),
        None,
        "it expires before the rule may take it"
    );
    let never = lets(None);
    assert_eq!(takes_at(None, &never), None);
    assert_eq!(rules.takes(&asked(), &never, at(60)), []);
}

#[test]
fn the_rules_in_force_are_told_by_their_names_and_projects() {
    let rules = confirmed();
    let names: Vec<&str> = rules.names().iter().map(|name| name.as_str()).collect();
    assert_eq!(names, ["tests", "later", "never"]);
    let holds = |rule: usize, n: u8| rules.holds(&self::rules()[rule], project(n));
    assert_eq!([1, 2, 3].map(|n| holds(1, n)), [true, true, false]);
    assert_eq!([1, 2, 3].map(|n| holds(2, n)), [true; 3]);
    let mut other = self::rules().swap_remove(0);
    other.form = yes("git*");
    assert!(
        !rules.holds(&other, project(2)),
        "the file says it with other words now, and those are not in force"
    );
}

/// The wait of a rule begins anew where the rules in force change, and where a project comes under
/// another one.
#[test]
fn the_same_rules_over_the_same_projects_say_the_same() {
    let confirmed = confirmed();
    assert!(confirmed.says_the_same(&self::confirmed()));
    assert!(!confirmed.says_the_same(&InForce::default()));
    let mut moved = tree();
    moved[2].parent = Some(project(1));
    let declared = Declared {
        list: &list(),
        projects: &moved,
        given: &Given::default(),
        reads: false,
        stopped: &BTreeMap::new(),
        moved: &BTreeSet::new(),
        asked: &[],
    };
    let asks = |declared| compare(&list(), &BTreeMap::new(), declared).in_force;
    let under = asks(declared);
    let beside = asks(Declared {
        projects: &tree(),
        ..declared
    });
    assert_eq!(under.names(), beside.names(), "the premise");
    assert!(!under.says_the_same(&beside));
}
