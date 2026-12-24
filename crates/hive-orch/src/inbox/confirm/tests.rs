//! The tests of the comparison of the confirmed rules with the declared ones.

use std::path::Path;

use hive_core::event::tool::ToolClass;
use hive_core::id::RANDOM_BYTES;
use hive_core::time::{Duration, Timestamp};
use hive_registry::kinds::inbox::Claim;

use super::super::rules::{Call, Case, Decision, Form, Guard, Pattern};
use super::in_force::Asker;
use super::list::{Found, ListedFolder};
use super::place::{Given, Where};
use super::*;

mod drawn;
mod falls;
mod folders;
mod form;
mod moves;
mod world;

/// The text of a path of these tests, which write each with slashes on every system.
fn with_slashes(path: &Path) -> String {
    let text = path.to_str().expect("a text");
    match cfg!(windows) {
        true => text.replace('\\', "/"),
        false => text.to_owned(),
    }
}

fn project(n: u8) -> ProjectId {
    let at = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
    ProjectId::new(at, [n; RANDOM_BYTES])
}

/// The project `n` at a path: at the top, or below the project 1.
fn at(n: u8, path: &str) -> ProjectAt {
    ProjectAt {
        path: path.to_owned(),
        project: project(n),
        parent: path.contains('/').then(|| project(1)),
    }
}

/// A rule of the installation that names no project.
fn rule(name: &str, form: Form) -> Spelled {
    Spelled {
        name: name.parse().expect("a name"),
        file: "inbox.toml".to_owned(),
        project: None,
        names: Vec::new(),
        holds_in: Reach::Everywhere,
        form,
    }
}

/// In these projects.
fn within(held: &[ProjectAt]) -> Reach {
    Reach::Projects(held.iter().map(|at| at.project).collect())
}

/// A rule of the installation for the project `clients` and those under it, which are `held`.
fn of_clients(name: &str, form: Form, held: &[ProjectAt]) -> Spelled {
    Spelled {
        names: vec!["clients".to_owned()],
        holds_in: within(held),
        ..rule(name, form)
    }
}

/// A rule of the file of a project.
fn of_project(project: ProjectId, name: &str, form: Form) -> Spelled {
    Spelled {
        file: "shop/.hive/inbox.toml".to_owned(),
        project: Some(project),
        holds_in: Reach::Projects(vec![project]),
        ..rule(name, form)
    }
}

fn yes(pattern: &str) -> Form {
    Form::Yes {
        classes: vec![ToolClass::Execute],
        patterns: vec![Pattern::new(pattern).expect("a pattern")],
        also: Vec::new(),
    }
}

fn after(minutes: u64) -> Form {
    Form::Recommended {
        kinds: vec!["question".to_owned()],
        after: Duration::from_millis(minutes * 60_000).expect("a wait"),
    }
}

fn ask(pattern: &str) -> Form {
    Form::Ask {
        classes: Vec::new(),
        patterns: vec![Pattern::new(pattern).expect("a pattern")],
        consequences: Vec::new(),
    }
}

/// What the files declare and what the daemon saw of them.
struct Files {
    list: List,
    claims: Vec<Claim>,
    reads: bool,
    stopped: BTreeMap<ProjectId, Stop>,
    asked: Vec<Asks>,
}

/// The rules `rules` over the projects `projects`, each in a folder of its own.
fn over(rules: &[Spelled], projects: &[ProjectAt]) -> List {
    let mut projects = projects.to_vec();
    projects.sort_unstable();
    let folder = |at: &ProjectAt| ListedFolder {
        node: None,
        folder: format!("/work/{}", at.path),
        stands: true,
        repository: None,
    };
    List {
        projects: (projects.into_iter())
            .map(|at| list::Project {
                folders: vec![folder(&at)],
                others: Vec::new(),
                at,
            })
            .collect(),
        rules: rules.to_vec(),
    }
}

/// The rules `rules`, which name no project, over the one project `clients`.
fn list_of(rules: &[Spelled]) -> List {
    over(rules, &[at(1, "clients")])
}

/// What the file of the project `at` claims, which lies in a folder of its own.
fn file_of(at: &ProjectAt) -> Claim {
    let folder = format!("/work/{}", at.path);
    Claim {
        file: format!("{folder}/.hive/project.toml"),
        checkout: Some(folder.into()),
        project: at.project,
        path: at.path.clone(),
        folders: Vec::new(),
    }
}

/// What the file in the folder of the project `own` claims, which gives the project `at` now.
fn turned(own: &ProjectAt, at: &ProjectAt) -> Claim {
    let folder = file_of(own);
    Claim {
        project: at.project,
        path: at.path.clone(),
        ..folder
    }
}

/// The files that declare `list`, all of them read, with nothing that stops a rule.
fn now(list: List) -> Files {
    Files {
        claims: list.projects.iter().map(|one| file_of(&one.at)).collect(),
        list,
        reads: true,
        stopped: BTreeMap::new(),
        asked: Vec::new(),
    }
}

/// The rule `rule` as it asked in the projects `projects`.
fn asks_in(rule: &Spelled, projects: &[ProjectAt]) -> Asks {
    Asks {
        rule: rule.clone(),
        projects: projects.to_vec(),
    }
}

/// The comparison with what lapsed before.
fn held_with(
    confirmed: &List,
    lapsed: &BTreeMap<RuleName, LapseCause>,
    files: &Files,
) -> Comparison {
    let projects: Vec<ProjectAt> = files
        .list
        .projects
        .iter()
        .map(|one| one.at.clone())
        .collect();
    let stands = |path: &Path| {
        Some(Found {
            real: with_slashes(path),
            gits: Vec::new(),
        })
    };
    let declared = Declared {
        list: &files.list,
        projects: &projects,
        given: &Given::new(confirmed, &files.claims, &stands),
        reads: files.reads,
        stopped: &files.stopped,
        moved: &place::moved(confirmed, &files.claims, &stands),
        asked: &files.asked,
    };
    compare(confirmed, lapsed, declared)
}

/// The comparison where nothing lapsed before.
fn held(confirmed: &List, files: &Files) -> Comparison {
    held_with(confirmed, &BTreeMap::new(), files)
}

/// The comparison of rules that name no project.
fn of(confirmed: &[Spelled], declared: &[Spelled]) -> Comparison {
    held(&list_of(confirmed), &now(list_of(declared)))
}

/// The names of the rules in force.
fn force(said: &Comparison) -> Vec<&str> {
    (said.in_force.rules.iter())
        .map(|rule| rule.name.as_str())
        .collect()
}

/// The names of the rules in force that answer.
fn answering(said: &Comparison) -> Vec<&str> {
    (said.in_force.rules.iter())
        .filter(|rule| rule.form.answers())
        .map(|rule| rule.name.as_str())
        .collect()
}

/// The rules that lapse, each with its cause.
fn lapse(said: &Comparison) -> Vec<(&str, LapseCause)> {
    (said.lapse.iter())
        .flat_map(|(cause, rules)| rules.iter().map(|rule| (rule.as_str(), cause.clone())))
        .collect()
}

/// The scope of the rule in force of this name.
fn scope(said: &Comparison, name: &str) -> Scope {
    let mut rules = said.in_force.rules.iter();
    let rule = rules.find(|rule| rule.name.as_str() == name);
    rule.expect("a rule in force").scope.clone()
}

/// Three rules of the installation, one of each form.
fn three() -> [Spelled; 3] {
    [
        rule("tests", yes("cargo*")),
        rule("later", after(30)),
        rule("never", ask("rm*")),
    ]
}

#[test]
fn before_the_first_confirmation_only_the_rules_that_ask_are_in_force() {
    let said = held(&List::default(), &now(list_of(&three())));
    assert_eq!(
        force(&said),
        ["never"],
        "a rule that answers is in force and nobody confirmed it"
    );
    let in_force: Vec<bool> = said.listed.iter().map(|one| one.in_force).collect();
    assert_eq!(in_force, [false, false, true]);
    let new = |one: &Listed| one.was.is_none() && one.lapsed.is_none();
    assert!(said.listed.iter().all(new));
    assert!(said.lapse.is_empty() && said.gone.is_empty());
}

#[test]
fn the_confirmed_rules_are_in_force_while_the_files_declare_them() {
    let rules = three();
    let said = of(&rules, &rules);
    assert_eq!(force(&said), ["tests", "later", "never"]);
    for (at, one) in said.listed.iter().enumerate() {
        assert_eq!(one.was, Some(at));
        assert!(one.in_force && !one.changed && !one.moved);
        assert_eq!(one.lapsed, None);
    }
    assert!(said.lapse.is_empty() && said.gone.is_empty());
}

/// A rule that names no project answers in the projects that the person saw beside it, and one that
/// asks holds in every other as well.
#[test]
fn a_rule_that_holds_everywhere_answers_in_the_projects_of_the_list_alone() {
    let (one, two) = (at(1, "clients"), at(2, "clients/two"));
    let confirmed = over(&three(), &[one.clone(), two.clone()]);
    let more = over(&three(), &[one.clone(), two.clone(), at(3, "tools")]);
    let said = held(&confirmed, &now(more));
    assert_eq!(
        scope(&said, "tests"),
        Scope::Only(vec![one.project, two.project]),
        "a rule that holds everywhere answers in a project that the person did not see"
    );
    assert_eq!(scope(&said, "never"), Scope::Everywhere);
}

/// The person renames a project or puts it under another one, which may ask about everything. Where a
/// session puts the old file back, the project stands again exactly as it was confirmed.
#[test]
fn a_project_that_takes_another_place_and_comes_back_waits_for_the_person() {
    let (clients, shop) = (at(1, "clients"), at(2, "shop"));
    let named = Spelled {
        names: vec!["shop".to_owned()],
        holds_in: within(std::slice::from_ref(&shop)),
        ..rule("named", yes("cargo*"))
    };
    let mut rules = three().to_vec();
    rules.insert(0, named);
    let before = [clients.clone(), shop.clone()];
    let confirmed = over(&rules, &before);
    let left = LapseCause::ProjectLeft {
        project: shop.project,
    };
    let renamed = at(2, "shop-2");
    let taken_over = at(9, "shop");
    let another = at(9, "new");
    for moved in [
        vec![clients.clone(), at(2, "clients/shop")],
        vec![clients.clone(), renamed],
        vec![clients.clone(), taken_over],
        vec![clients.clone(), another],
        // Two projects swapped their names.
        vec![at(1, "shop"), at(2, "clients")],
    ] {
        // Each file lies where it lay, whatever it says now.
        let files = Files {
            claims: (before.iter().zip(&moved))
                .map(|(own, at)| turned(own, at))
                .collect(),
            ..now(over(&rules, &moved))
        };
        let said = held(&confirmed, &files);
        let first = LapseCause::ProjectLeft {
            project: project(if moved[0] == clients { 2 } else { 1 }),
        };
        assert_eq!(
            lapse(&said).into_iter().collect::<BTreeMap<_, _>>(),
            BTreeMap::from([
                ("named", left.clone()),
                ("tests", first.clone()),
                ("later", first)
            ]),
            "a confirmed project stands at another place, and a rule goes on: {moved:?}"
        );
        assert_eq!(answering(&said), Vec::<&str>::new());
        let mut lapsed = BTreeMap::new();
        for (cause, rules) in &said.lapse {
            lapsed.extend(rules.iter().map(|rule| (rule.clone(), cause.clone())));
        }
        let back = held_with(&confirmed, &lapsed, &now(confirmed.clone()));
        assert_eq!(
            answering(&back),
            Vec::<&str>::new(),
            "the old file was put back, and what the person had taken from the rules is answered again: {moved:?}"
        );
    }
}

/// A project of the home may have no folder of its own. Where its file is gone, nothing says that it is
/// another one now.
#[test]
fn a_project_that_only_went_lapses_nothing_and_is_answered_once_it_is_back() {
    let (clients, two) = (at(1, "clients"), at(2, "clients/two"));
    let all = [clients.clone(), two.clone()];
    let named = of_clients("named", yes("cargo*"), &all);
    let rules = [named, rule("tests", yes("cargo*"))];
    let mut confirmed = over(&rules, &all);
    confirmed.projects[0].folders.clear();
    // The tree holds no project under one that is gone, whose folder then loads no more.
    let gone = |stopped: BTreeMap<ProjectId, Stop>| Files {
        stopped,
        ..now(over(&rules, &[at(3, "tools")]))
    };
    let stop = Stop {
        not_loaded: Some("/work/clients/two".to_owned()),
        ..Stop::default()
    };
    let said = held(&confirmed, &gone(BTreeMap::from([(two.project, stop)])));
    assert_eq!(lapse(&said), []);
    assert_eq!(
        scope(&said, "tests"),
        Scope::Only(vec![clients.project]),
        "nothing answers in the one whose folder does not load"
    );
    let back = held(&confirmed, &now(confirmed.clone()));
    assert_eq!(answering(&back), ["named", "tests"]);
    // The file of the one under it reads and says what it said, and the tree leaves it out.
    let without = |files: &[Claim]| {
        let mut gone = gone(BTreeMap::new());
        gone.claims.extend(files.iter().cloned());
        held(&confirmed, &gone)
    };
    let own = file_of(&two);
    assert_eq!(lapse(&without(std::slice::from_ref(&own))), []);
    // Nor does it for a rule that asked there and that nobody confirmed: it asks there again.
    let asks = rule("asks-first", ask("rm*"));
    let mut asked = gone(BTreeMap::new());
    asked.claims.push(own.clone());
    asked.list.rules.push(asks.clone());
    asked.asked = vec![asks_in(&asks, std::slice::from_ref(&two))];
    assert_eq!(lapse(&held(&confirmed, &asked)), []);
    // Its file says something else: that is not what the person confirmed.
    let left = LapseCause::ProjectLeft {
        project: two.project,
    };
    let both = [("named", left.clone()), ("tests", left)];
    let moved = turned(&two, &at(2, "strict/two"));
    let copy = Claim {
        checkout: Some("/work/copy".into()),
        ..own.clone()
    };
    for (files, why) in [
        (
            vec![turned(&two, &at(9, "tools/nine"))],
            "the folder is one of another project",
        ),
        (vec![moved.clone()], "it says another parent"),
        (
            vec![file_of(&at(2, "strict/two"))],
            "one elsewhere says another parent, and nothing says the old one",
        ),
        (
            vec![turned(&two, &at(9, "clients/two"))],
            "it says another id",
        ),
        (
            vec![moved, copy],
            "a checkout of it says another parent, and one still the old one",
        ),
    ] {
        assert_eq!(lapse(&without(&files)), both, "{why}");
    }
    assert_eq!(
        lapse(&without(&[])),
        [],
        "nothing says that it is another one"
    );
}

/// What the person confirmed of a rule that asks is what it asks at the places of then. Where its
/// project came to another place and back between two looks, it asked there as well, and nobody
/// confirmed that.
#[test]
fn a_confirmed_rule_that_asked_at_another_place_is_missed_there() {
    let all = [at(1, "clients"), at(2, "clients/shop")];
    let never = Spelled {
        names: vec!["shop".to_owned()],
        holds_in: within(&all[1..]),
        ..rule("never", ask("rm*"))
    };
    let confirmed = over(&[rule("tests", yes("cargo*")), never.clone()], &all);
    let asked_at = |place: &ProjectAt| Files {
        asked: vec![asks_in(&never, std::slice::from_ref(place))],
        ..now(confirmed.clone())
    };
    assert_eq!(lapse(&held(&confirmed, &asked_at(&all[1]))), []);
    let said = held(&confirmed, &asked_at(&at(2, "shop")));
    let went = LapseCause::AskingRuleWent {
        rule: never.name.clone(),
        project: None,
    };
    assert_eq!(lapse(&said), [("tests", went)]);
}

/// A rule that asks is found by the path of its project. What it asks is asked in the folder that the
/// person confirmed for that path, whatever name a session gave the project there meanwhile.
#[test]
fn a_rule_that_asks_and_comes_later_is_not_passed_by_with_another_name() {
    let (top, pay) = (at(1, "clients"), at(2, "clients/pay"));
    let tests = rule("tests", yes("cargo*"));
    let confirmed = over(std::slice::from_ref(&tests), &[top.clone(), pay.clone()]);
    let folder = "/work/clients/pay";
    let asked = |tree: &[ProjectAt], lapsed: &BTreeMap<RuleName, LapseCause>| {
        // The person writes the rule for the path, at which another project stands by now, or none.
        let reach = tree.iter().filter(|at| at.path == pay.path);
        let never = Spelled {
            names: vec![pay.path.clone()],
            holds_in: Reach::Projects(reach.map(|at| at.project).collect()),
            ..rule("never", ask("cargo publish*"))
        };
        let list = over(&[tests.clone(), never], tree);
        let said = held_with(&confirmed, lapsed, &now(list));
        let at = Where {
            folder: folder.into(),
            declares: Some((folder.into(), pay.project)),
            gits: Vec::new(),
        };
        let asker = Asker {
            run: pay.project,
            at: &|| Some(at.clone()),
            found: &|_| None,
        };
        let raised_at = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let request = r#"{"kind":"permission","request":"019af463-8f9b-7007-8203-040506070809"}"#;
        let case = Case {
            kind: &serde_json::from_str(request).expect("a kind"),
            raised_at,
            recommended: None,
            call: Some(Call {
                tool: "Bash",
                class: Some(&ToolClass::Execute),
                asked: Some("cargo publish"),
            }),
            projects: &[],
            reached: true,
            aside: false,
        };
        let decided = said.in_force.decide(&case, &asker, raised_at);
        // What the place alone says, had nothing lapsed.
        let place = place::of(
            &confirmed,
            &BTreeMap::new(),
            (tree, &Given::new(&confirmed, &[], &|_| None)),
            (pay.project, &at),
            &|_| None,
        );
        (decided, place)
    };
    let none = BTreeMap::new();
    let whole = [top.clone(), pay.clone()];
    let (decided, place) = asked(&whole, &none);
    assert_eq!(place, Some(pay.project), "the premise");
    assert!(
        matches!(&decided, Decision::Person(Guard::Ask(rule)) if rule.as_str() == "never"),
        "{decided:?}"
    );
    let above_renamed = [at(1, "customers"), at(2, "customers/pay")];
    let swapped = [top.clone(), at(2, "clients/web"), at(3, "clients/pay")];
    let renamed = [top.clone(), at(2, "clients/pay-2")];
    let moved = [top, at(2, "pay")];
    for tree in [&renamed[..], &above_renamed, &swapped, &moved] {
        let (decided, place) = asked(tree, &none);
        assert!(
            matches!(decided, Decision::Person(_)),
            "the person wrote that the project asks, and a rule answers in its folder under another name: {tree:?}"
        );
        assert_eq!(place, None, "the project has another place: {tree:?}");
    }
}

/// The person takes a rule back by taking it out of its file, or changes what it says. It answers
/// nothing from then on, and also not where the old words come back.
#[test]
fn a_rule_that_is_taken_out_or_changed_lapses_until_the_next_confirmation() {
    let confirmed = &three()[..2];
    let out = of(confirmed, &confirmed[1..]);
    assert_eq!(answering(&out), ["later"]);
    assert_eq!(lapse(&out), [("tests", LapseCause::TakenOut {})]);
    assert_eq!(out.gone, [0]);

    let changed = Some(LapseCause::Changed {});
    for form in [yes("*"), yes("cargo test*"), after(5), ask("cargo*")] {
        let answers = form.answers();
        let other = [rule("tests", form), confirmed[1].clone()];
        let said = of(confirmed, &other);
        assert_eq!(lapse(&said), [("tests", LapseCause::Changed {})]);
        assert_eq!(
            answering(&said),
            ["later"],
            "a rule says something else than what the person confirmed, and it answers: {other:?}"
        );
        let first = &said.listed[0];
        assert_eq!((first.changed, first.was), (true, Some(0)));
        assert_eq!(first.in_force, !answers);
        assert_eq!(first.lapsed, changed.clone().filter(|_| answers));
    }

    let lapsed = BTreeMap::from([(confirmed[0].name.clone(), LapseCause::TakenOut {})]);
    let back = held_with(&list_of(confirmed), &lapsed, &now(list_of(confirmed)));
    assert_eq!(
        answering(&back),
        ["later"],
        "a rule that lapsed answers again, since its old words were written back and nobody confirmed them. Hold back each rule that lapsed since the confirmation"
    );
    assert!(back.lapse.is_empty(), "it lapsed already");
    let first = &back.listed[0];
    assert!(!first.in_force && !first.changed);
    assert_eq!(
        first.lapsed,
        Some(LapseCause::TakenOut {}),
        "the person sees why it waits"
    );
}

#[test]
fn a_new_rule_that_answers_waits_and_one_that_asks_holds_at_once() {
    let confirmed = [rule("tests", yes("cargo test*"))];
    let declared = [
        rule("all", yes("*")),
        confirmed[0].clone(),
        rule("never", ask("rm*")),
    ];
    let said = of(&confirmed, &declared);
    assert_eq!(force(&said), ["tests", "never"]);
    let in_force: Vec<bool> = said.listed.iter().map(|one| one.in_force).collect();
    assert_eq!(in_force, [false, true, true]);
    assert!(said.lapse.is_empty(), "nothing that was confirmed changed");
}

/// A rule that asks makes Hive answer less, so taking it away waits for the person.
#[test]
fn a_confirmed_rule_that_asks_stays_until_the_next_confirmation() {
    let confirmed = three();
    let taken = of(&confirmed, &confirmed[..2]);
    assert_eq!(
        force(&taken),
        ["tests", "later", "never"],
        "a rule that asks was taken out of its file and holds no longer, so the others answer more than the person confirmed"
    );
    assert_eq!(taken.gone, [2]);
    assert!(taken.lapse.is_empty(), "what the person confirmed holds");

    let mut other = confirmed.clone();
    other[2] = rule("never", ask("cargo publish*"));
    let said = of(&confirmed, &other);
    assert_eq!(
        force(&said),
        ["tests", "later", "never", "never"],
        "the old and the new one both ask"
    );
}

/// The person adds a rule that asks, which holds at once and before they confirm it. Where it goes
/// again, the list is the confirmed one, and nobody was asked whether the others may answer what
/// it had taken from them.
#[test]
fn every_rule_that_answers_lapses_where_an_unconfirmed_one_that_asks_goes() {
    let confirmed = three();
    let new = rule("not-now", ask("cargo publish*"));
    let with = |rules: &[&[Spelled]]| Files {
        asked: vec![asks_in(&confirmed[2], &[]), asks_in(&new, &[])],
        ..now(list_of(&rules.concat()))
    };
    let own = std::slice::from_ref(&new);
    let whole = list_of(&confirmed);
    let stands = held(&whole, &with(&[&confirmed, own]));
    assert_eq!(force(&stands), ["tests", "later", "never", "not-now"]);
    assert_eq!(lapse(&stands), []);

    let went = LapseCause::AskingRuleWent {
        rule: new.name.clone(),
        project: None,
    };
    let changed = [rule("not-now", ask("cargo yank*"))];
    for declared in [with(&[&confirmed]), with(&[&confirmed, &changed])] {
        let gone = held(&whole, &declared);
        assert_eq!(
            lapse(&gone),
            [("tests", went.clone()), ("later", went.clone())],
            "a rule of the person that asks was taken out before they confirmed it, and what it had taken from the others is answered again. Let every rule that answers lapse"
        );
        assert_eq!(answering(&gone), Vec::<&str>::new());
    }

    let lost = held(&whole, &with(&[&confirmed[..2], own]));
    assert_eq!(
        lapse(&lost),
        [],
        "one that was confirmed still asks where its file lost it, so nothing lapses"
    );

    // One that was confirmed for fewer projects had taken more from the others than that one does.
    let (above, one, two) = (at(1, "clients"), at(3, "clients/one"), at(2, "clients/two"));
    let asks = |held: &[ProjectAt]| of_clients("never", ask("rm*"), held);
    let narrow = [confirmed[0].clone(), asks(std::slice::from_ref(&one))];
    let all = [above, one.clone(), two.clone()];
    for wide in [
        asks_in(&asks(&[one.clone(), two.clone()]), &[one, two]),
        asks_in(&rule("never", ask("rm*")), &[]),
    ] {
        let files = Files {
            asked: vec![wide.clone()],
            ..now(over(&narrow[..1], &all))
        };
        assert_eq!(
            lapse(&held(&over(&narrow, &all), &files)),
            [(
                "tests",
                LapseCause::AskingRuleWent {
                    rule: wide.rule.name.clone(),
                    project: None
                }
            )],
            "a rule that asked in more projects than the confirmed one of its name went, and nothing lapses: {wide:?}"
        );
    }
}

/// The person changes a confirmed rule that asks, and what it says now holds at once beside what was
/// confirmed. Where the rule goes after that, the confirmed form asks on and the changed one does not, so what
/// that one had taken from the others would be answered again.
#[test]
fn every_rule_that_answers_lapses_where_the_changed_form_of_one_that_asks_goes() {
    let confirmed = three();
    let whole = list_of(&confirmed);
    let changed = rule("never", ask("cargo publish*"));
    let with = |now_says: &[Spelled]| Files {
        asked: vec![asks_in(&confirmed[2], &[]), asks_in(&changed, &[])],
        ..now(list_of(&[&confirmed[..2], now_says].concat()))
    };
    let stands = held(&whole, &with(std::slice::from_ref(&changed)));
    assert_eq!(force(&stands), ["tests", "later", "never", "never"]);
    assert_eq!(lapse(&stands), [], "the premise");
    let went = LapseCause::AskingRuleWent {
        rule: changed.name.clone(),
        project: None,
    };
    for now_says in [&[][..], &confirmed[2..]] {
        let gone = held(&whole, &with(now_says));
        assert_eq!(
            lapse(&gone),
            [("tests", went.clone()), ("later", went.clone())],
            "a rule that asks took a command from the others since it was changed, that form of it went, and they answer the command again: {now_says:?}"
        );
        assert_eq!(answering(&gone), Vec::<&str>::new());
    }
}

/// A rule is known again by the project whose file declares it as well. Where another project takes the
/// folder, its file lies where the first one's lay, and a rule of the same name in it is a new one.
#[test]
fn a_rule_in_the_file_of_another_project_is_a_new_one() {
    let of = |n: u8| of_project(project(n), "never", ask("rm*"));
    let said = held(
        &over(&[of(2)], &[at(2, "shop")]),
        &now(over(&[of(3)], &[at(3, "shop")])),
    );
    let was: Vec<Option<usize>> = said.listed.iter().map(|one| one.was).collect();
    assert_eq!(was, [None], "it is shown as one that the person confirmed");
    assert_eq!(
        said.gone,
        [0],
        "the person is not told that the confirmed one went"
    );
}

/// The person adds a rule that asks in a project, and that project leaves its place before they
/// confirm. What the rule had taken from the others there would be answered again.
#[test]
fn an_unconfirmed_rule_that_asks_and_loses_a_project_counts_as_one_that_went() {
    // The rule that answers does so in another project, which stands where it stood.
    let tools = at(4, "tools");
    let tests = Spelled {
        names: vec!["tools".to_owned()],
        holds_in: within(std::slice::from_ref(&tools)),
        ..rule("tests", yes("cargo*"))
    };
    let asks = |held: &[ProjectAt]| of_clients("never", ask("rm*"), held);
    let (one, two) = (at(1, "clients"), at(2, "clients/two"));
    let both = [one.clone(), two.clone()];
    let with_tools = |held: &[ProjectAt]| [held, std::slice::from_ref(&tools)].concat();
    let confirmed = over(std::slice::from_ref(&tests), &with_tools(&both));
    let files = |held: &[ProjectAt]| Files {
        asked: vec![asks_in(&asks(&both), &both)],
        ..now(over(&[tests.clone(), asks(held)], &with_tools(held)))
    };
    // Each file lies where it lay, and says this now.
    let turned = |now: &[ProjectAt]| {
        let own = both.iter().zip(now);
        own.map(|(own, at)| turned(own, at)).collect::<Vec<Claim>>()
    };
    let went = LapseCause::AskingRuleWent {
        rule: "never".parse().expect("a name"),
        project: None,
    };
    let (nine, strict) = (at(9, "clients"), at(2, "strict/two"));
    let below_another = ProjectAt {
        parent: Some(nine.project),
        ..two.clone()
    };
    for (held_now, says) in [
        (vec![one.clone()], vec![one.clone(), strict.clone()]),
        (vec![nine.clone(), below_another], vec![nine, two.clone()]),
        (Vec::new(), vec![at(1, "customers"), strict]),
    ] {
        let files = Files {
            claims: turned(&says),
            ..files(&held_now)
        };
        assert_eq!(
            lapse(&held(&confirmed, &files)),
            [("tests", went.clone())],
            "a rule that asks and that nobody confirmed lost a project, and what it asked there is answered again: {held_now:?}"
        );
    }
    assert_eq!(
        lapse(&held(&confirmed, &files(std::slice::from_ref(&one)))),
        [],
        "the project only went, and the rule asks there again once it is back"
    );
    // One that asks in the project below alone loses it with the one above, whose file says another place.
    let alone = std::slice::from_ref(&two);
    let below = |held: &[ProjectAt]| Spelled {
        names: vec!["clients/two".to_owned()],
        ..asks(held)
    };
    for (above, ends) in [
        (vec![at(1, "customers")], vec![("tests", went.clone())]),
        (vec![], vec![]),
    ] {
        let own = above.iter().map(|above| self::turned(&one, above));
        let files = Files {
            asked: vec![asks_in(&below(alone), alone)],
            claims: own.chain([file_of(&two)]).collect(),
            ..now(over(&[tests.clone(), below(&[])], &with_tools(&[])))
        };
        assert_eq!(lapse(&held(&confirmed, &files)), ends, "{above:?}");
    }
    let more = [one.clone(), at(3, "clients/three"), two.clone()];
    for held_now in [&both[..], &more[..]] {
        assert_eq!(lapse(&held(&confirmed, &files(held_now))), []);
    }
    // Where something stops the rules in the project, nobody can tell what became of it.
    let stopped = Files {
        stopped: BTreeMap::from([(two.project, Stop::default())]),
        ..files(std::slice::from_ref(&one))
    };
    assert_eq!(lapse(&held(&confirmed, &stopped)), []);
    // One that was confirmed asks on by the id of the project, wherever that stands.
    let kept = over(&[tests.clone(), asks(&both)], &with_tools(&both));
    let said = held(&kept, &files(&[one]));
    assert_eq!(lapse(&said), []);
    assert_eq!(
        scope(&said, "never"),
        Scope::Projects(vec![project(1), two.project])
    );
}

/// The person sees each path that a rule names, also one at which no project stands. A file that
/// names another one says something else, whether a project stands there or not.
#[test]
fn a_rule_whose_file_names_another_path_lapses() {
    let one = [at(1, "clients")];
    let tests = of_clients("tests", yes("cargo*"), &one);
    let confirmed = list_of(std::slice::from_ref(&tests));
    let naming = |names: &[&str]| Spelled {
        names: names.iter().map(|&name| name.to_owned()).collect(),
        ..tests.clone()
    };
    for names in [&["clients", "tools"][..], &["clients", "clients/new"][..]] {
        let said = held(&confirmed, &now(list_of(&[naming(names)])));
        assert_eq!(
            lapse(&said),
            [("tests", LapseCause::Changed {})],
            "a file names {names:?} where the person confirmed the path clients alone, and the rule goes on"
        );
        assert!(said.listed[0].changed && !said.listed[0].in_force);
    }
    assert_eq!(lapse(&held(&confirmed, &now(confirmed.clone()))), []);
}

/// A rule holds in the projects that the person saw. One that is put under them later waits, and
/// one that leaves them takes the rule out of force.
#[test]
fn a_rule_holds_in_the_projects_that_were_confirmed_and_in_no_other() {
    let tests = |held: &[ProjectAt]| {
        let rule = of_clients("tests", yes("cargo test*"), held);
        over(&[rule], held)
    };
    let one = at(1, "clients");
    let two = at(2, "clients/two");
    let three = at(3, "clients/three");
    let confirmed = tests(&[one.clone(), two.clone()]);
    let said = held(&confirmed, &now(tests(&[one.clone(), three, two.clone()])));
    assert_eq!(
        scope(&said, "tests"),
        Scope::Only(vec![one.project, two.project]),
        "the rule holds in a project that came after the confirmation, which the person did not see"
    );
    assert!(said.lapse.is_empty());
    assert!(said.listed[0].in_force && said.listed[0].changed);

    let moved = at(2, "clients/one/two");
    // The project above it is another one of the same name.
    let nine = at(9, "clients");
    let below_another = ProjectAt {
        parent: Some(nine.project),
        ..two.clone()
    };
    for (held_now, says, project) in [
        // The tree may leave it out, whatever its file says.
        (vec![one.clone()], [one.clone(), moved.clone()], two.project),
        (
            vec![one.clone(), moved.clone()],
            [one.clone(), moved],
            two.project,
        ),
        (
            vec![nine.clone(), below_another],
            [nine, two.clone()],
            one.project,
        ),
    ] {
        let files = Files {
            claims: vec![turned(&one, &says[0]), turned(&two, &says[1])],
            ..now(tests(&held_now))
        };
        let said = held(&confirmed, &files);
        assert_eq!(
            lapse(&said),
            [("tests", LapseCause::ProjectLeft { project })],
            "a project left the place in which the rule was confirmed for it, and the rule goes on. It would answer there again where the project comes back"
        );
        assert_eq!(answering(&said), Vec::<&str>::new());
    }
}

/// A folder of a project that does not load, or a file from elsewhere that claims it, stops the rules
/// in it and in what stands under it. Nobody took anything out, so none lapses, and elsewhere each goes
/// on.
#[test]
fn no_rule_answers_in_a_project_that_is_stopped_or_under_one_and_none_lapses() {
    let (one, two) = (at(1, "clients"), at(2, "clients/two"));
    let below = ProjectAt {
        parent: Some(two.project),
        ..at(4, "clients/two/below")
    };
    let all = [one.clone(), two.clone(), below.clone()];
    let rules = |held: &[ProjectAt]| {
        [
            of_clients("tests", yes("cargo*"), held),
            rule("later", after(30)),
            of_project(two.project, "own", ask("cargo publish*")),
        ]
    };
    let confirmed = over(&rules(&all), &all);
    // The tree holds neither of the two while the file of the one above is not read.
    let known = std::slice::from_ref(&one);
    let start = over(&rules(known)[..2], known);
    let stopped = |stop: Stop| {
        let mut files = now(start.clone());
        files.claims.extend([file_of(&two), file_of(&below)]);
        files.stopped = BTreeMap::from([(two.project, stop)]);
        files
    };
    let gone = Stop {
        not_loaded: Some("/work/clients/two".to_owned()),
        ..Stop::default()
    };
    let claimed = Stop {
        claimed_by: Some("/work/other/.hive/project.toml".to_owned()),
        ..Stop::default()
    };
    for stop in [gone, claimed] {
        let said = held(&confirmed, &stopped(stop));
        assert_eq!(lapse(&said), [], "nobody took a project away");
        for name in ["tests", "later"] {
            assert_eq!(
                scope(&said, name),
                Scope::Only(vec![one.project]),
                "a rule answers in a project whose folder does not load, or under one. A rule that asks may stand there"
            );
        }
        assert_eq!(force(&said), ["tests", "later", "own"], "it still asks");
        assert_eq!(said.gone, [2], "the person sees that its file is not there");
    }
    // A file of its own moved it, and another one still says the old place, so that both stop it.
    let copy = Claim {
        checkout: Some("/work/copy".into()),
        ..file_of(&two)
    };
    let moved = [turned(&two, &at(2, "strict/two")), copy, file_of(&below)];
    let left = LapseCause::ProjectLeft {
        project: two.project,
    };
    let both = [("tests", left.clone()), ("later", left)];
    let mut files = stopped(Stop::default());
    files.claims = [&[file_of(&one)], &moved[..]].concat();
    let said = held(&confirmed, &files);
    assert_eq!(
        lapse(&said),
        both,
        "a session puts the old file back, and the rules answer again in what the person moved"
    );
    // The one above is stopped, and its own file says another place.
    let above = |claims: &[Claim], projects: &[ProjectAt]| {
        let files = Files {
            stopped: BTreeMap::from([(one.project, Stop::default())]),
            claims: claims.to_vec(),
            ..now(over(&rules(known)[..2], projects))
        };
        held(&confirmed, &files)
    };
    let its_own = [file_of(&two), file_of(&below)];
    let elsewhere = [file_of(&at(2, "strict/two")), file_of(&below)];
    assert_eq!(lapse(&above(&elsewhere, known)), both);
    // It says what it said, whatever project stands above it now.
    let another = ProjectAt {
        parent: Some(project(9)),
        ..two.clone()
    };
    let same = above(&its_own, &[at(9, "clients"), another]);
    assert_eq!(lapse(&same), [], "its file says what was confirmed");
    // A rule that asked there and that nobody confirmed goes with a move, and not with a stop.
    let asks = rule("asks-first", ask("rm*"));
    let elsewhere = [of_clients("tools", yes("cargo*"), &[at(5, "tools")])];
    let tools = over(&elsewhere, &[one.clone(), two.clone(), at(5, "tools")]);
    let asked = |claims: &[Claim], place: &ProjectAt| {
        let mut files = Files {
            stopped: BTreeMap::from([(two.project, Stop::default())]),
            claims: claims.to_vec(),
            asked: vec![asks_in(&asks, std::slice::from_ref(place))],
            ..now(over(&elsewhere, &[one.clone(), at(5, "tools")]))
        };
        files.list.rules.push(asks.clone());
        held(&tools, &files)
    };
    let went = LapseCause::AskingRuleWent {
        rule: asks.name.clone(),
        project: None,
    };
    assert_eq!(lapse(&asked(&its_own, &two)), []);
    assert_eq!(lapse(&asked(&moved, &two)), [("tools", went)]);
    assert_eq!(lapse(&asked(&its_own, &at(2, "two"))), []);
    // What the file of the installation says is known, also while the project is stopped.
    let mut tools = stopped(Stop::default());
    tools.list.rules[0].names = vec!["tools".to_owned()];
    assert_eq!(
        lapse(&held(&confirmed, &tools)),
        [("tests", LapseCause::Changed {})]
    );
    // Back at its place it is what was confirmed, and at another place it is another.
    assert_eq!(lapse(&held(&confirmed, &now(confirmed.clone()))), []);
    let other = [one, at(2, "clients/other")];
    let said = held(&confirmed, &now(over(&rules(&other), &other)));
    assert_eq!(force(&said), ["own"], "at another place it is another one");
}

/// A session can write thousands of rules into the installation's file, and take them out again. A rule is held
/// against those of its name alone, and one that asked and went is looked for once, whatever the number of the
/// rules that answer.
#[test]
fn thousands_of_rules_are_held_against_few_others() {
    const MANY: usize = 1_000;
    let (clients, shop) = (at(1, "clients"), at(2, "clients/shop"));
    let projects = [clients, shop];
    let answers = |n: usize| rule(&format!("yes-{n}"), yes("cargo*"));
    let asks = |n: usize| rule(&format!("ask-{n}"), ask("cargo*"));
    let confirmed: Vec<Spelled> = (0..MANY).map(answers).collect();
    let mut declared = confirmed.clone();
    declared.extend((0..MANY).map(asks));
    let confirmed = over(&confirmed, &projects);
    let took = |files: &Files| {
        list::COMPARED.take();
        let said = held(&confirmed, files);
        let took = list::COMPARED.take();
        assert!(took <= 30 * MANY, "{took} comparisons");
        said
    };
    let mut files = now(over(&declared, &projects));
    let every = |n: usize| asks_in(&asks(n), &projects);
    files.asked = (0..MANY).map(every).collect();
    let said = took(&files);
    assert_eq!(force(&said).len(), 2 * MANY);
    assert_eq!(lapse(&said), []);
    // The last one that asked goes, and every rule that answers lapses for it.
    files.list.rules.pop();
    let said = took(&files);
    assert_eq!(lapse(&said).len(), MANY);
    assert_eq!(force(&said).len(), MANY - 1);
}

/// A half-saved file is no word of the person.
#[test]
fn while_the_own_file_does_not_read_no_rule_answers_and_none_lapses() {
    let own = of_project(project(1), "own", ask("cargo publish*"));
    let confirmed = [&three()[..], std::slice::from_ref(&own)].concat();
    // What the file said before is kept, or nothing of it is known, as at a start of the daemon.
    for declared in [confirmed.clone(), vec![own], Vec::new()] {
        let files = Files {
            reads: false,
            asked: vec![asks_in(&rule("not-now", ask("mv*")), &[])],
            ..now(list_of(&declared))
        };
        let said = held(&list_of(&confirmed), &files);
        assert_eq!(force(&said), ["never", "own"], "{declared:?}");
        assert_eq!(lapse(&said), [], "{declared:?}");
        for (one, rule) in said.listed.iter().zip(&declared) {
            assert_ne!(one.in_force, rule.form.answers(), "{declared:?}");
        }
        let gone: &[usize] = if declared.is_empty() { &[3] } else { &[] };
        assert_eq!(said.gone, gone, "what the file no longer says is not known");
    }
}

/// The person may move a project while the installation's own file does not read, and a session could put
/// the old file of the project back before that one reads again.
#[test]
fn a_project_that_moves_while_the_own_file_does_not_read_lapses_its_rules() {
    let confirmed = list_of(&three());
    for declared in [three().to_vec(), Vec::new()] {
        let customers = at(1, "customers");
        let moved = Files {
            reads: false,
            claims: vec![turned(&at(1, "clients"), &customers)],
            ..now(over(&declared, &[customers]))
        };
        let said = held(&confirmed, &moved);
        let left = LapseCause::ProjectLeft {
            project: project(1),
        };
        assert_eq!(
            lapse(&said),
            [("tests", left.clone()), ("later", left)],
            "{declared:?}"
        );
        assert_eq!(force(&said), ["never"], "{declared:?}");
    }
}

#[test]
fn a_rule_that_changed_its_place_is_said_to_be_moved() {
    let list = |names: &str| -> Vec<Spelled> {
        let made = |name: char| rule(&name.to_string(), ask("rm*"));
        names.chars().map(made).collect()
    };
    let moved = |was: &str, is: &str| -> String {
        let said = of(&list(was), &list(is));
        let moved = said.listed.iter().zip(is.chars());
        moved
            .filter(|(one, _)| one.moved)
            .map(|(_, name)| name)
            .collect()
    };
    assert_eq!(moved("abcd", "abcd"), "");
    assert_eq!(
        moved("abcd", "dabc"),
        "d",
        "one went to the front, and three stand as they stood"
    );
    assert_eq!(moved("abcd", "bcda"), "a");
    assert_eq!(moved("abcd", "axbycd"), "", "a new rule moves none");
    assert_eq!(moved("abcd", "ad"), "", "one that is gone moves none");
    assert_eq!(moved("abcd", "abdc").len(), 1);
    assert_eq!(moved("abcdef", "defabc").len(), 3);
}

/// Two checkouts of one project may each declare a rule of one name. Each is held against its own.
#[test]
fn two_checkouts_of_a_project_each_have_a_rule_of_one_name() {
    let own = |file: &str, pattern| Spelled {
        file: file.to_owned(),
        ..of_project(project(1), "own", ask(pattern))
    };
    let rules = [own("one", "rm*"), own("two", "mv*")];
    let said = of(&rules, &rules);
    let was: Vec<Option<usize>> = said.listed.iter().map(|one| one.was).collect();
    assert_eq!(was, [Some(0), Some(1)]);
    assert!(said.listed.iter().all(|one| !one.changed && !one.moved));
    assert!(said.gone.is_empty());
    let other = of(&rules, &rules[1..]);
    assert_eq!((other.listed[0].was, &other.gone), (Some(1), &vec![0]));
    assert_eq!(force(&other).len(), 2, "the one that is gone still asks");
    // The one says what the other did: each checkout still has a rule that differs from its own.
    let swapped = of(&rules, &[own("one", "mv*"), own("two", "rm*")]);
    assert!(swapped.listed.iter().all(|one| one.changed));
    assert_eq!(force(&swapped).len(), 4, "what was confirmed asks on");
}
