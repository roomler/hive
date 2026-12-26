use std::path::{Path, PathBuf};

use super::*;
use crate::file::{FilePath, Memory};
use crate::kind::Kinds;
use crate::problem::Severity;
use crate::registry::load;

// Ledger: definition: swarm

/// The swarm of the page, with every key.
const DELIVERY: &str = r"name: delivery
description: Builds a feature.
coordinator: { role: coordinator }
workers:
  - { role: researcher, max: 3, hosting: in-session }
  - { role: developer, max: 3, hosting: own-session, isolation: worktree }
  - { role: tester, max: 1 }
verify:
  - { role: reviewer, on: developer.done, harness: other-family }
limits: { depth: 3, concurrent: 5, workers: 60, budget_usd: 40, wall_clock: 90m }
messages: { waiting: 20, exchanged: 10 }
";

/// The least that a file says.
const SMALL: &str = "coordinator: { role: lead }\nworkers: [{ role: writer, max: 1 }]\n";

fn home() -> Root {
    Root::Home(PathBuf::from("home"))
}

fn repository() -> Root {
    Root::Repository(PathBuf::from("app"))
}

/// The least that a file of the role `writer` says for a worker that changes nothing.
const READS: &str = "---\ntools: [read]\n---\n";

/// The snapshot of files, each below its root.
fn loaded(files: &[(Root, &str, &str)]) -> Snapshot {
    let memory = Memory::new();
    for (root, file, text) in files {
        memory.write(&root.folder().join(Path::new(file)), text.as_bytes());
    }
    load(
        &Kinds::new().with(RoleKind).with(SwarmKind),
        &[home(), repository()],
        &memory,
    )
}

/// The swarm of one file of the home, beside roles that change nothing. It has no problem.
fn swarm(text: &str) -> SwarmDefinition {
    let mut files = vec![(home(), "swarms/delivery.yaml", text)];
    for file in ["roles/writer.md", "roles/tester.md", "roles/developer.md"] {
        files.push((home(), file, READS));
    }
    let snapshot = loaded(&files);
    assert_eq!(snapshot.problems(), &[], "{text}");
    let path = FilePath::new("swarms/delivery.yaml").unwrap_or_else(|| panic!("a path"));
    match snapshot.find::<SwarmKind>(&Origin::Root(home()), &path) {
        Some(loaded) => loaded.definition.clone(),
        None => panic!("the swarm did not load"),
    }
}

/// The line, the column and the code of each problem of one file of the home, which gives no swarm.
fn said(text: &str) -> Vec<(u32, u32, Code)> {
    let snapshot = loaded(&[(home(), "swarms/delivery.yaml", text)]);
    assert!(snapshot.all::<SwarmKind>().is_empty(), "{text}");
    let problems = snapshot.problems().iter();
    problems
        .map(|problem| (problem.line, problem.column, problem.code))
        .collect()
}

/// The place, the code and the message of the one problem of a file of the home, which gives no swarm.
fn message(text: &str) -> (u32, u32, Code, String) {
    let snapshot = loaded(&[(home(), "swarms/delivery.yaml", text)]);
    assert!(snapshot.all::<SwarmKind>().is_empty(), "{text}");
    let [problem] = snapshot.problems() else {
        panic!("{text}: {:?}", snapshot.problems());
    };
    let message = problem.message.clone();
    (problem.line, problem.column, problem.code, message)
}

/// The swarm of the page with one text of it replaced.
fn with(old: &str, new: &str) -> String {
    assert_eq!(DELIVERY.matches(old).count(), 1, "{old}");
    DELIVERY.replace(old, new)
}

/// The problems of the swarm of the page with one text of it replaced.
fn said_of(old: &str, new: &str) -> Vec<(u32, u32, Code)> {
    said(&with(old, new))
}

fn role(name: &str) -> RoleName {
    name.parse().unwrap_or_else(|_| panic!("a role"))
}

#[test]
fn a_swarm_loads_with_every_key() {
    let swarm = swarm(DELIVERY);
    assert_eq!(swarm.name.as_str(), "delivery");
    assert_eq!(swarm.description.as_deref(), Some("Builds a feature."));
    assert_eq!(swarm.coordinator, role("coordinator"));
    let worker = |name, max, hosting, worktree| Worker {
        role: role(name),
        max,
        hosting,
        worktree,
    };
    assert_eq!(
        swarm.workers,
        [
            worker("researcher", 3, Some(Hosting::InSession), false),
            worker("developer", 3, Some(Hosting::OwnSession), true),
            worker("tester", 1, None, false),
        ]
    );
    assert_eq!(swarm.verify.len(), 1);
    assert_eq!(swarm.verify[0].by, role("reviewer"));
    assert_eq!(swarm.verify[0].on, role("developer"));
    let harness = swarm.verify[0].harness.as_ref();
    assert_eq!(harness.map(HarnessName::as_str), Some("other-family"));
    assert_eq!(
        swarm.limits,
        Limits {
            depth: 3,
            concurrent: 5,
            workers: 60,
            budget: Money::from_dollars("40").ok(),
            wall_clock: limit_of("90m").unwrap_or_else(|| panic!("a length")),
        }
    );
    assert_eq!(swarm.messages.waiting, Some(20));
    assert_eq!(swarm.messages.exchanged, Some(10));
}

#[test]
fn what_a_file_leaves_out_is_bounded_and_the_budget_is_not_made_up() {
    let swarm = swarm(SMALL);
    assert_eq!(swarm.name.as_str(), "delivery");
    assert_eq!(
        swarm.limits,
        Limits {
            depth: 2,
            concurrent: 3,
            workers: 40,
            budget: None,
            wall_clock: limit_of("8h").unwrap_or_else(|| panic!("a length")),
        }
    );
    assert_eq!(swarm.messages.waiting, None);
    assert_eq!(swarm.messages.exchanged, None);
}

#[test]
fn a_number_is_held_to_what_any_run_may_have() {
    for (key, old, most, at) in [
        ("depth", "depth: 3", DEPTH_MOST, (10, 11)),
        ("concurrent", "concurrent: 5", CONCURRENT_MOST, (10, 21)),
        ("workers", "workers: 60", WORKERS_MOST, (10, 36)),
        ("waiting", "waiting: 20", MESSAGES_MOST, (11, 13)),
        ("exchanged", "exchanged: 10", MESSAGES_MOST, (11, 26)),
    ] {
        for wrong in [0, most + 1, u32::MAX] {
            let text = with(old, &format!("{key}: {wrong}"));
            assert_eq!(said(&text), [(at.0, at.1, Code::WrongValue)], "{text}");
        }
        swarm(&with(old, &format!("{key}: {most}")));
        // The roles of the page have up to three at once, so one at once in all is a warning.
        if key != "concurrent" {
            swarm(&with(old, &format!("{key}: 1")));
        }
        // No number is read as none.
        for wrong in ["-1", "2.5", "many", "4294967296"] {
            let text = with(old, &format!("{key}: {wrong}"));
            let said = said(&text);
            assert_eq!(said.len(), 1, "{text}");
            assert_eq!((said[0].0, said[0].2), (at.0, Code::WrongValue), "{text}");
        }
    }
    for wrong in [0, CONCURRENT_MOST + 1] {
        let text = with(
            "role: tester, max: 1",
            &format!("role: tester, max: {wrong}"),
        );
        assert_eq!(said(&text), [(7, 21, Code::WrongValue)]);
    }
}

#[test]
fn a_role_has_a_most_and_stands_once() {
    let missing = said_of("role: tester, max: 1", "role: tester");
    assert_eq!(missing.len(), 1);
    assert_eq!((missing[0].0, missing[0].2), (7, Code::MissingKey));
    assert_eq!(
        said_of("role: tester", "role: developer"),
        [(7, 7, Code::DuplicateName)]
    );
    assert_eq!(
        said("coordinator: { role: lead }\nworkers: []\n"),
        [(2, 1, Code::WrongValue)]
    );
    let none = said("coordinator: { role: lead }\n");
    assert_eq!(none.len(), 1);
    assert_eq!(none[0].2, Code::MissingKey);
    let nobody = said("workers: [{ role: writer, max: 1 }]\n");
    assert_eq!(nobody.len(), 1);
    assert_eq!(nobody[0].2, Code::MissingKey);
}

/// What a person writes first and most, with the words that they get: the key, what stands there, what has to,
/// and a line that would do.
#[test]
fn a_usual_slip_is_said_with_a_line_that_would_do() {
    let lead = "coordinator: { role: lead }\n";
    let least = format!("{lead}workers: [{{ role: writer, max: 1 }}]\n");
    let coordinator = "has to be its role in braces: `coordinator: { role: coordinator }`";
    let list =
        "has to be a list with an entry for each role: `workers: [{ role: writer, max: 3 }]`";
    let entry = "has to be a role and its `max` in braces: `- { role: writer, max: 3 }`";
    let check = "has to be the role that checks and what it checks, in braces: `- { role: reviewer, on: writer.done }`";
    let role = "has to be the name of one role, in quotes where it is a number: `role: writer`";
    let on = "has to be one role of `workers` and `.done`: `on: writer.done`";
    let max = "has to be a whole number without quotes: `max: 3`";
    let limits =
        "has to be one or more limits in braces: `limits: { concurrent: 3, budget_usd: 40 }`";
    let messages =
        "has to be one or both of its bounds in braces: `messages: { waiting: 20, exchanged: 10 }`";
    let workers = |text: &str| format!("{lead}workers: {text}\n");
    let more = |text: &str| format!("{least}{text}\n");
    for (text, line, begins, ends) in [
        (
            "coordinator: heron\nworkers: [{ role: writer, max: 1 }]\n".to_owned(),
            1,
            "`coordinator` is a text here",
            coordinator,
        ),
        (
            "coordinator: [heron]\nworkers: [{ role: writer, max: 1 }]\n".to_owned(),
            1,
            "`coordinator` is a list here",
            coordinator,
        ),
        (
            format!("name: [heron]\n{least}"),
            1,
            "`name` is a list here",
            "has to be the name of the file without `.yaml`, in quotes where it is a number: `name: delivery`",
        ),
        (
            format!("description: [heron, 7]\n{least}"),
            1,
            "`description` is a list here",
            "has to be one line of text, in quotes where it is a number: `description: Plans, writes and reviews a change`",
        ),
        (
            "coordinator: { role: [heron] }\nworkers: [{ role: writer, max: 1 }]\n".to_owned(),
            1,
            "`role` is a list here",
            role,
        ),
        (
            workers("[{ role: { name: heron }, max: 1 }]"),
            2,
            "`role` is a mapping here",
            role,
        ),
        // YAML would make another name of a number.
        (
            workers("[{ role: 007, max: 1 }]"),
            2,
            "`role` is a number here",
            role,
        ),
        (
            more("verify: [{ role: heron, on: writer.done, harness: [heron] }]"),
            3,
            "`harness` is a list here",
            "has to be the name of one harness, or `other-family`: `harness: other-family`",
        ),
        (workers("heron"), 2, "`workers` is a text here", list),
        (workers("7"), 2, "`workers` is a number here", list),
        (
            workers("{ role: heron, max: 7 }"),
            2,
            "`workers` is a mapping here",
            list,
        ),
        (
            workers("[heron]"),
            2,
            "an entry of `workers` is a text here",
            entry,
        ),
        (
            workers("\n  - heron\n  - { role: writer, max: 1 }"),
            3,
            "an entry of `workers` is a text here",
            entry,
        ),
        (
            workers("\n  - { role: writer, max: 1 }\n  -"),
            4,
            "an entry of `workers` is empty here",
            entry,
        ),
        (
            workers("[{ role: heron, max: \"7\" }]"),
            2,
            "`max` is a text here",
            max,
        ),
        (
            workers("[{ role: heron, max: -7 }]"),
            2,
            "`max` is a number below 0 here",
            max,
        ),
        (
            workers("[{ role: heron, max: 7.5 }]"),
            2,
            "`max` is no whole number here",
            max,
        ),
        (
            workers("[{ role: heron, max: true }]"),
            2,
            "`max` is `true` or `false` here",
            max,
        ),
        (
            workers("[{ role: heron, max: 7777777777 }]"),
            2,
            "`max` is a number that is far too large here",
            max,
        ),
        (
            more("verify: { role: heron, on: writer.done }"),
            3,
            "`verify` is a mapping here",
            "has to be a list with an entry for each check: `verify: [{ role: reviewer, on: writer.done }]`",
        ),
        (
            more("verify: [heron]"),
            3,
            "an entry of `verify` is a text here",
            check,
        ),
        (
            more("verify: [{ role: heron, on: [writer.done] }]"),
            3,
            "`on` is a list here",
            on,
        ),
        (more("limits: 7"), 3, "`limits` is a number here", limits),
        (
            more("limits:\n  - depth: 2"),
            4,
            "`limits` is a list here",
            limits,
        ),
        (
            more("limits:\n  workers: \"7\""),
            4,
            "`limits.workers` is a text here",
            "has to be a whole number without quotes: `limits: { workers: 40 }`",
        ),
        (
            more("messages: heron"),
            3,
            "`messages` is a text here",
            messages,
        ),
    ] {
        let (at, _, code, message) = message(&text);
        assert_eq!((at, code), (line, Code::WrongValue), "{text}: {message}");
        assert_eq!(message, format!("{begins}, and {ends}"), "{text}");
        for value in ["heron", "7"] {
            assert!(!message.contains(value), "{message}");
        }
    }
}

/// Each line that a message shows does what it says.
#[test]
fn the_line_of_an_example_loads() {
    let text = "description: Plans, writes and reviews a change\ncoordinator: { role: coordinator }\nworkers:\n  - { role: writer, max: 3 }\nverify:\n  - { role: reviewer, on: writer.done, harness: other-family }\nlimits: { concurrent: 3, budget_usd: 40 }\nmessages: { waiting: 20, exchanged: 10 }\n";
    assert_eq!(swarm(text).verify.len(), 1);
    let line = "coordinator: { role: coordinator }\nworkers: [{ role: writer, max: 3 }]\nverify: [{ role: reviewer, on: writer.done }]\nlimits: { workers: 40 }\n";
    assert_eq!(swarm(line).workers.len(), 1);
}

#[test]
fn a_key_with_nothing_behind_it_is_a_key_left_out() {
    let bare = swarm(SMALL);
    for more in [
        "limits:\n",
        "limits:\n  # depth: 3\n  # workers: 9\n",
        "limits: {}\n",
        "limits:\n  depth:\n  concurrent:\n  workers:\n  budget_usd:\n  wall_clock:\n",
        "verify:\n",
        "verify: []\n",
        "messages:\n",
        "messages:\n  waiting:\n  exchanged:\n",
        "name:\ndescription:\n",
    ] {
        assert_eq!(swarm(&format!("{SMALL}{more}")), bare, "{more}");
    }
    let hosted = SMALL.replace("max: 1", "max: 1, hosting: , isolation: ");
    assert_eq!(swarm(&hosted), bare);
    // One that a file has to write is missing then, from the mapping that begins at that line.
    for (text, line, key) in [
        (
            "coordinator:\nworkers: [{ role: writer, max: 1 }]\n",
            1,
            "coordinator",
        ),
        (
            "coordinator:\n  role:\nworkers: [{ role: writer, max: 1 }]\n",
            2,
            "role",
        ),
        ("coordinator: { role: lead }\nworkers:\n", 1, "workers"),
        (
            "coordinator: { role: lead }\nworkers:\n  - role:\n    max: 1\n",
            3,
            "role",
        ),
        (
            "coordinator: { role: lead }\nworkers:\n  - role: writer\n    max:\n",
            3,
            "max",
        ),
        (
            "coordinator: { role: lead }\nworkers: [{ role: writer, max: 1 }]\nverify:\n  - role: reviewer\n    on:\n",
            4,
            "on",
        ),
    ] {
        let (at, _, code, message) = message(text);
        assert_eq!((at, code), (line, Code::MissingKey), "{text}: {message}");
        assert_eq!(message, format!("missing field `{key}`"), "{text}");
    }
}

#[test]
fn a_worktree_and_a_check_need_a_session_of_their_own() {
    assert_eq!(
        said(&with(
            "max: 3, hosting: in-session",
            "max: 3, hosting: in-session, isolation: worktree"
        )),
        [(5, 54, Code::WrongValue)]
    );
    for on in [
        "researcher.done",
        "gardener.done",
        "developer",
        "developer.ended",
        ".done",
    ] {
        assert_eq!(
            said(&with("developer.done", on)),
            [(9, 23, Code::WrongValue)],
            "{on}"
        );
    }
    assert_eq!(
        said(&with("role: reviewer", "role: developer")),
        [(9, 7, Code::WrongValue)]
    );
    let twice = with(
        "limits:",
        "  - { role: reviewer, on: developer.done }\nlimits:",
    );
    assert_eq!(said(&twice), [(10, 5, Code::DuplicateName)]);
    // The same reviewer for another role, and another one for the same, are two checks.
    let both = with(
        "limits:",
        "  - { role: reviewer, on: tester.done }\n  - { role: auditor, on: developer.done }\nlimits:",
    );
    assert_eq!(swarm(&both).verify.len(), 3);
}

#[test]
fn the_budget_and_the_wall_clock_are_above_nothing() {
    assert_eq!(
        said_of("budget_usd: 40", "budget_usd: 0"),
        [(10, 49, Code::WrongValue)]
    );
    for wrong in ["0h", "8", "8 h", "1d", "h", "721h", "18446744073709551615h"] {
        assert_eq!(
            said_of("wall_clock: 90m", &format!("wall_clock: \"{wrong}\"")),
            [(10, 65, Code::WrongValue)],
            "{wrong}"
        );
    }
}

#[test]
fn the_wall_clock_goes_to_thirty_days() {
    let swarm = swarm(&with("wall_clock: 90m", "wall_clock: 720h"));
    assert_eq!(swarm.limits.wall_clock.as_millis(), WALL_CLOCK_MOST);
}

#[test]
fn no_message_repeats_a_value_of_the_file() {
    let text = "name: zebra\ncoordinator: { role: lead }\nworkers:\n  - { role: heron, max: 77 }\n  - { role: heron, max: 1, hosting: in-session, isolation: worktree }\nverify:\n  - { role: stork, on: otter.done }\nlimits: { depth: 88, wall_clock: 99x }\n";
    let snapshot = loaded(&[(home(), "swarms/delivery.yaml", text)]);
    assert_eq!(snapshot.problems().len(), 7, "{:?}", snapshot.problems());
    for problem in snapshot.problems() {
        for value in ["zebra", "heron", "stork", "otter", "77", "88", "99"] {
            assert!(!problem.message.contains(value), "{}", problem.message);
        }
    }
}

#[test]
fn the_name_is_that_of_the_file() {
    assert_eq!(
        said(&with("name: delivery", "name: other")),
        [(1, 1, Code::NameDiffers)]
    );
    for file in ["swarms/Delivery.yaml", "swarms/a.b.yaml", "swarms/con.yaml"] {
        let snapshot = loaded(&[(home(), file, SMALL)]);
        let problems = snapshot.problems();
        assert_eq!(problems.len(), 1, "{file}");
        assert_eq!(problems[0].code, Code::WrongValue, "{file}");
    }
}

#[test]
fn hosting_is_that_of_the_file_and_then_that_of_the_role() {
    let hosted = |entry: &str, verify: &str, role: Option<&str>| {
        let text = format!(
            "coordinator: {{ role: lead }}\nworkers: [{{ role: writer, max: 1{entry} }}]\n{verify}"
        );
        let mut files = vec![(home(), "swarms/delivery.yaml", text.as_str())];
        let front = role.map(|hosting| format!("---\ntools: [read]\n{hosting}\n---\n"));
        if let Some(front) = &front {
            files.push((home(), "roles/writer.md", front));
        }
        let snapshot = loaded(&files);
        // A role without a file is a warning, and no more.
        assert_eq!(
            snapshot.problems().len(),
            usize::from(role.is_none()),
            "{text}"
        );
        let origin = Origin::Root(home());
        let swarm = snapshot.all::<SwarmKind>()[0].definition.clone();
        let role = role_of(&snapshot, &origin, &swarm.workers[0].role);
        swarm.hosting(&swarm.workers[0], role)
    };
    let check = "verify: [{ role: reviewer, on: writer.done }]\n";
    let (inside, own) = (Hosting::InSession, Hosting::OwnSession);
    for (entry, verify, role, hosting) in [
        ("", "", None, own),
        ("", "", Some(""), own),
        ("", "", Some("hosting: in-session"), inside),
        ("", "", Some("hosting: own-session"), own),
        (
            ", hosting: in-session",
            "",
            Some("hosting: own-session"),
            inside,
        ),
        (
            ", hosting: own-session",
            "",
            Some("hosting: in-session"),
            own,
        ),
        (
            ", isolation: worktree",
            "",
            Some("hosting: in-session"),
            own,
        ),
        ("", check, Some("hosting: in-session"), own),
    ] {
        assert_eq!(
            hosted(entry, verify, role),
            hosting,
            "{entry} {verify} {role:?}"
        );
    }
}

#[test]
fn a_role_that_writes_beside_the_coordinator_is_a_warning() {
    let warned = |entry: &str, front: &str| {
        let front = format!("---\n{front}\n---\n");
        warnings(entry, Some(&front))
    };
    let warning = [(3, 5, SHARES_A_FOLDER.to_owned())];
    for (entry, front, wanted) in [
        ("", "tools: [read, write]", &warning[..]),
        // A role without `tools` may use what its harness allows.
        ("", "tier: fast", &warning),
        (", hosting: own-session", "hosting: in-session", &warning),
        ("", "tools: [read, execute]", &[]),
        ("", "tools: []", &[]),
        (", isolation: worktree", "tools: [write]", &[]),
        (", hosting: in-session", "tools: [write]", &[]),
        ("", "tools: [write]\nhosting: in-session", &[]),
    ] {
        assert_eq!(warned(entry, front), wanted, "{entry} {front}");
    }
}

/// The warnings of a swarm of a project with one role, which the home knows by this file.
fn warnings(entry: &str, role: Option<&str>) -> Vec<(u32, u32, String)> {
    let text =
        format!("coordinator: {{ role: lead }}\nworkers:\n  - {{ role: writer, max: 1{entry} }}\n");
    let mut files = vec![(repository(), "swarms/delivery.yaml", text.as_str())];
    files.extend(role.map(|role| (home(), "roles/writer.md", role)));
    let snapshot = loaded(&files);
    assert_eq!(snapshot.all::<SwarmKind>().len(), 1, "{text}");
    let problems = snapshot.problems().iter();
    problems
        .map(|problem| {
            assert_eq!(problem.severity, Severity::Warning);
            (problem.line, problem.column, problem.message.clone())
        })
        .collect()
}

#[test]
fn a_role_without_a_file_is_a_warning() {
    let warning = [(3, 5, NO_ROLE_FILE.to_owned())];
    assert_eq!(warnings("", None), warning);
    assert_eq!(warnings(", hosting: own-session", None), warning);
    for entry in [", isolation: worktree", ", hosting: in-session"] {
        assert_eq!(warnings(entry, None), []);
    }
}

#[test]
fn more_of_a_role_than_work_at_once_is_a_warning() {
    let warned = |max: u32, limits: &str| {
        let text = format!(
            "coordinator: {{ role: lead }}\nworkers:\n  - {{ role: writer, max: {max} }}\n{limits}"
        );
        let snapshot = loaded(&[
            (home(), "swarms/delivery.yaml", &text),
            (home(), "roles/writer.md", READS),
        ]);
        assert_eq!(snapshot.all::<SwarmKind>().len(), 1, "{text}");
        let problems = snapshot.problems().iter();
        problems
            .map(|problem| (problem.line, problem.column, problem.message.clone()))
            .collect::<Vec<_>>()
    };
    let warning = [(3, 21, ABOVE_CONCURRENT.to_owned())];
    let four = "limits: { concurrent: 4 }\n";
    assert_eq!(warned(CONCURRENT_MOST, ""), warning);
    assert_eq!(warned(CONCURRENT + 1, ""), warning);
    assert_eq!(warned(CONCURRENT, ""), []);
    assert_eq!(warned(5, four), warning);
    assert_eq!(warned(4, four), []);
}

#[test]
fn the_role_of_a_project_stands_before_that_of_the_home() {
    let files = [
        (home(), "roles/writer.md", "---\ndescription: home\n---\n"),
        (home(), "roles/tester.md", "---\ndescription: home\n---\n"),
        (
            repository(),
            "roles/writer.md",
            "---\ndescription: project\n---\n",
        ),
    ];
    let snapshot = loaded(&files);
    assert_eq!(snapshot.problems(), &[]);
    let of = |root: Root, name: &str| {
        let role = role_of(&snapshot, &Origin::Root(root), &role(name));
        role.and_then(|role| role.description.clone())
    };
    assert_eq!(of(repository(), "writer").as_deref(), Some("project"));
    assert_eq!(of(repository(), "tester").as_deref(), Some("home"));
    // A file of the home does not mean a role of a project.
    assert_eq!(of(home(), "writer").as_deref(), Some("home"));
    assert_eq!(of(repository(), "gardener"), None);
}

/// The check of a swarm holds each worker against the role that [`role_of`] gives, whatever stands in another
/// root and in whatever order the files of one stand.
#[test]
fn the_check_means_the_role_that_the_swarm_means() {
    let other = || Root::Repository(PathBuf::from("a-first"));
    let writes = "---\ntools: [write]\n---\n";
    let named = "---\nname: writer\ntools: [write]\n---\n";
    type Roles<'a> = &'a [(Root, &'a str)];
    let roles: [(Roles<'_>, Option<&str>); 6] = [
        (&[(repository(), READS), (home(), writes)], None),
        (
            &[(repository(), writes), (home(), READS)],
            Some(SHARES_A_FOLDER),
        ),
        (&[(home(), READS), (other(), writes)], None),
        (&[(home(), writes), (other(), READS)], Some(SHARES_A_FOLDER)),
        (&[(other(), READS)], Some(NO_ROLE_FILE)),
        (
            &[(repository(), named), (home(), READS)],
            Some(SHARES_A_FOLDER),
        ),
    ];
    for (roles, warning) in roles {
        let memory = Memory::new();
        let write = |root: &Root, file: &str, text: &str| {
            memory.write(&root.folder().join(Path::new(file)), text.as_bytes());
        };
        write(&repository(), "swarms/delivery.yaml", SMALL);
        for (root, text) in roles {
            write(root, "roles/writer.md", text);
        }
        let kinds = Kinds::new().with(RoleKind).with(SwarmKind);
        let snapshot = load(&kinds, &[home(), other(), repository()], &memory);
        let said: Vec<&str> = (snapshot.problems().iter())
            .map(|problem| problem.message.as_str())
            .collect();
        assert_eq!(said, Vec::from_iter(warning), "{roles:?}");
        let meant = role_of(&snapshot, &Origin::Root(repository()), &role("writer"));
        assert_eq!(
            meant.is_some_and(may_write),
            warning == Some(SHARES_A_FOLDER)
        );
        assert_eq!(meant.is_none(), warning == Some(NO_ROLE_FILE));
    }
}

#[test]
fn a_role_that_hive_ships_is_found_last() {
    let (project, home) = (Origin::Root(repository()), Origin::Root(home()));
    let other = Origin::Root(Root::Repository(PathBuf::from("other")));
    let shipped = Origin::Shipped;
    let all = [(&shipped, &1), (&other, &2), (&home, &3), (&project, &4)];
    assert_eq!(nearest(&project, &all), Some(&4));
    assert_eq!(nearest(&project, &all[..3]), Some(&3));
    assert_eq!(nearest(&project, &all[..2]), Some(&1));
    assert_eq!(nearest(&home, &all), Some(&3));
    assert_eq!(nearest(&project, &all[1..2]), None);
}

#[test]
fn hive_ships_no_swarm() {
    assert!(SwarmKind.shipped().is_empty());
}
