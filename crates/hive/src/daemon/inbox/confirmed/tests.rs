//! The rules of the files held against a confirmation, without a hub: what is in force, what is
//! asked of the writer, and what the API is given.

use hive_core::id::RANDOM_BYTES;
use hive_core::time::Timestamp;
use hive_store::blobs::clean::Clean;
use hive_store::contract::NoSanitizer;

use super::*;
use crate::daemon::inbox::{Behind, Standing};
use crate::daemon::placing::accepted::AcceptedLosses;

/// A rule that says yes, one that takes a recommendation and one that asks.
const RULES: &str = r#"
[[rule]]
name = "tests"
projects = ["shop"]
yes = { classes = ["execute"], patterns = ["cargo test*"], also = ["deletes"] }

[[rule]]
name = "half-an-hour"
recommended = { kinds = ["question"], after = "30m" }

[[rule]]
name = "never-quietly"
ask = { classes = ["connector:tracker"], patterns = ["*--force*"], consequences = ["merges"] }
"#;

/// The project `n` of a case.
fn project(n: u8) -> ProjectId {
    ProjectId::new(Timestamp::MIN, [n; RANDOM_BYTES])
}

/// `RULES` without the rule `name`.
fn without(name: &str) -> String {
    let rules = RULES.split("[[rule]]").skip(1);
    let left = rules.filter(|rule| !rule.contains(&format!("name = \"{name}\"")));
    left.map(|rule| format!("[[rule]]{rule}")).collect()
}

/// What the home of a case with the project `shop` declares by its inbox file `own`.
fn declares(own: &str) -> Arc<Declares> {
    Arc::new(Declares::of_files(Some(own), &[("shop", project(1), None)]))
}

/// A daemon that starts over the files `own`.
fn started(own: &str) -> Confirming {
    Confirming::new(declares(own), Arc::new(Clean))
}

/// The `n`th confirmation of a case, of `rules`.
fn given(n: u8, rules: &BodyRef) -> Confirmation {
    let at = Timestamp::from_unix_millis(i64::from(n)).expect("a time");
    Confirmation {
        event: EventId::new(at, [n; RANDOM_BYTES]),
        at,
        rules: rules.clone(),
        lapsed: BTreeMap::new(),
    }
}

/// A daemon over `RULES`, all of which the person confirmed, with the confirmation.
fn confirmed() -> (Confirming, Confirmation) {
    let mut confirming = started(RULES);
    let rules = confirming
        .shown()
        .declared
        .clone()
        .expect("they can be confirmed");
    let given = given(1, &rules);
    assert!(confirming.take(Some(given.clone())));
    (confirming, given)
}

/// The names of the rules in force.
fn in_force(confirming: &Confirming) -> Vec<&str> {
    confirming.in_force().names()
}

/// What the writer is asked to say of `rules`, which lapsed from `given`.
fn lapse(given: &Confirmation, because: LapseCause, rules: &[&str]) -> Option<Asks> {
    let rules = rules.iter().map(|rule| rule.parse().expect("a name"));
    Some(Asks::Lapse {
        confirmation: given.event,
        rules: BTreeMap::from([(because, rules.collect())]),
    })
}

#[test]
fn a_list_is_the_same_after_its_canonical_form() {
    let mut list = declares(RULES).list().clone();
    assert_eq!((list.projects.len(), list.rules.len()), (1, 3));
    assert_eq!(list.rules[0].holds_in, Reach::Projects(vec![project(1)]));
    assert_eq!(list.rules[1].holds_in, Reach::Everywhere);
    let folder = |node: Option<&str>, folder: &str, repository| ListedFolder {
        node: node.map(|node| node.parse().expect("a name")),
        folder: folder.to_owned(),
        stands: node.is_none(),
        repository,
    };
    let of = Repository {
        common: "/srv/shop/.git".to_owned(),
        checkout: "/srv/one".to_owned(),
    };
    list.projects[0].folders = vec![
        folder(None, "/srv/one", Some(of)),
        folder(None, "/srv/shop", None),
        folder(Some("laptop"), "/srv/shop", None),
    ];
    let text = spelled(&list).text();
    assert_eq!(spelled_in(&text).as_deref(), Some(&list));
    for unknown in [
        text.replacen("\"yes\"", "\"later\"", 1),
        text.replacen("\"deletes\"", "\"launches\"", 1),
        text.replacen("cargo test*", "", 1),
        text.replacen("\"version\":2", "\"version\":3", 1),
        text.replacen("\"everywhere\"", "\"nowhere\"", 1),
        format!("{text} "),
    ] {
        assert_ne!(unknown, text);
        assert_eq!(spelled_in(&unknown), None, "{unknown}");
    }
}

#[test]
fn without_a_confirmation_the_rules_that_ask_are_in_force_and_none_that_answers() {
    let confirming = started(RULES);
    assert_eq!(in_force(&confirming), ["never-quietly"]);
    assert_eq!(confirming.asks(), None, "nothing lapsed");
    let shown = confirming.shown();
    assert_eq!((&shown.confirmed, &shown.refused), (&None, &None));
    let of: Vec<_> = (shown.rules.iter())
        .map(|rule| (rule.in_force, rule.new))
        .collect();
    assert_eq!(of, [(false, true), (false, true), (true, true)]);
    let lines = shown.rules.iter().map(|rule| rule.line);
    assert_eq!(lines.collect::<Vec<_>>(), [Some(2), Some(7), Some(11)]);
}

#[test]
fn what_the_person_was_shown_is_in_force_with_its_confirmation_and_nothing_has_to_be_read() {
    let (confirming, given) = confirmed();
    assert_eq!(
        in_force(&confirming),
        ["tests", "half-an-hour", "never-quietly"]
    );
    assert_eq!(confirming.asks(), None);
    let shown = confirming.shown();
    assert_eq!(
        shown.confirmed.as_ref().map(|one| one.event),
        Some(given.event)
    );
    assert_eq!(shown.declared, Some(given.rules));
    assert!(
        shown
            .rules
            .iter()
            .all(|rule| rule.in_force && !rule.new && rule.was.is_none())
    );
}

/// Whether the rule `tests` stands behind a yes that it gave after `given`, the confirmation of the log.
fn behind(confirming: &Confirming, given: &Confirmation) -> Behind {
    let at = Timestamp::from_unix_millis(60_000).expect("a time");
    let standing = Standing::new(
        Arc::clone(confirming.in_force()),
        AcceptedLosses::default(),
        at,
    );
    let rule: RuleName = "tests".parse().expect("a name");
    standing.behind((&rule, None), at, Some(given))
}

/// The confirmation of other rules than those that the files declare now, as after a restart.
#[test]
fn no_rule_answers_until_the_confirmed_rules_are_read_and_a_body_that_is_gone_confirms_nothing() {
    let (whole, given) = confirmed();
    let text = whole.canonical().to_owned();
    let fresh = || {
        let mut confirming = started(&without("half-an-hour"));
        confirming.take(Some(given.clone()));
        confirming
    };
    let mut confirming = fresh();
    assert_eq!(
        in_force(&confirming),
        ["never-quietly"],
        "nobody read what was confirmed"
    );
    assert_eq!(confirming.asks(), Some(Asks::Body(given.rules.clone())));
    assert_eq!(confirming.shown().confirmed, None);
    assert_eq!(behind(&confirming, &given), Behind::NotCompared);
    confirming.read(given.rules.clone(), Some(&text));
    assert_eq!(in_force(&confirming), ["tests", "never-quietly"]);
    assert_eq!(behind(&confirming, &given), Behind::Stands);
    confirming.declare(declares("[[rule"));
    assert_eq!(behind(&confirming, &given), Behind::NotCompared);
    confirming.declare(declares(&without("half-an-hour")));
    assert_eq!(behind(&confirming, &given), Behind::Stands);
    assert_eq!(
        confirming.asks(),
        lapse(&given, LapseCause::TakenOut {}, &["half-an-hour"])
    );
    assert_eq!(confirming.shown().gone.len(), 1);

    for body in [
        None,
        Some("{\"form\":\"hive.standing_rules\",\"version\":1,\"projects\":[],\"rules\":[] }"),
    ] {
        let mut confirming = fresh();
        confirming.read(given.rules.clone(), body);
        assert_eq!(in_force(&confirming), ["never-quietly"], "{body:?}");
        assert_eq!(behind(&confirming, &given), Behind::Over, "{body:?}");
        assert_eq!(
            confirming.asks(),
            None,
            "it is not asked for again: {body:?}"
        );
        assert_eq!(confirming.shown().confirmed, None, "{body:?}");
        assert!(
            confirming.shown().rules.iter().all(|rule| rule.new),
            "{body:?}"
        );
    }
}

/// The hole that the lapse closes: whoever writes the file takes a rule out and writes it back.
#[test]
fn a_rule_that_was_taken_out_and_written_back_stays_out_until_the_log_says_so_and_after() {
    let (mut confirming, given) = confirmed();
    let asks = lapse(&given, LapseCause::TakenOut {}, &["half-an-hour"]);
    confirming.declare(declares(&without("half-an-hour")));
    assert_eq!(
        in_force(&confirming),
        ["tests", "never-quietly"],
        "in the same step"
    );
    assert_eq!(confirming.asks(), asks);
    confirming.declare(declares(RULES));
    assert_eq!(in_force(&confirming), ["tests", "never-quietly"]);
    assert_eq!(confirming.asks(), asks, "the store has not taken it");
    // The projections start again from the beginning of the log, and hold no confirmation then.
    assert!(confirming.take(None));
    assert_eq!(in_force(&confirming), ["never-quietly"]);
    assert_eq!(confirming.asks(), None);
    assert!(confirming.take(Some(given.clone())));
    assert_eq!(in_force(&confirming), ["tests", "never-quietly"]);
    assert_eq!(confirming.asks(), asks, "what was noticed is not forgotten");
    let rule: RuleName = "half-an-hour".parse().expect("a name");
    let said = Confirmation {
        lapsed: BTreeMap::from([(rule, LapseCause::TakenOut {})]),
        ..given.clone()
    };
    assert!(confirming.take(Some(said)));
    assert_eq!(confirming.asks(), None, "the log says it");
    assert_eq!(in_force(&confirming), ["tests", "never-quietly"]);
    let shown = &confirming.shown().rules[1];
    assert_eq!(
        (shown.in_force, &shown.lapsed),
        (false, &Some(RuleLapse::TakenOut))
    );
    assert_eq!(confirming.shown().declared, Some(given.rules.clone()));
    // The person confirms the same rules once more.
    assert!(confirming.take(Some(super::tests::given(2, &given.rules))));
    assert_eq!(
        in_force(&confirming),
        ["tests", "half-an-hour", "never-quietly"]
    );
    assert_eq!(confirming.asks(), None);
}

#[test]
fn every_rule_that_answers_waits_once_an_asking_rule_that_nobody_confirmed_went() {
    let (mut confirming, given) = confirmed();
    let more = format!("{RULES}\n[[rule]]\nname = \"asks-first\"\nask = {{}}\n");
    confirming.declare(declares(&more));
    assert_eq!(
        in_force(&confirming),
        ["tests", "half-an-hour", "never-quietly", "asks-first"]
    );
    assert_eq!(confirming.asks(), None);
    confirming.declare(declares(RULES));
    let because = LapseCause::AskingRuleWent {
        rule: "asks-first".parse().expect("a name"),
        project: None,
    };
    assert_eq!(in_force(&confirming), ["never-quietly"]);
    let asks = lapse(&given, because, &["half-an-hour", "tests"]);
    assert_eq!(confirming.asks(), asks);
    let said = &confirming.shown().rules[0].lapsed;
    let rule = "asks-first".parse().expect("a name");
    assert_eq!(said, &Some(RuleLapse::AskingRuleWent { rule }));
    // Once the person confirmed the rules without it, it is of the past.
    assert!(confirming.take(Some(super::tests::given(2, &given.rules))));
    assert_eq!(
        in_force(&confirming),
        ["tests", "half-an-hour", "never-quietly"]
    );
    confirming.declare(declares(RULES));
    assert_eq!(confirming.asks(), None);
}

/// Whether the rule `tests`, as the files declare it, holds in `project`.
fn tests_hold_in(confirming: &Confirming, project: ProjectId) -> bool {
    let mut rules = confirming.declares.list().rules.iter();
    let tests = rules.find(|rule| rule.name.as_str() == "tests");
    confirming
        .in_force()
        .holds(tests.expect("a file declares the rule"), project)
}

/// A project that the home keeps is known at every start, so what became of it is judged then.
#[test]
fn a_project_that_left_its_place_takes_its_rule_with_it_also_while_the_daemon_was_off() {
    let (whole, given) = confirmed();
    let text = whole.canonical().to_owned();
    let at = |projects: &[(&str, ProjectId, Option<&str>)]| {
        Arc::new(Declares::of_files(Some(RULES), projects))
    };
    let restarted = |projects: &[(&str, ProjectId, Option<&str>)]| {
        let mut confirming = Confirming::new(at(projects), Arc::new(Clean));
        confirming.take(Some(given.clone()));
        confirming.read(given.rules.clone(), Some(&text));
        confirming
    };
    let held = tests_hold_in;
    let shop = [("shop", project(1), None)];
    let mut confirming = restarted(&shop);
    assert_eq!(confirming.asks(), None);
    assert!(held(&confirming, project(1)));
    let left = LapseCause::ProjectLeft {
        project: project(1),
    };
    // A rule that names no project was confirmed in this one as well.
    let asks = lapse(&given, left.clone(), &["half-an-hour", "tests"]);
    // Its file goes while the daemon runs, and comes back.
    confirming.declare(at(&[]));
    assert_eq!(
        confirming.asks(),
        None,
        "nobody said that it is another one"
    );
    let shown = confirming.shown();
    assert_eq!(shown.gone_projects.len(), 1);
    assert_eq!(shown.gone_projects[0].was.path, "shop");
    confirming.declare(at(&shop));
    assert_eq!(confirming.asks(), None);
    assert!(held(&confirming, project(1)));
    // It takes another name, and its old one again.
    confirming.declare(at(&[("other", project(1), None)]));
    assert_eq!(confirming.asks(), asks);
    confirming.declare(at(&shop));
    assert_eq!(confirming.asks(), asks);
    assert!(!held(&confirming, project(1)));
    let said = &confirming.shown().rules[0].lapsed;
    let path = "shop".to_owned();
    let project_left = RuleLapse::ProjectLeft {
        project: project(1),
        path,
    };
    assert_eq!(said, &Some(project_left));
    assert_eq!(
        restarted(&[]).asks(),
        None,
        "it went while the daemon was off"
    );
    // After a restart another project stands at its path, or it stands at another one.
    for projects in [
        vec![("shop", project(2), None)],
        vec![("shop", project(2), None), ("other", project(1), None)],
        vec![("other", project(1), None), ("third", project(3), None)],
    ] {
        let confirming = restarted(&projects);
        assert_eq!(confirming.asks(), asks, "{projects:?}");
        assert!(!held(&confirming, project(1)) && !held(&confirming, project(2)));
        assert_ne!(confirming.shown().declared, Some(given.rules.clone()));
    }
}

/// A session writes a project file of its own that names a confirmed project as the parent. The rule
/// of that one is not confirmed for it.
#[test]
fn a_project_that_comes_to_stand_below_a_confirmed_one_is_not_covered_by_its_rule() {
    let (mut confirming, given) = confirmed();
    let holds = |confirming: &Confirming| [1, 2].map(|n| tests_hold_in(confirming, project(n)));
    assert_eq!(holds(&confirming), [true, false]);
    let two = [("shop", project(1), None), ("shop/new", project(2), None)];
    confirming.declare(Arc::new(Declares::of_files(Some(RULES), &two)));
    assert_eq!(
        holds(&confirming),
        [true, false],
        "a project that came under a confirmed one has its rule, and nobody confirmed it there"
    );
    assert_eq!(confirming.asks(), None, "nothing lapses");
    let shown = confirming.shown();
    let held = |says: &SpelledRule| match &says.holds_in {
        RuleReach::Projects { projects } => projects.clone(),
        other => panic!("a rule of projects: {other:?}"),
    };
    assert_eq!(held(&shown.rules[0].says), [project(1), project(2)]);
    let new = &shown.projects[1];
    assert_eq!(
        (new.new, new.says.path.as_str(), new.says.parent),
        (true, "shop/new", Some(project(1))),
        "the person sees it, with the project above it"
    );
    let was = shown.rules[0].was.as_ref().expect("what was confirmed");
    assert_eq!(held(was), [project(1)]);
    let whole = shown.declared.clone().expect("a hash");
    assert_ne!(whole, given.rules);
    assert!(confirming.take(Some(super::tests::given(2, &whole))));
    assert_eq!(holds(&confirming), [true, true]);
}

/// The parent of a project is a part of what was confirmed: another project of the same path is
/// another place, with other rules above it.
#[test]
fn a_project_below_another_one_of_the_same_path_is_not_the_confirmed_one() {
    let own = RULES.replace("[\"shop\"]", "[\"shop/api\", \"shop/later\"]");
    let at = |above: u8| {
        let two = [
            ("shop", project(above), None),
            ("shop/api", project(2), None),
        ];
        Arc::new(Declares::of_files(Some(&own), &two))
    };
    let mut confirming = Confirming::new(at(1), Arc::new(Clean));
    let shown = confirming.shown();
    assert_eq!(
        shown.rules[0].says.names,
        ["shop/api", "shop/later"],
        "the person sees the path at which no project stands"
    );
    let given = given(1, &shown.declared.clone().expect("a hash"));
    confirming.take(Some(given.clone()));
    assert_eq!(in_force(&confirming).len(), 3);
    confirming.declare(at(3));
    // The project below stands where it stood, and the one above it, on which both rules lean, does not.
    let left = LapseCause::ProjectLeft {
        project: project(1),
    };
    let names = ["half-an-hour", "tests"].map(|one| one.parse().expect("a name"));
    let rules = [(left, names.to_vec())];
    let lapse = Asks::Lapse {
        confirmation: given.event,
        rules: rules.into(),
    };
    assert_eq!(confirming.asks(), Some(lapse));
    assert_eq!(in_force(&confirming), ["never-quietly"]);
}

/// A rule that asks in a project and that nobody confirmed took from the others what it asks there.
#[test]
fn every_rule_that_answers_waits_once_an_unconfirmed_asking_rule_lost_a_project() {
    let more =
        format!("{RULES}\n[[rule]]\nname = \"asks-first\"\nprojects = [\"other\"]\nask = {{}}\n");
    let at = |own: &str, projects: &[(&str, ProjectId, Option<&str>)]| {
        Arc::new(Declares::of_files(Some(own), projects))
    };
    let shop = ("shop", project(1), None);
    let both = [shop, ("other", project(2), None)];
    let mut confirming = Confirming::new(at(RULES, &[shop]), Arc::new(Clean));
    let whole = confirming.shown().declared.clone().expect("a hash");
    let given = given(1, &whole);
    confirming.take(Some(given.clone()));
    // The project comes to stand at its path after the rule was read.
    confirming.declare(at(&more, &[shop]));
    confirming.declare(at(&more, &both));
    assert_eq!(confirming.asks(), None);
    confirming.declare(at(&more, &[shop]));
    let because = LapseCause::AskingRuleWent {
        rule: "asks-first".parse().expect("a name"),
        project: None,
    };
    let asks = lapse(&given, because, &["half-an-hour", "tests"]);
    assert_eq!(confirming.asks(), asks);
    confirming.declare(at(&more, &both));
    assert_eq!(confirming.asks(), asks, "also where the project comes back");
}

#[test]
fn rules_that_nobody_can_be_shown_whole_have_no_hash_and_say_why() {
    // Words that were masked are no whole either (`Words::shows`, which its own test holds).
    let confirming = Confirming::new(declares(RULES), Arc::new(NoSanitizer));
    let shown = confirming.shown();
    assert_eq!(shown.refused, Some(RulesRefused::NotPassed {}));
    assert_eq!((&shown.declared, shown.rules.len()), (&None, 0));
    assert_eq!(shown.projects.len(), 0);
    let many = |rules: usize| -> String {
        let pattern = "a".repeat(256);
        let rule =
            |n| format!("[[rule]]\nname = \"r-{n}\"\nask = {{ patterns = [\"{pattern}\"] }}\n");
        (0..rules).map(rule).collect()
    };
    let confirming = started(&many(150));
    assert!(confirming.canonical().len() <= RULES_MOST);
    assert_eq!(confirming.shown().refused, None);
    // The file named is the one whose rules take the most, not one beside it.
    let short = "[[rule]]\nname = \"short\"\nask = { patterns = [\"rm\"] }\n";
    let both = Declares::of_files(Some(&many(200)), &[("shop", project(1), Some(short))]);
    let confirming = Confirming::new(Arc::new(both), Arc::new(Clean));
    assert!(confirming.canonical().len() > RULES_MOST);
    let shown = confirming.shown();
    let file = Path::new("home").join("inbox.toml").display().to_string();
    let bytes = u32::try_from(confirming.canonical().len()).expect("a length");
    assert_eq!(shown.refused, Some(RulesRefused::TooLong { bytes, file }));
    assert_eq!((&shown.declared, shown.rules.len()), (&None, 0));
    assert_eq!(shown.projects.len(), 0);

    let broken = "[[rule]]\nname = 1\n";
    let projects = [("shop", project(1), Some(broken))];
    let of_project = Declares::of_files(Some(RULES), &projects);
    let confirming = Confirming::new(Arc::new(of_project), Arc::new(Clean));
    let shown = confirming.shown();
    let of_shop = Path::new("home/projects/shop/inbox.toml");
    let files = vec![
        of_shop
            .components()
            .collect::<PathBuf>()
            .display()
            .to_string(),
    ];
    assert_eq!(shown.refused, Some(RulesRefused::Unread { files }));
    assert_eq!((&shown.declared, shown.rules.len()), (&None, 3));
}

/// Rules that the answer does not give name no folder that falls, and before the first confirmation none does.
#[test]
fn no_folder_falls_where_nobody_confirmed_or_the_rules_are_not_given() {
    assert!(started(RULES).falling().is_none());
    let (mut confirming, _) = confirmed();
    assert!(confirming.falling().is_some());
    let pattern = "a".repeat(256);
    let rule = |n| format!("[[rule]]\nname = \"r-{n}\"\nask = {{ patterns = [\"{pattern}\"] }}\n");
    let long: String = (0..200).map(rule).collect();
    confirming.declare(declares(&long));
    let refused = &confirming.shown().refused;
    assert!(
        matches!(refused, Some(RulesRefused::TooLong { .. })),
        "{refused:?}"
    );
    assert!(confirming.falling().is_none());
    confirming.declare(declares(RULES));
    assert!(confirming.falling().is_some());

    let mut hidden = Confirming::new(declares(RULES), Arc::new(NoSanitizer));
    let canonical = hidden.canonical.0.clone();
    hidden.take(Some(given(1, &canonical)));
    assert!(
        hidden
            .confirmed()
            .is_some_and(|list| !list.rules.is_empty())
    );
    assert!(hidden.falling().is_none());
}

/// A file that a hand saves half lapses nothing, and nothing answers meanwhile.
#[test]
fn a_file_that_does_not_read_for_a_moment_lapses_nothing() {
    let (mut confirming, _) = confirmed();
    confirming.declare(declares("[[rule]]\nname = \"te"));
    assert_eq!(in_force(&confirming), ["never-quietly"]);
    assert_eq!(confirming.asks(), None);
    confirming.declare(declares(RULES));
    assert_eq!(
        in_force(&confirming),
        ["tests", "half-an-hour", "never-quietly"]
    );
}

/// A sign that a screen does not show makes a pattern look like another one, so the person is told.
#[test]
fn a_rule_that_holds_a_hidden_sign_says_so() {
    let hidden = RULES.replace("cargo test*", "cargo test\u{202e}*");
    let confirming = started(&hidden);
    let shown = confirming.shown();
    let signs: Vec<bool> = shown.rules.iter().map(|rule| rule.hidden_signs).collect();
    assert_eq!(signs, [true, false, false]);
    assert!(!shown.projects[0].hidden_signs);
    let mut project = shown.projects[0].says.clone();
    project.folders.push(RuleFolder {
        node: None,
        folder: "/srv/sh\u{200b}op".to_owned(),
        stands: true,
        repository: None,
    });
    assert!(hides(&project));
}

/// The daemon says where the rules that wait stand, and never what they say, and what the person confirms with
/// them beyond what Hive has read.
#[test]
fn the_rules_that_wait_are_said_by_their_places() {
    let takes = |n: usize| {
        let form = r#"recommended = { kinds = ["question"], after = "30m" }"#;
        format!("[[rule]]\nname = \"take-{n}\"\n{form}\n")
    };
    assert_eq!(confirmed().0.waits(), None);
    assert_eq!(started("").waits(), None);
    let of = |own: &str| started(own).waits().map(str::to_owned);
    let said = of(RULES).expect("two wait");
    let file = Path::new("home").join("inbox.toml");
    let covers = "A rule answers in everything below a listed folder, also in a project there that Hive has not read yet. Hive reads a project once a session starts in it.";
    let places = format!(": {0} line 2, {0} line 7. {covers}", file.display());
    assert!(
        said.contains("2 would answer") && said.ends_with(&places),
        "{said}"
    );
    assert!(!said.contains("half-an-hour"), "{said}");
    let many: String = (0..13).map(takes).collect();
    let said = of(&many).expect("thirteen wait");
    assert!(
        said.contains("13 would answer") && said.ends_with(&format!(" and 3 more. {covers}")),
        "{said}"
    );
}

/// The hub is given what came in one step and swaps the comparison in in another. What came between is still due, and a
/// comparison of what was replaced since says nothing.
#[test]
fn a_comparison_holds_for_what_it_was_made_of_alone() {
    let mut rules = Comparisons::new(started(RULES));
    assert!(!rules.is_due() && rules.due().is_none());
    rules.declare(declares(&without("tests")));
    let first = rules.due().expect("the files came").run();
    let same = rules.due().expect("it is still due").run();
    rules.declare(declares(&without("never-quietly")));
    assert!(rules.made(first).0);
    assert_eq!(
        rules.now().declares.list().rules.len(),
        2,
        "the first files"
    );
    assert_eq!(in_force(rules.now()), ["never-quietly"]);
    assert!(rules.is_due(), "the second files came meanwhile");
    assert!(
        !rules.made(same).0,
        "it is of a comparison that was replaced"
    );
    assert_eq!(in_force(rules.now()), ["never-quietly"]);
    let second = rules.due().expect("the second files").run();
    assert!(rules.made(second).0 && !rules.is_due());
    assert_eq!(in_force(rules.now()), Vec::<&str>::new());
}

/// The person confirms what they were shown. A scan may give other files before that confirmation is compared: it is of
/// the files from before, whatever comes with it, so a rule that went since lapses.
#[test]
fn a_confirmation_that_is_compared_with_later_files_is_of_those_that_were_shown() {
    let mut rules = Comparisons::new(started(RULES));
    let shown = rules.now().shown().declared.clone().expect("a reference");
    assert!(rules.take(Some(given(1, &shown))));
    assert!(!rules.take(Some(given(1, &shown))), "nothing else came");
    rules.declare(declares(&without("half-an-hour")));
    let compared = rules.due().expect("both came").run();
    assert!(rules.made(compared).0 && !rules.is_due());
    assert_eq!(in_force(rules.now()), ["tests", "never-quietly"]);
    let gone = lapse(
        &given(1, &shown),
        LapseCause::TakenOut {},
        &["half-an-hour"],
    );
    assert_eq!(rules.now().asks(), gone);
    // A body that the store does not hold any more is compared as any other thing that came.
    let other = SpelledRules::new(Vec::new(), Vec::new()).reference();
    rules.take(Some(given(2, &other)));
    let compared = rules.due().expect("a confirmation").run();
    assert!(rules.made(compared).0);
    assert_eq!(rules.now().asks(), Some(Asks::Body(other.clone())));
    rules.read(other, None);
    let compared = rules.due().expect("the body").run();
    assert!(rules.made(compared).0 && !rules.is_due());
    assert_eq!(rules.now().asks(), None);
    assert_eq!(in_force(rules.now()), ["never-quietly"]);
}
