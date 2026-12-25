//! Tests of the settings of a project and of where each comes from.

use std::path::Path;

use hive_core::strategy::config;
use proptest::prelude::*;

use super::super::tests::{
    checkout, given, handle, id, landscape, loaded, projects, snapshot_with, world,
};
use super::{Edge, Settings, Sourced, settings};
use crate::kinds::project::{AccountSelector, HandlePattern};
use crate::registry::Snapshot;
use crate::sketch::{Marked, sketches};

fn known(snapshot: &Snapshot, project: usize) -> Settings {
    settings(snapshot, id(project), None).unwrap_or_else(|why| {
        panic!("project {project}: {why}: {:?}", snapshot.problems());
    })
}

/// A value as `<value> <project> <file>:<line>`.
fn said<T>(one: &Sourced<T>, value: impl Fn(&T) -> String) -> String {
    let Sourced { value: of, source } = one;
    let project: Vec<&str> = source
        .project
        .names()
        .iter()
        .map(|name| name.as_str())
        .collect();
    let file = source.file.replace('\\', "/");
    format!("{} {} {file}:{}", value(of), project.join("/"), source.line)
}

/// The page whose sketches are resolved. `tools/ci/scope.mjs` finds the page by this path.
const PAGE: &str = "../../docs/concepts/project.md";

/// The two sketches of the page, a repository below a sealed project that the home keeps, give the values
/// that the page writes, each with the file and the line that it stands at in its sketch.
#[test]
fn the_sketches_of_the_page_resolve_to_what_it_says_each_with_its_source() {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join(PAGE);
    let page = std::fs::read_to_string(&page).unwrap_or_else(|error| panic!("{PAGE}: {error}"));
    let page = page.replace("\r\n", "\n");
    // The grouping above, and the file by which the person keeps the repository of the second sketch.
    const SHOP: &str = "0193a5b2-7c00-7abc-8def-0123456789ab";
    let mut files = vec![
        (
            "projects/clients".to_owned(),
            "id = \"019af463-8f9b-7001-8203-040506070809\"\n".to_owned(),
        ),
        (
            "projects/clients/acme/shop-backend".to_owned(),
            format!("id = \"{SHOP}\"\n"),
        ),
    ];
    for sketch in sketches("docs/concepts/project.md", &page) {
        if let Marked::File(path) = &sketch.marked
            && path.path.as_str() == "project.toml"
        {
            let folder = match &path.kept {
                Some(kept) => format!("projects/{kept}"),
                None => "shop".to_owned(),
            };
            files.push((folder, sketch.text));
        }
    }
    assert_eq!(
        files.len(),
        4,
        "the two sketches, the grouping `clients` and the kept file"
    );
    let snapshot = loaded(&files, &[]);
    let project = SHOP
        .parse()
        .unwrap_or_else(|_| panic!("the id of the page"));
    let of = settings(&snapshot, project, None).unwrap_or_else(|why| panic!("{why}"));

    let line = |folder: &str, text: &str| {
        let at = files.iter().find(|(of, _)| of == folder);
        let at = at.and_then(|(_, file)| file.lines().position(|one| one.starts_with(text)));
        at.map_or_else(|| panic!("{folder} has a line {text}"), |at| at + 1)
    };
    let acme = |text: &str| {
        let line = line("projects/clients/acme", text);
        format!("clients/acme home/projects/clients/acme/project.toml:{line}")
    };
    let shop = |text: &str| {
        let line = line("shop", text);
        format!("clients/acme/shop-backend shop/.hive/project.toml:{line}")
    };
    let Some(Edge::Sealed(source)) = of.edge.clone() else {
        panic!("{:?}", of.edge);
    };
    let sealed = Sourced { value: (), source };
    assert_eq!(
        said(&sealed, |()| "sealed".to_owned()),
        format!("sealed {}", acme("sealed"))
    );
    let swarm = of.defaults.swarm.as_ref();
    assert_eq!(
        swarm.map(|one| said(one, ToString::to_string)),
        Some(format!("feature-delivery {}", shop("swarm")))
    );
    let dollars = |money: &hive_core::cost::Money| (money.micros() / 1_000_000).to_string();
    let per_run: Vec<String> = of
        .limits
        .budget_per_run
        .iter()
        .map(|one| said(one, dollars))
        .collect();
    assert_eq!(per_run, [format!("40 {}", shop("budget_per_run_usd"))]);
    let per_day: Vec<String> = of
        .limits
        .budget_per_day
        .iter()
        .map(|one| said(one, dollars))
        .collect();
    assert_eq!(per_day, [format!("80 {}", acme("budget_per_day_usd"))]);
    let tags = |list: &Vec<AccountSelector>| format!("{list:?}");
    let accounts: Vec<String> = of
        .limits
        .accounts
        .iter()
        .map(|one| said(one, tags))
        .collect();
    let listed = "acme".parse().map(|tag| vec![AccountSelector::Tag(tag)]);
    let listed = listed.unwrap_or_else(|_| panic!("a tag"));
    assert_eq!(
        accounts,
        [format!("{} {}", tags(&listed), acme("accounts"))]
    );
    let landscapes = of.limits.landscapes.iter();
    let landscapes: Vec<String> = landscapes
        .map(|one| said(one, |list| list[0].to_string()))
        .collect();
    assert_eq!(landscapes, [format!("acme {}", acme("landscapes"))]);
    let handles = of.limits.handles.iter();
    let first = |list: &Vec<HandlePattern>| list[0].as_str().to_owned();
    let handles: Vec<String> = handles.map(|one| said(one, first)).collect();
    assert_eq!(handles, [format!("vault:acme/* {}", acme("handles"))]);
}

#[test]
fn the_nearest_default_wins_each_role_by_itself_and_no_default_crosses_a_seal() {
    let snapshot = world(&[
        (
            "projects/top",
            1,
            "[defaults]\nswarm = \"wide\"\nharness = \"codex\"\nskills = [\"a\", \"b\"]\ntiers = { reviewer = \"deep\", tester = \"fast\" }\n",
        ),
        (
            "shop",
            2,
            "name = \"shop\"\nparent = \"top\"\n[defaults]\nswarm = \"own\"\nskills = [\"c\"]\ntiers = { reviewer = \"max\" }\n",
        ),
        // What the home says goes before what the checkout does.
        (
            "projects/top/shop",
            2,
            "[defaults]\nworkflows = [\"kept\"]\ntiers = { writer = \"deep\" }\n",
        ),
        ("clone", 5, "name = \"clone\"\nparent = \"top\"\n"),
        ("projects/top/shut", 3, "sealed = true\n"),
        ("projects/top/shut/below", 4, ""),
    ]);
    let of = known(&snapshot, 2).defaults;
    let text = |one: Option<String>| one.unwrap_or_default();
    assert_eq!(
        text(of.swarm.as_ref().map(|one| said(one, ToString::to_string))),
        "own top/shop shop/.hive/project.toml:5"
    );
    assert_eq!(
        text(
            of.harness
                .as_ref()
                .map(|one| said(one, ToString::to_string))
        ),
        "codex top home/projects/top/project.toml:4"
    );
    // A list is replaced whole.
    assert_eq!(of.skills.map(|one| one.value.len()), Some(1));
    let tiers: Vec<String> = of
        .tiers
        .iter()
        .map(|(role, one)| format!("{role} {}", said(one, |tier| format!("{tier:?}"))))
        .collect();
    assert_eq!(
        tiers,
        [
            "reviewer Max top/shop shop/.hive/project.toml:7",
            "tester Fast top home/projects/top/project.toml:6",
            "writer Deep top/shop home/projects/top/shop/project.toml:4",
        ]
    );
    // The last is one that the home does not keep.
    for sealed in [3, 4, 5] {
        let of = known(&snapshot, sealed);
        match of.edge {
            Some(Edge::Sealed(_)) => assert_ne!(sealed, 5),
            Some(Edge::NotKept(_)) => assert_eq!(sealed, 5),
            None => panic!("{sealed} has an edge"),
        }
        let of = of.defaults;
        assert!(
            of.swarm.is_none() && of.harness.is_none() && of.skills.is_none(),
            "{sealed}"
        );
        assert!(of.tiers.is_empty(), "{sealed}");
    }
}

/// Where the home and a checkout both name a default the one of the home stands, and each role that a table
/// gives a tier comes from its own line.
#[test]
fn the_default_of_the_home_goes_before_that_of_the_checkout_and_a_tier_has_its_own_line() {
    let snapshot = world(&[
        (
            "projects/shop",
            1,
            "[defaults]\nswarm = \"home\"\n[defaults.tiers]\nreviewer = \"deep\"\n",
        ),
        (
            "shop",
            1,
            "name = \"shop\"\n[defaults]\nswarm = \"own\"\nharness = \"codex\"\n[defaults.tiers]\nreviewer = \"max\"\ntester = \"fast\"\n",
        ),
    ]);
    let of = known(&snapshot, 1).defaults;
    let named = [
        of.swarm.map(|one| said(&one, ToString::to_string)),
        of.harness.map(|one| said(&one, ToString::to_string)),
    ];
    let home = "home/projects/shop/project.toml";
    assert_eq!(
        named,
        [
            Some(format!("home shop {home}:3")),
            Some("codex shop shop/.hive/project.toml:5".to_owned()),
        ]
    );
    let tiers = of.tiers.iter();
    let tiers: Vec<String> = tiers
        .map(|(role, one)| format!("{role} {}", said(one, |tier| format!("{tier:?}"))))
        .collect();
    assert_eq!(
        tiers,
        [
            format!("reviewer Deep shop {home}:5"),
            "tester Fast shop shop/.hive/project.toml:8".to_owned(),
        ]
    );
}

/// A project that a repository alone declares gives its own defaults to itself, and none to a project of
/// the home below it, neither its own nor those from above it.
#[test]
fn a_project_that_the_home_does_not_keep_hands_no_default_down() {
    let snapshot = world(&[
        ("projects/top", 1, "[defaults]\nharness = \"codex\"\n"),
        (
            "claim",
            2,
            "name = \"mid\"\nparent = \"top\"\n[defaults]\nswarm = \"claimed\"\nconnectors = [\"mail\"]\n",
        ),
        (
            "projects/top/mid/leaf",
            3,
            "[defaults]\nskills = [\"own\"]\n",
        ),
    ]);
    let of = known(&snapshot, 2).defaults;
    assert!(of.swarm.is_some() && of.connectors.is_some() && of.harness.is_none());
    let leaf = known(&snapshot, 3);
    let Some(Edge::NotKept(source)) = &leaf.edge else {
        panic!("{:?}", leaf.edge);
    };
    assert_eq!(source.file.replace('\\', "/"), "claim/.hive/project.toml");
    let of = leaf.defaults;
    assert!(of.swarm.is_none() && of.connectors.is_none() && of.harness.is_none());
    assert!(of.skills.is_some(), "its own holds");
}

/// An empty list reads as none, so it does not switch off what a project above puts on offer.
#[test]
fn an_empty_list_of_defaults_leaves_the_one_from_above() {
    let snapshot = world(&[
        ("projects/top", 1, "[defaults]\nconnectors = [\"mail\"]\n"),
        ("projects/top/shop", 2, "[defaults]\nconnectors = []\n"),
    ]);
    let of = known(&snapshot, 2).defaults.connectors;
    let of = of.map(|one| (one.value.len(), one.source.line));
    assert_eq!(of, Some((1, 3)));
}

/// Of several projects past which nothing is handed down the nearest is shown.
#[test]
fn the_nearest_edge_is_shown() {
    let snapshot = world(&[
        ("projects/top", 1, "sealed = true\n"),
        ("projects/top/mid", 2, "sealed = true\n"),
        ("projects/top/mid/leaf", 3, ""),
        ("projects/top/open", 4, ""),
    ]);
    for (project, nearest) in [(1, "top"), (2, "top/mid"), (3, "top/mid"), (4, "top")] {
        let Some(Edge::Sealed(source)) = known(&snapshot, project).edge else {
            panic!("{project} lies behind a seal");
        };
        let sealed = Sourced { value: (), source };
        let file = format!("home/projects/{nearest}/project.toml:2");
        assert_eq!(
            said(&sealed, |()| "sealed".to_owned()),
            format!("sealed {nearest} {file}"),
            "{project}"
        );
    }
}

#[test]
fn the_defaults_are_those_of_the_checkout_that_is_asked_about_and_the_limits_those_of_each() {
    let file = |swarm: &str, cap: u32| {
        format!(
            "name = \"shop\"\n[defaults]\nswarm = \"{swarm}\"\n[limits]\nbudget_per_run_usd = {cap}\n"
        )
    };
    let (one, two) = (file("one", 40), file("two", 20));
    let snapshot = world(&[("a", 1, one.as_str()), ("b", 1, two.as_str())]);
    for (own, swarm) in [(None, "one"), (Some("a"), "one"), (Some("b"), "two")] {
        let own = own.map(checkout);
        let of = settings(&snapshot, id(1), own.as_ref()).unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(
            of.defaults.swarm.map(|one| one.value.to_string()),
            Some(swarm.to_owned())
        );
        let caps: Vec<u64> = of
            .limits
            .budget_per_run
            .iter()
            .map(|one| one.value.micros())
            .collect();
        assert_eq!(caps, [20_000_000, 40_000_000]);
    }
}

/// A file that seals its project and has no list lets nothing through, and that is said at its seal.
#[test]
fn a_sealed_project_without_a_list_is_shown_with_an_empty_one_at_its_seal() {
    let snapshot = world(&[("projects/shut", 1, "sealed = true\n")]);
    let of = known(&snapshot, 1).limits;
    let lists = of
        .handles
        .iter()
        .map(|one| (one.value.len(), one.source.line));
    assert_eq!(lists.collect::<Vec<_>>(), [(0, 2)]);
    assert_eq!((of.accounts.len(), of.landscapes.len()), (1, 1));
    // A list that it writes empty is shown at its own line.
    for (text, line) in [
        (
            "sealed = true\n[limits]\nbudget_per_run_usd = 1\naccounts = []\n",
            5,
        ),
        ("sealed = true\n[limits]\nbudget_per_run_usd = 1\n", 2),
        ("sealed = true\nlimits = { accounts = [] }\n", 3),
    ] {
        let snapshot = world(&[("projects/shut", 1, text)]);
        let of = known(&snapshot, 1).limits.accounts;
        let of: Vec<_> = of
            .iter()
            .map(|one| (one.value.len(), one.source.line))
            .collect();
        assert_eq!(of, [(0, line)], "{text}");
    }
    // One that the home does not keep is given no handle and no landscape, which is said at its id. Its
    // work may run on any account.
    let snapshot = world(&[("clone", 1, "name = \"clone\"\n")]);
    let of = known(&snapshot, 1).limits;
    let lists = of
        .handles
        .iter()
        .map(|one| (one.value.len(), one.source.line));
    assert_eq!(lists.collect::<Vec<_>>(), [(0, 1)]);
    assert_eq!((of.accounts.len(), of.landscapes.len()), (0, 1));
}

/// The list of accounts above a project is left aside where each of its files seals it, whoever keeps it,
/// and those of handles where the home does.
#[test]
fn the_accounts_above_are_left_aside_where_every_file_seals_and_the_handles_where_the_home_does() {
    const TOP: &str = "[limits]\naccounts = [\"tag:top\"]\nhandles = [\"vault:top/*\"]\n";
    let own = |sealed: bool| {
        format!(
            "name = \"shop\"\nparent = \"top\"\nsealed = {sealed}\n[limits]\naccounts = [\"tag:own\"]\nhandles = [\"vault:own/*\"]\n"
        )
    };
    let (open, sealed) = (own(false), own(true));
    // What the home says of the project, if anything, what its checkout says, and whether the lists of
    // `top` hold it.
    for (home, checkout, accounts, handles) in [
        (Some("sealed = true\n"), &open, true, false),
        (Some("sealed = true\n"), &sealed, false, false),
        (Some(""), &sealed, true, true),
        (None, &sealed, false, true),
        (None, &open, true, true),
    ] {
        let mut files = vec![("projects/top", 1, TOP), ("shop", 2, checkout.as_str())];
        files.extend(home.map(|text| ("projects/top/shop", 2, text)));
        let of = known(&world(&files), 2).limits;
        let from_top = |file: &str| {
            file.replace('\\', "/")
                .ends_with("projects/top/project.toml")
        };
        let of_accounts = of.accounts.iter().any(|one| from_top(&one.source.file));
        let of_handles = of.handles.iter().any(|one| from_top(&one.source.file));
        assert_eq!(
            (of_accounts, of_handles),
            (accounts, handles),
            "{home:?} {checkout}"
        );
    }
}

proptest! {
    #![proptest_config(config())]

    /// The lists that are shown let through what the work is given, and nothing else.
    #[test]
    fn the_lists_that_are_shown_are_those_that_hold(projects in projects()) {
        let snapshot = snapshot_with(&projects, &|_, _| String::new());
        for project in 1..=projects.len() {
            let of = known(&snapshot, project).limits;
            let is_shown = |what: &str| match what.contains(':') {
                true => of.handles.iter().all(|list| {
                    let asked = handle(what);
                    list.value.iter().any(|pattern| pattern.covers(&asked))
                }),
                false => {
                    let asked = landscape(what);
                    of.landscapes.iter().all(|list| list.value.contains(&asked))
                }
            };
            for (what, is_given) in given(&snapshot, project) {
                prop_assert_eq!(is_shown(what), is_given, "{} of {}", what, project);
            }
        }
    }

    /// No budget of a project is wider than one of the project above it, across a seal too: the least cap
    /// that binds the project is at most the least that binds its parent.
    #[test]
    fn no_budget_is_wider_than_that_of_the_project_above(
        projects in projects(),
        caps in proptest::collection::vec(
            (proptest::option::of(1_u32..100), proptest::option::of(1_u32..100)),
            21,
        ),
    ) {
        let written = |cap: Option<u32>, key: &str| {
            cap.map_or_else(String::new, |cap| format!("{key} = {cap}\n"))
        };
        // Three files of a project at most, each with two caps of its own.
        let snapshot = snapshot_with(&projects, &|project, file| {
            let (run, day) = caps[(project - 1) * 3 + file];
            written(run, "budget_per_run_usd") + &written(day, "budget_per_day_usd")
        });
        for (at, (parent, _)) in projects.iter().enumerate() {
            if *parent == 0 {
                continue;
            }
            let (own, above) = (known(&snapshot, at + 1).limits, known(&snapshot, *parent).limits);
            for (own, above) in [
                (own.budget_per_run, above.budget_per_run),
                (own.budget_per_day, above.budget_per_day),
            ] {
                if let Some(above) = above.first() {
                    let own = own.first().map(|cap| cap.value);
                    prop_assert!(own.is_some_and(|own| own <= above.value));
                }
            }
        }
    }
}

#[test]
fn a_project_that_is_not_known_has_no_settings() {
    let snapshot = world(&[("shop", 1, "name = \"shop\"\nparent = \"gone\"\n")]);
    assert!(settings(&snapshot, id(1), None).is_err());
}
