use std::path::{Path, PathBuf};

use super::*;
use crate::file::{FilePath, Memory};
use crate::kind::Kinds;
use crate::problem::Severity;
use crate::registry::load;

/// The rig check of the docs.
const RIG_CHECK: &str = r#"name: rig-check
at: run.before_start
takes: [plan]
gives: [verdict]
ladder:
  - script: "just rig-status --json"
limits: { timeout: 30s, on_fail: needs-you }
"#;

/// The second opinion of the docs.
const SECOND_OPINION: &str = r#"name: second-opinion
at: agent.says_done
when: { role: developer, paths: ["crates/media/**"] }
takes: [diff, brief]
gives: [findings]
ladder:
  - script: "cargo test -p media"
  - agent: { role: reviewer, harness: other-family, tier: deep }
limits: { budget_usd: 3, timeout: 20m }
"#;

/// The planner of the docs.
const PLANNER: &str = r"name: planner
at: run.before_start
takes: [request, trigger, project]
gives: [plan]
ladder:
  - code: plan.match
  - code: plan.preflight
  - agent: { role: planner, tier: deep, tools: [read, kb_search, ask_person], skills: [interview] }
limits: { budget_usd: 2, questions: 7 }
";

fn home() -> Root {
    Root::Home(PathBuf::from("home"))
}

fn repository() -> Root {
    Root::Repository(PathBuf::from("app"))
}

/// The snapshot of template files, each below its root.
fn loaded(files: &[(Root, &str, &str)]) -> Snapshot {
    let memory = Memory::new();
    for (root, file, text) in files {
        memory.write(&root.folder().join("templates").join(file), text.as_bytes());
    }
    load(
        &Kinds::new().with(TemplateKind),
        &[home(), repository()],
        &memory,
    )
}

/// The template of one file of the home, which has no problem.
fn template(file: &str, text: &str) -> TemplateDefinition {
    let snapshot = loaded(&[(home(), file, text)]);
    assert_eq!(snapshot.problems(), &[], "{text}");
    let path = FilePath::new(&format!("templates/{file}")).unwrap_or_else(|| panic!("a path"));
    match snapshot.find::<TemplateKind>(&Origin::Root(home()), &path) {
        Some(loaded) => loaded.definition.clone(),
        None => panic!("the template did not load"),
    }
}

/// The place, the code and the message of each problem of one file of the home.
fn said(text: &str) -> Vec<(u32, u32, Code, String)> {
    let snapshot = loaded(&[(home(), "check.yaml", text)]);
    let path = FilePath::new("templates/check.yaml").unwrap_or_else(|| panic!("a path"));
    assert_eq!(
        snapshot
            .find::<TemplateKind>(&Origin::Root(home()), &path)
            .is_none(),
        !snapshot.problems().is_empty(),
        "a file with a problem gives no template: {text}"
    );
    snapshot
        .problems()
        .iter()
        .map(|problem| {
            (
                problem.line,
                problem.column,
                problem.code,
                problem.message.clone(),
            )
        })
        .collect()
}

/// The line and the code of each problem of one file.
fn wrong(text: &str) -> Vec<(u32, Code)> {
    said(text)
        .into_iter()
        .map(|(line, _, code, _)| (line, code))
        .collect()
}

fn names(list: &[OutputName]) -> Vec<&str> {
    list.iter().map(OutputName::as_str).collect()
}

fn minutes(count: u64) -> Duration {
    Duration::from_millis(count * 60_000).unwrap_or_else(|error| panic!("{error:?}"))
}

#[test]
fn the_three_sketches_of_the_docs_load_with_what_they_say() {
    let rig = template("rig-check.yaml", RIG_CHECK);
    assert_eq!(rig.name.as_str(), "rig-check");
    assert_eq!(rig.at[0].as_str(), "run.before_start");
    assert_eq!(names(&rig.takes), ["plan"]);
    assert_eq!(names(&rig.gives), ["verdict"]);
    assert_eq!(
        rig.ladder,
        [Rung::Script(Script::Words {
            program: "just".to_owned(),
            arguments: vec!["rig-status".to_owned(), "--json".to_owned()],
        })]
    );
    assert_eq!(rig.limits.time.map(Duration::as_millis), Some(30_000));
    assert_eq!(rig.limits.on_fail, Some(OnFail::NeedsYou));
    assert_eq!(rig.limits.budget, None);
    assert_eq!(rig.setting, Setting::Default);

    let second = template("second-opinion.yaml", SECOND_OPINION);
    assert_eq!(
        second.when.role.as_ref().map(RoleName::as_str),
        Some("developer")
    );
    assert_eq!(second.when.paths[0].as_str(), "crates/media/**");
    assert_eq!(second.ladder.len(), 2);
    let reviewer = second.agent().unwrap_or_else(|| panic!("an agent"));
    assert_eq!(reviewer.role.as_str(), "reviewer");
    assert_eq!(
        reviewer.harness.as_ref().map(HarnessName::as_str),
        Some("other-family")
    );
    assert_eq!(reviewer.tier, Some(Tier::Deep));
    assert_eq!(reviewer.tools, None);
    assert_eq!(second.limits.budget.map(Money::micros), Some(3_000_000));
    assert_eq!(second.limits.time, Some(minutes(20)));
    assert_eq!(
        second.limits.on_fail_at(Some(&second.at[0])),
        OnFail::Refuse
    );

    let planner = template("planner.yaml", PLANNER);
    let code: Vec<&str> = planner
        .ladder
        .iter()
        .filter_map(|rung| match rung {
            Rung::Code(name) => Some(name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(code, ["plan.match", "plan.preflight"]);
    let agent = planner.agent().unwrap_or_else(|| panic!("an agent"));
    let tools = agent.tools.clone().unwrap_or_default();
    assert_eq!(tools.len(), 3);
    assert_eq!(tools[0], Tool::Class(ToolClass::Read));
    assert!(matches!(&tools[2], Tool::Toolbelt(name) if name.as_str() == "ask_person"));
    assert_eq!(planner.limits.questions, Some(7));
    // No use is without a limit of time, whatever the file leaves out.
    assert_eq!(planner.limits.time, None);
    assert_eq!(planner.time_at(planner.at.first()), minutes(60));
}

/// What a point may run, for every point: an agent on a point of minutes alone, a script on no
/// point of milliseconds, and code on every point.
#[test]
fn an_agent_on_a_hot_point_is_refused_at_its_line_with_the_line_of_the_point() {
    for (point, wait) in POINTS {
        let agent = format!(
            "at: {point}\nladder:\n  - code: a.b\n  - agent: {{ role: reviewer }}\nlimits: {{ budget_usd: 1 }}\n"
        );
        let found = said(&agent);
        if *wait == Wait::Minutes {
            assert_eq!(found, [], "{point}");
        } else {
            assert_eq!(found.len(), 1, "{point}: {found:?}");
            let (line, column, code, message) = &found[0];
            assert_eq!((*line, *column, *code), (4, 5, Code::WrongValue), "{point}");
            for part in ["`check`", "an agent", &format!("`{point}`"), "(line 1)"] {
                assert!(message.contains(part), "{point}: {message}");
            }
        }
        let script = format!("at: {point}\nladder:\n  - script: check\n");
        let refused = *wait == Wait::Milliseconds;
        assert_eq!(!said(&script).is_empty(), refused, "{point}");
        assert_eq!(
            said(&format!("at: {point}\nladder:\n  - code: a.b\n")),
            [],
            "{point}"
        );
    }
}

#[test]
fn a_hot_point_among_others_is_found_and_named_by_its_own_line() {
    let found = said(
        "ladder:\n  - agent: { role: reviewer }\nlimits: { budget_usd: 1 }\nat:\n  - run.before_start\n  - agent.says_done\n  - tool.before_call\n",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].0, found[0].2), (2, Code::WrongValue));
    assert!(
        found[0].3.contains("`tool.before_call` (line 7)"),
        "{}",
        found[0].3
    );
}

#[test]
fn points_are_known_and_written_once_and_may_be_left_out() {
    assert_eq!(template("check.yaml", "ladder: [{ code: a.b }]\n").at, []);
    assert_eq!(
        template(
            "check.yaml",
            "at: [run.before_start, agent.says_done]\nladder: [{ code: a.b }]\n"
        )
        .at
        .len(),
        2
    );
    let ladder = "ladder: [{ code: a.b }]\n";
    for (at, line) in [
        ("at: run.sometime\n", 1),
        ("at:\n  - run.before_start\n  - run.sometime\n", 3),
    ] {
        let found = said(&format!("{at}{ladder}"));
        assert_eq!(found.len(), 1, "{at}: {found:?}");
        assert_eq!((found[0].0, found[0].2), (line, Code::WrongValue), "{at}");
        assert!(!found[0].3.contains("sometime"), "{}", found[0].3);
    }
    assert_eq!(
        wrong(&format!(
            "at:\n  - run.before_start\n  - run.before_start\n{ladder}"
        )),
        [(3, Code::DuplicateName)]
    );
    assert_eq!(
        wrong(&format!("at: before the run\n{ladder}")),
        [(1, Code::WrongValue)]
    );
    assert_eq!(wrong(&format!("at: 3\n{ladder}")), [(1, Code::WrongValue)]);
}

#[test]
fn a_ladder_is_written_cheapest_first_with_an_agent_at_its_end() {
    let limits = "limits: { budget_usd: 1 }\n";
    let agent = "  - agent: { role: reviewer }\n";
    assert_eq!(
        wrong("ladder:\n  - code: a.b\n  - code: a.c\n  - script: x\n  - script: y\n"),
        []
    );
    assert_eq!(
        wrong("ladder:\n  - script: x\n  - code: a.b\n"),
        [(3, Code::WrongValue)]
    );
    for after in ["  - code: a.b\n", "  - script: x\n", agent] {
        assert_eq!(
            wrong(&format!("ladder:\n{agent}{after}{limits}")),
            [(3, Code::WrongValue)],
            "{after}"
        );
    }
    assert_eq!(wrong("ladder: []\n"), [(1, Code::WrongValue)]);
    assert_eq!(wrong("gives: [a]\n"), [(1, Code::MissingKey)]);
}

#[test]
fn a_rung_is_one_thing() {
    assert_eq!(wrong("ladder:\n  - {}\n"), [(2, Code::MissingKey)]);
    assert_eq!(
        wrong("ladder:\n  - { code: a.b, script: x }\n"),
        [(2, Code::WrongValue)]
    );
    assert_eq!(
        wrong("ladder:\n  - { code: a.b, shell: sh }\n"),
        [(2, Code::WrongValue)]
    );
    for code in ["match", "Plan.match", "plan.match.all", "plan."] {
        assert_eq!(
            wrong(&format!("ladder:\n  - code: {code}\n")),
            [(2, Code::WrongValue)],
            "{code}"
        );
    }
}

#[test]
fn a_script_has_no_shell_unless_the_file_asks_for_one() {
    let piped = "check | tee log";
    let found = said(&format!("ladder:\n  - script: \"{piped}\"\n"));
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].0, found[0].2), (2, Code::WrongValue));
    assert!(found[0].3.contains("`shell`"), "{}", found[0].3);
    assert!(!found[0].3.contains("tee"), "{}", found[0].3);
    for (written, shell) in [
        ("sh", Shell::Sh),
        ("bash", Shell::Bash),
        ("pwsh", Shell::Pwsh),
        ("cmd", Shell::Cmd),
    ] {
        let text = format!("ladder:\n  - script: \"{piped}\"\n    shell: {written}\n");
        assert_eq!(
            template("check.yaml", &text).ladder,
            [Rung::Script(Script::Shell {
                shell,
                text: piped.to_owned(),
            })]
        );
    }
    // The lines of a text reach the shell whole. `cmd` would run the first of them alone.
    let lines = |shell: &str| {
        format!("ladder:\n  - shell: {shell}\n    script: |\n      build\n      test\n")
    };
    assert_eq!(
        template("check.yaml", &lines("bash")).ladder,
        [Rung::Script(Script::Shell {
            shell: Shell::Bash,
            text: "build\ntest\n".to_owned(),
        })]
    );
    let found = said(&lines("cmd"));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].2, Code::WrongValue);
    assert!(found[0].3.contains("`&&`"), "{}", found[0].3);
    // It would run an empty first line, and end well.
    for ends in ["\\n", "\\r"] {
        let text = format!("ladder: [{{ shell: cmd, script: \"{ends}build\" }}]\n");
        assert_eq!(wrong(&text), [(1, Code::WrongValue)], "{ends}");
    }
    // `pwsh` would read its command from an input that is empty.
    for (shell, none) in [("pwsh", true), ("sh", false)] {
        let text = format!("ladder: [{{ shell: {shell}, script: \" - \" }}]\n");
        assert_eq!(wrong(&text).is_empty(), !none, "{shell}");
    }
    let one = "ladder:\n  - shell: cmd\n    script: |\n      build && test\n";
    template("check.yaml", one);
    assert_eq!(
        wrong("ladder:\n  - { script: x, shell: fish }\n"),
        [(2, Code::WrongValue)]
    );
    assert_eq!(
        wrong("ladder:\n  - { script: \" \", shell: sh }\n"),
        [(2, Code::WrongValue)]
    );
    assert_eq!(
        wrong("ladder:\n  - { script: \"a\\0b\", shell: sh }\n"),
        [(2, Code::WrongValue)]
    );
}

#[test]
fn an_agent_has_a_budget_and_nothing_else_has_one() {
    let agent = "ladder:\n  - agent: { role: reviewer }\n";
    assert_eq!(wrong(agent), [(2, Code::MissingKey)]);
    assert_eq!(
        wrong(&format!("{agent}limits: {{ budget_usd: 0 }}\n")),
        [(3, Code::WrongValue)]
    );
    assert_eq!(
        wrong("ladder:\n  - script: x\nlimits:\n  budget_usd: 1\n  questions: 2\n"),
        [(4, Code::WrongValue), (5, Code::WrongValue)]
    );
}

#[test]
fn the_agent_of_a_rung_is_read_whole() {
    let limits = "limits: { budget_usd: 1 }\n";
    let found = said(&format!(
        "ladder:\n  - agent:\n      role: reviewer\n      tier: huge\n      tools: [read, read, \"No Tool\"]\n      skills: [a, a]\n{limits}"
    ));
    let codes: Vec<(u32, Code)> = found
        .iter()
        .map(|(line, _, code, _)| (*line, *code))
        .collect();
    assert_eq!(
        codes,
        [
            (4, Code::UnknownTier),
            (5, Code::DuplicateName),
            (5, Code::WrongValue),
            (6, Code::DuplicateName),
        ]
    );
    for (_, _, _, message) in &found {
        assert!(
            !message.contains("huge") && !message.contains("No Tool"),
            "{message}"
        );
    }
    let none = template(
        "check.yaml",
        &format!("ladder:\n  - agent: {{ role: reviewer, tools: [] }}\n{limits}"),
    );
    assert_eq!(
        none.agent().and_then(|agent| agent.tools.clone()),
        Some(vec![])
    );
}

#[test]
fn every_use_has_a_time_that_its_point_can_wait() {
    let point = |text: &str| Point::try_from(text.to_owned()).expect("a point");
    let at = |at: Option<&str>, text: &str| {
        let at = at.map(point);
        template("check.yaml", text)
            .time_at(at.as_ref())
            .as_millis()
    };
    // At the point that the file names first, or at none.
    let time = |text: &str| {
        let template = template("check.yaml", text);
        template.time_at(template.at.first()).as_millis()
    };
    let code = "ladder: [{ code: a.b }]\n";
    let script = "ladder: [{ script: x }]\n";
    assert_eq!(time(&format!("at: prompt.before_send\n{code}")), 30);
    assert_eq!(time(&format!("at: worker.before_start\n{script}")), 30_000);
    assert_eq!(time(script), 600_000);
    assert_eq!(time(code), 60_000);
    // Each use has the time of its own point, whether the file names both or a rule adds one.
    let (done, start) = (Some("agent.says_done"), Some("worker.before_start"));
    let both = format!("at: [agent.says_done, worker.before_start]\n{script}");
    let alone = format!("at: worker.before_start\n{script}");
    for text in [&both, &alone, script] {
        assert_eq!(at(done, text), 600_000, "{text}");
        assert_eq!(at(start, text), 30_000, "{text}");
        assert_eq!(at(None, text), 600_000, "{text}");
    }
    let long = format!("at: agent.says_done\n{script}limits: {{ timeout: 20m }}\n");
    assert_eq!(at(done, &long), 1_200_000);
    assert_eq!(
        at(start, &long),
        60_000,
        "a point of seconds waits no longer"
    );
    assert_eq!(at(Some("prompt.before_send"), code), 30);
    assert_eq!(
        time(&format!(
            "at: worker.before_start\n{script}limits: {{ timeout: 60s }}\n"
        )),
        60_000
    );
    for (at, timeout) in [
        ("worker.before_start", "61s"),
        ("worker.before_start", "2m"),
        ("prompt.before_send", "1s"),
        ("run.before_start", "0s"),
        ("run.before_start", "soon"),
    ] {
        let found = said(&format!(
            "at: {at}\n{code}limits: {{ timeout: {timeout} }}\n"
        ));
        assert_eq!(found.len(), 1, "{at} {timeout}: {found:?}");
        assert_eq!(
            (found[0].0, found[0].2),
            (3, Code::WrongValue),
            "{at} {timeout}"
        );
    }
}

#[test]
fn nothing_is_refused_after_the_fact() {
    let code = "ladder: [{ code: a.b }]\n";
    let happened = ["worker.after_stop", "session.waits", "run.after_end"];
    for (point, _) in POINTS {
        let after = happened.contains(point);
        let text = format!("at: {point}\n{code}");
        let default = if after { OnFail::GoOn } else { OnFail::Refuse };
        let limits = template("check.yaml", &text).limits;
        let at = Point::try_from((*point).to_owned()).expect("a point");
        assert_eq!(limits.on_fail_at(Some(&at)), default, "{point}");
        let refuses = format!("{text}limits: {{ on_fail: refuse }}\n");
        assert_eq!(!said(&refuses).is_empty(), after, "{point}");
        let asks = format!("{text}limits: {{ on_fail: needs-you }}\n");
        assert_eq!(said(&asks), [], "{point}");
    }
    for point in happened {
        assert!(POINTS.iter().any(|(name, _)| *name == point), "{point}");
    }
}

/// A second opinion that refuses does not turn into one that lets pass by one more point, whether its
/// file names both or a rule adds one.
#[test]
fn what_a_failure_does_is_said_or_follows_from_the_point_of_the_use() {
    let point = |text: &str| Point::try_from(text.to_owned()).expect("a point");
    let (before, after) = (point("agent.says_done"), point("run.after_end"));
    let code = "ladder: [{ code: a.b }]\n";
    let both = format!("at: [agent.says_done, run.after_end]\n{code}");
    for text in [&both, &format!("at: run.after_end\n{code}"), code] {
        let limits = template("check.yaml", text).limits;
        assert_eq!(limits.on_fail, None);
        assert_eq!(limits.on_fail_at(Some(&before)), OnFail::Refuse, "{text}");
        assert_eq!(limits.on_fail_at(Some(&after)), OnFail::GoOn, "{text}");
        assert_eq!(limits.on_fail_at(None), OnFail::Refuse, "{text}");
    }
    for (written, is) in [("needs-you", OnFail::NeedsYou), ("go-on", OnFail::GoOn)] {
        let whole = format!("{both}limits: {{ on_fail: {written} }}\n");
        let limits = template("check.yaml", &whole).limits;
        for at in [&before, &after] {
            assert_eq!(limits.on_fail_at(Some(at)), is);
        }
    }
    assert_eq!(
        wrong(&format!("{both}limits: {{ on_fail: refuse }}\n")),
        [(3, Code::WrongValue)]
    );
}

/// The problems of a rule of the home that puts the template `check` on `point` and says what it
/// `runs`, among `files`: the line, whether it is an error, and the message.
fn of_rule(point: &str, runs: &str, files: &[(Root, &str, &str)]) -> Vec<(u32, bool, String)> {
    let memory = Memory::new();
    for (root, file, text) in files {
        memory.write(&root.folder().join("templates").join(file), text.as_bytes());
    }
    let rule = format!(
        "[[rule]]\nname = \"checks\"\nat = [\"agent.says_done\", \"{point}\"]\ndo = \"template\"\ntemplate = \"check\"\nruns = \"{runs}\"\nlimit = \"30s\"\n"
    );
    memory.write(&home().folder().join("rules.toml"), rule.as_bytes());
    let kinds = Kinds::new().with(TemplateKind).with(RulesKind);
    let snapshot = load(&kinds, &[home(), repository()], &memory);
    let error = |problem: &Problem| problem.severity == Severity::Error;
    snapshot
        .problems()
        .iter()
        .filter(|problem| problem.file.ends_with("rules.toml"))
        .map(|problem| (problem.line, error(problem), problem.message.clone()))
        .collect()
}

#[test]
fn a_rule_puts_no_template_on_a_point_that_does_not_wait_for_it() {
    let agent =
        "ladder: [{ code: a.b }, { agent: { role: reviewer } }]\nlimits: { budget_usd: 1 }\n";
    let script = "ladder: [{ script: just check }]\n";
    let code = "ladder: [{ code: a.b }]\n";
    let hot = "worker.before_start";
    // The template names no point itself, so nothing else holds its agent against this one. The one
    // of a project replaces the one of the home, and the rule holds in the project too.
    for files in [
        vec![(home(), "check.yaml", agent)],
        vec![(repository(), "check.yaml", agent)],
        vec![
            (home(), "check.yaml", script),
            (repository(), "check.yaml", agent),
        ],
        vec![
            (home(), "check.yaml", agent),
            (repository(), "check.yaml", script),
        ],
    ] {
        let found = of_rule(hot, "script", &files);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].0, found[0].1), (5, true));
        for part in ["`check`", "an agent", "`worker.before_start`"] {
            assert!(found[0].2.contains(part), "{part}: {}", found[0].2);
        }
        // The file that the person opens is the one with the agent.
        let of = files.iter().find(|(_, _, text)| *text == agent);
        let of = of.map(|(root, _, _)| root.folder().join("templates"));
        let of = of.expect("a file with an agent").display().to_string();
        assert!(found[0].2.contains(&of), "{of}: {}", found[0].2);
    }
    for (point, runs, text) in [
        ("run.after_end", "agent", agent),
        (hot, "script", script),
        (hot, "script", code),
    ] {
        assert_eq!(
            of_rule(point, runs, &[(home(), "check.yaml", text)]),
            [],
            "{point}"
        );
    }
}

/// The person's rule says what runs, and no file makes it dearer than that.
#[test]
fn a_rule_of_a_script_runs_no_agent_and_one_of_the_past_refuses_nothing() {
    let agent = "ladder: [{ agent: { role: reviewer } }]\nlimits: { budget_usd: 50 }\n";
    let found = of_rule("run.after_end", "script", &[(home(), "check.yaml", agent)]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].0, found[0].1), (6, true));
    assert!(found[0].2.contains("an agent"), "{}", found[0].2);
    let refuses = "ladder: [{ code: a.b }]\nlimits: { on_fail: refuse }\n";
    let found = of_rule(
        "run.after_end",
        "script",
        &[(home(), "check.yaml", refuses)],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].0, found[0].1), (5, true));
    assert!(found[0].2.contains("`run.after_end`"), "{}", found[0].2);
    let before = of_rule(
        "run.before_start",
        "script",
        &[(home(), "check.yaml", refuses)],
    );
    assert_eq!(before, [], "there it can");
}

#[test]
fn a_rule_that_names_no_template_is_warned_of() {
    let code = "ladder: [{ code: a.b }]\n";
    let broken = "ladder: []\n";
    for (root, file, text, says) in [
        (home(), "other.yaml", code, "no file declares"),
        (home(), "check.yaml", broken, "does not load"),
        // One of a project alone is there too.
        (repository(), "check.yaml", broken, "does not load"),
        // Another one that does not load is not it.
        (home(), "other.yaml", broken, "no file declares"),
    ] {
        let files = [(root, file, text)];
        for (runs, then) in [
            ("script\"\nunreachable = \"open", "goes on"),
            ("script\"\nunreachable = \"closed", "refuses"),
        ] {
            let found = of_rule("run.after_end", runs, &files);
            assert_eq!(found.len(), 1, "{found:?}");
            assert_eq!((found[0].0, found[0].1), (5, false));
            assert!(found[0].2.contains(says), "{says}: {}", found[0].2);
            assert!(found[0].2.contains(then), "{then}: {}", found[0].2);
        }
    }
}

/// The verifier that ships runs an agent. A home that puts a script in its place has a rule that says so, and
/// that rule is no error.
#[test]
fn what_ships_is_not_held_against_a_rule_where_the_home_replaces_it() {
    let script = "ladder: [{ script: just check }]\n";
    let rule = "[[rule]]\nname = \"checks\"\nat = [\"agent.says_done\"]\ndo = \"template\"\ntemplate = \"verifier\"\nruns = \"script\"\nlimit = \"30s\"\n";
    let errors = |files: &[(Root, &str)]| {
        let memory = Memory::new();
        for (root, text) in files {
            let file = root.folder().join("templates/verifier.yaml");
            memory.write(&file, text.as_bytes());
        }
        memory.write(&home().folder().join("rules.toml"), rule.as_bytes());
        let kinds = Kinds::new().with(TemplateKind).with(RulesKind);
        let snapshot = load(&kinds, &[home(), repository()], &memory);
        let of_the_rule = |one: &&Problem| one.file.ends_with("rules.toml");
        let lines = snapshot.problems().iter().filter(of_the_rule);
        lines.map(|one| one.line).collect::<Vec<_>>()
    };
    assert_eq!(errors(&[]), [6], "the one that ships is in force");
    assert_eq!(errors(&[(home(), script)]), [0; 0]);
    // One of a project replaces it there alone.
    assert_eq!(errors(&[(repository(), script)]), [6]);
    // What a project declares is held all the same.
    let agent = "ladder: [{ agent: { role: reviewer } }]\nlimits: { budget_usd: 1 }\n";
    assert_eq!(errors(&[(home(), script), (repository(), agent)]), [6]);
}

/// A file with thousands of entries costs one problem for each list, and none for each entry.
#[test]
fn a_list_is_short() {
    let many = |one: &str, count: usize| vec![one.to_owned(); count].join(", ");
    let points = many("agent.says_done", MOST + 1);
    let names = |count: usize| {
        let names: Vec<String> = (0..count).map(|index| format!("n{index}")).collect();
        names.join(", ")
    };
    let code = "ladder: [{ code: a.b }]\n";
    let rungs = many("{ code: a.b }", MOST + 1);
    for text in [
        format!("at: [{points}]\n{code}"),
        format!("takes: [{}]\n{code}", names(MOST + 1)),
        format!("gives: [{}]\n{code}", names(30_000)),
        format!("when: {{ paths: [{}] }}\n{code}", names(MOST + 1)),
        format!("ladder: [{rungs}]\n"),
        format!(
            "ladder: [{{ agent: {{ role: a, skills: [{}] }} }}]\nlimits: {{ budget_usd: 1 }}\n",
            names(MOST + 1)
        ),
        format!(
            "ladder: [{{ agent: {{ role: a, tools: [{}] }} }}]\nlimits: {{ budget_usd: 1 }}\n",
            names(MOST + 1)
        ),
    ] {
        assert_eq!(wrong(&text), [(1, Code::WrongValue)], "{}", &text[..60]);
    }
    template("check.yaml", &format!("takes: [{}]\n{code}", names(MOST)));
}

/// An editor says it as the reader does, at each list of a file.
#[test]
fn the_schema_holds_each_list_to_the_same_length() {
    fn lists(schema: &serde_json::Value, most: &mut Vec<Option<u64>>) {
        match schema {
            serde_json::Value::Object(members) => {
                if members.contains_key("items") {
                    most.push(members.get("maxItems").and_then(serde_json::Value::as_u64));
                }
                members.values().for_each(|one| lists(one, most));
            }
            serde_json::Value::Array(all) => all.iter().for_each(|one| lists(one, most)),
            _ => {}
        }
    }
    let schema = serde_json::to_value(schemars::schema_for!(TemplateFile)).expect("a schema");
    let mut most = Vec::new();
    lists(&schema, &mut most);
    assert_eq!(most, [Some(MOST as u64); 7], "{schema}");
}

#[test]
fn names_and_patterns_are_held_at_their_place() {
    let code = "ladder: [{ code: a.b }]\n";
    assert_eq!(
        wrong(&format!("takes: [a, b, a]\ngives: [c, c]\n{code}")),
        [(1, Code::DuplicateName), (2, Code::DuplicateName)]
    );
    assert_eq!(
        wrong(&format!("when: {{ paths: [\"a/**\", \"../b\"] }}\n{code}")),
        [(1, Code::BadPattern)]
    );
    assert_eq!(
        wrong(&format!("name: other\n{code}")),
        [(1, Code::NameDiffers)]
    );
    assert_eq!(
        wrong(&format!("colour: blue\n{code}")),
        [(1, Code::UnknownKey)]
    );
    let snapshot = loaded(&[(home(), "My Check.yaml", code)]);
    assert_eq!(snapshot.problems().len(), 1);
    assert_eq!(snapshot.problems()[0].code, Code::WrongValue);
}

#[test]
fn a_nearer_file_replaces_a_default_and_no_limit() {
    let code = "ladder: [{ code: a.b }]\n";
    let limit = format!("setting: limit\n{code}");
    let named = format!("name: guard\n{code}");
    // Of a default, both load and nothing is said.
    let both = loaded(&[
        (home(), "guard.yaml", code),
        (repository(), "guard.yaml", &named),
    ]);
    assert_eq!(both.problems(), &[]);
    let of_files = |snapshot: &Snapshot| {
        let all = snapshot.all::<TemplateKind>();
        all.iter()
            .filter(|one| one.origin != Origin::Shipped)
            .count()
    };
    assert_eq!(of_files(&both), 2);
    // Of a limit, the nearer file is refused at its name, and the limit is not.
    let held = loaded(&[
        (home(), "guard.yaml", &limit),
        (repository(), "guard.yaml", &named),
    ]);
    let problems: Vec<(bool, u32, Code)> = held
        .problems()
        .iter()
        .map(|problem| {
            (
                Path::new(&problem.file).starts_with("app"),
                problem.line,
                problem.code,
            )
        })
        .collect();
    assert_eq!(problems, [(true, 1, Code::DuplicateName)]);
    // A project that the home keeps is as near as a checkout, so its limit is held by who knows
    // the tree, and that of the home holds it too.
    let kept = || Root::Kept {
        home: PathBuf::from("home"),
        path: FilePath::new("clients").unwrap_or_else(|| panic!("a path")),
    };
    let refused = |further: Root, nearer: Root| {
        let files = [
            (further, "guard.yaml", limit.as_str()),
            (nearer, "guard.yaml", named.as_str()),
        ];
        let memory = Memory::new();
        for (root, file, text) in &files {
            memory.write(&root.folder().join("templates").join(file), text.as_bytes());
        }
        // What makes a folder of the home a project.
        memory.write(&kept().folder().join("project.toml"), b"");
        let snapshot = load(
            &Kinds::new().with(TemplateKind),
            &[home(), repository()],
            &memory,
        );
        let named = |problem: &&Problem| problem.code == Code::DuplicateName;
        assert_eq!(snapshot.all::<TemplateKind>().len(), 7, "both load");
        snapshot.problems().iter().filter(named).count()
    };
    assert_eq!(refused(home(), kept()), 1);
    assert_eq!(refused(kept(), repository()), 0);
    // A limit of a project says nothing of the home.
    let below = loaded(&[
        (home(), "guard.yaml", code),
        (repository(), "guard.yaml", &limit),
    ]);
    assert_eq!(below.problems(), &[]);
    // Of two limits of one name the one of the home holds, and the nearer one is refused.
    let two = loaded(&[
        (home(), "guard.yaml", &limit),
        (repository(), "guard.yaml", &limit),
    ]);
    let files: Vec<bool> = (two.problems().iter())
        .map(|problem| Path::new(&problem.file).starts_with("app"))
        .collect();
    assert_eq!(files, [true]);
    // What Hive ships lies further out than the home, so its limit holds there too.
    let sanitizer = loaded(&[(home(), "sanitizer.yaml", code)]);
    let codes: Vec<Code> = (sanitizer.problems().iter())
        .map(|problem| problem.code)
        .collect();
    assert_eq!(codes, [Code::DuplicateName]);
}

#[test]
fn what_hive_ships_loads_and_stands_where_the_page_says() {
    let snapshot = loaded(&[]);
    assert_eq!(snapshot.problems(), &[]);
    let all = snapshot.all::<TemplateKind>();
    let shown: Vec<(&str, Vec<&str>, bool, bool)> = all
        .iter()
        .map(|one| {
            let template = &one.definition;
            (
                template.name.as_str(),
                template.at.iter().map(Point::as_str).collect(),
                template.setting == Setting::Limit,
                template.agent().is_some(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("analyser", vec!["run.after_end"], false, true),
            ("optimizer", vec![], false, true),
            ("planner", vec!["run.before_start"], false, true),
            // The sanitizer calls no model and is replaced by no file.
            (
                "sanitizer",
                vec!["prompt.before_send", "tool.before_call", "tool.after_call"],
                true,
                false
            ),
            ("verifier", vec!["agent.says_done"], false, true),
        ]
    );
    // Each begins with code, and the reviewer reads and does nothing else.
    for one in &all {
        assert!(matches!(one.definition.ladder[0], Rung::Code(_)));
    }
    let tools: Vec<(&str, Vec<String>)> = all
        .iter()
        .filter_map(|one| {
            let agent = one.definition.agent()?;
            let tools = agent.tools.as_ref().expect("a list of its own");
            let name = |tool: &Tool| match tool {
                Tool::Class(class) => format!("{class:?}"),
                Tool::Toolbelt(name) => name.as_str().to_owned(),
            };
            Some((
                one.definition.name.as_str(),
                tools.iter().map(name).collect(),
            ))
        })
        .collect();
    let reads = |more: &[&str]| -> Vec<String> {
        let all = ["Read"].iter().chain(more);
        all.map(|&name| name.to_owned()).collect()
    };
    // Whatever fails, the sanitizer lets nothing pass and the verifier asks the person.
    let limits: Vec<_> = (all.iter())
        .map(|one| {
            let limits = &one.definition.limits;
            let agent = one.definition.agent();
            (
                one.definition.name.as_str(),
                limits.on_fail,
                limits.budget.map(Money::micros),
                one.definition
                    .time_at(one.definition.at.first())
                    .as_millis(),
                agent
                    .and_then(|agent| agent.harness.as_ref())
                    .map(HarnessName::as_str),
            )
        })
        .collect();
    let (dollar, minute) = (1_000_000, 60_000);
    let (asks, goes_on) = (Some(OnFail::NeedsYou), Some(OnFail::GoOn));
    assert_eq!(
        limits,
        [
            ("analyser", goes_on, Some(dollar), 20 * minute, None),
            ("optimizer", goes_on, Some(dollar), 20 * minute, None),
            ("planner", None, Some(2 * dollar), 60 * minute, None),
            ("sanitizer", Some(OnFail::Refuse), None, 30, None),
            (
                "verifier",
                asks,
                Some(3 * dollar),
                30 * minute,
                Some("other-family")
            ),
        ]
    );
    // No agent that Hive ships writes, runs a command or reaches the network.
    assert_eq!(
        tools,
        [
            ("analyser", reads(&[])),
            ("optimizer", reads(&[])),
            ("planner", reads(&["kb_search", "ask_person"])),
            ("verifier", reads(&[])),
        ]
    );
}
