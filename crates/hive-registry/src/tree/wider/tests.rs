//! Tests of the limits that are wider than those of a project above.

use super::super::seal::is_within;
use super::super::tests::{checkout, id, world};
use super::{Lists, wider};
use crate::kinds::project::{HandlePattern, LimitsDefinition};

/// Each finding as its project, its place and the project whose file holds.
fn found(files: &[(&str, usize, &str)]) -> Vec<(usize, String, usize)> {
    let snapshot = world(files);
    let number = |of| {
        (1..10)
            .find(|project| id(*project) == of)
            .unwrap_or_default()
    };
    let found = wider(&snapshot);
    (found.iter())
        .map(|one| {
            let (file, above) = (&one.file.definition, &one.above.definition);
            (number(file.id), one.at(), number(above.id))
        })
        .collect()
}

const TOP: &str = "[limits]\nbudget_per_run_usd = 40\nbudget_per_day_usd = 80\nlandscapes = [\"a\", \"b\"]\nhandles = [\"vault:a/*\"]\naccounts = [\"tag:own\"]\n";

#[test]
fn each_limit_that_is_wider_than_the_one_above_is_found_at_its_value() {
    let wide = "name = \"shop\"\nparent = \"top\"\n[limits]\nbudget_per_run_usd = 41\nbudget_per_day_usd = 81\nlandscapes = [\"a\", \"c\"]\nhandles = [\"vault:a/b\", \"vault:b/*\"]\naccounts = [\"tag:else\"]\n";
    let below = "name = \"below\"\nparent = \"top/shop\"\n[limits]\nbudget_per_run_usd = 42\n";
    assert_eq!(
        found(&[
            ("projects/top", 1, TOP),
            ("shop", 2, wide),
            ("below", 3, below)
        ]),
        [
            // The nearest that allows less, once. The snapshot has the repositories by their paths.
            (3, "limits.budget_per_run_usd".to_owned(), 2),
            (2, "limits.budget_per_run_usd".to_owned(), 1),
            (2, "limits.budget_per_day_usd".to_owned(), 1),
            (2, "limits.landscapes[1]".to_owned(), 1),
            (2, "limits.handles[1]".to_owned(), 1),
        ]
    );
}

/// The usual shape: the home keeps the project of a repository, which writes the limits in its own file.
/// Each file is judged by what stands above the project, and the two not by each other.
#[test]
fn a_project_that_the_home_keeps_beside_its_repository_is_judged() {
    let wide = "name = \"shop\"\nparent = \"top\"\n[limits]\nbudget_per_run_usd = 41\nhandles = [\"vault:b/*\"]\n";
    let below = "name = \"below\"\nparent = \"top/shop\"\n[limits]\nbudget_per_run_usd = 42\n";
    let kept = "[limits]\nbudget_per_run_usd = 2\n";
    let in_shape = |kept| {
        found(&[
            ("projects/top", 1, TOP),
            ("projects/top/shop", 2, kept),
            ("projects/top/shop/below", 3, ""),
            ("shop", 2, wide),
            ("below", 3, below),
        ])
    };
    let of_shop = |key: &str| (2, format!("limits.{key}"), 1);
    let expected = |above| {
        let mut all = vec![
            (3, "limits.budget_per_run_usd".to_owned(), above),
            of_shop("budget_per_run_usd"),
            of_shop("handles[0]"),
        ];
        all.sort();
        all
    };
    for text in ["", kept] {
        let mut found = in_shape(text);
        found.sort();
        assert_eq!(found, expected(2), "{text}");
    }
    // One that the home keeps at another path is not judged: which of the two stands above is not known.
    let elsewhere = found(&[
        ("projects/top", 1, TOP),
        ("projects/shop", 2, ""),
        ("shop", 2, wide),
    ]);
    assert_eq!(elsewhere, []);
}

/// A project is held against every one above it, the lists up to and with the nearest seal of the home and
/// the budgets past it.
#[test]
fn a_project_is_held_against_each_one_above_it_and_its_lists_up_to_a_seal() {
    let leaf =
        "[limits]\nbudget_per_run_usd = 41\nlandscapes = [\"c\"]\nhandles = [\"vault:c/*\"]\n";
    let of = |key: &str, above| (3, format!("limits.{key}"), above);
    for (mid, expected) in [
        (
            "",
            vec![
                of("budget_per_run_usd", 1),
                of("landscapes[0]", 1),
                of("handles[0]", 1),
            ],
        ),
        ("sealed = true\n", vec![of("budget_per_run_usd", 1)]),
        (
            "sealed = true\n[limits]\nhandles = [\"vault:a/*\"]\n",
            vec![of("budget_per_run_usd", 1), of("handles[0]", 2)],
        ),
    ] {
        let found = found(&[
            ("projects/top", 1, TOP),
            ("projects/top/mid", 2, mid),
            ("projects/top/mid/leaf", 3, leaf),
        ]);
        assert_eq!(found, expected, "{mid}");
    }
}

#[test]
fn a_limit_as_tight_as_the_one_above_is_no_finding() {
    let tight = "name = \"shop\"\nparent = \"top\"\n[limits]\nbudget_per_run_usd = 40\nbudget_per_day_usd = 1\nlandscapes = [\"b\"]\nhandles = [\"vault:a/*\", \"vault:a/b/*\"]\n";
    assert_eq!(found(&[("projects/top", 1, TOP), ("shop", 2, tight)]), []);
}

/// A budget crosses a seal and a list does not. A project that one of its checkouts alone seals, or that
/// the home does not keep, is reached by the lists above it.
#[test]
fn a_sealed_project_may_list_what_it_needs_and_may_not_raise_a_budget() {
    let sealed = "name = \"shop\"\nparent = \"top\"\nsealed = true\n[limits]\nbudget_per_day_usd = 90\nhandles = [\"vault:shop/*\"]\nlandscapes = [\"shop\"]\n";
    let open = sealed.replace("sealed = true", "sealed = false");
    let budget = (2, "limits.budget_per_day_usd".to_owned(), 1);
    assert_eq!(
        found(&[("projects/top", 1, TOP), ("projects/top/shop", 2, sealed)]),
        std::slice::from_ref(&budget)
    );
    let both = found(&[
        ("projects/top", 1, TOP),
        ("shop", 2, sealed),
        ("tree", 2, open.as_str()),
    ]);
    let of_one = [
        budget,
        (2, "limits.landscapes[0]".to_owned(), 1),
        (2, "limits.handles[0]".to_owned(), 1),
    ];
    assert_eq!(both, [of_one.clone(), of_one.clone()].concat());
    // The seal of a project that the home does not keep leaves nothing aside.
    let claimed = found(&[("projects/top", 1, TOP), ("shop", 2, sealed)]);
    assert_eq!(claimed, of_one);
}

/// The look-up says of an entry and a list what [`is_within`] says of the entry and each of the list, in
/// whichever order the list is written.
#[test]
fn a_handle_is_covered_by_a_list_where_it_is_within_an_entry_of_it() {
    let texts = [
        "vault:a",
        "vault:a/*",
        "vault:a/b",
        "vault:a/b/*",
        "vault:a/b/c",
        "vault:a/b/c/*",
        "vault:a-b",
        "vault:a/c",
        "vault:a/b-c/d",
        "vault:ab",
        "vault:ab/*",
        "vault:ab/c",
        "vault:b/*",
    ];
    let all = texts.map(|text| HandlePattern::new(text).expect("a pattern of a test"));
    let mut covered = 0;
    for one in &all {
        for other in &all {
            let limits = LimitsDefinition {
                handles: vec![one.clone(), other.clone()],
                ..LimitsDefinition::default()
            };
            let lists = Lists::of(&limits);
            for inner in &all {
                let is_covered = is_within(inner, one) || is_within(inner, other);
                assert_eq!(
                    !lists.lacks_handle(inner),
                    is_covered,
                    "{inner:?} by {limits:?}"
                );
                covered += u32::from(is_covered);
            }
        }
    }
    assert!(
        (200..1800).contains(&covered),
        "both answers stand: {covered}"
    );
    let none = LimitsDefinition::default();
    assert!(
        !Lists::of(&none).lacks_handle(&all[0]),
        "no list allows each"
    );
}

/// The lists of one file reach a project below it and not another one that the home seals, whichever of the
/// two is judged first. So a file whose lists were made for the one still says nothing of the other.
#[test]
fn the_lists_of_a_file_are_asked_for_the_projects_that_they_reach_alone() {
    let own = "[limits]\nlandscapes = [\"own\"]\nhandles = [\"vault:own/*\"]\n";
    let sealed = format!("sealed = true\n{own}");
    for (first, last, open) in [(sealed.as_str(), own, 3), (own, sealed.as_str(), 2)] {
        assert_eq!(
            found(&[
                ("projects/top", 1, TOP),
                ("projects/top/a", 2, first),
                ("projects/top/b", 3, last),
            ]),
            [
                (open, "limits.landscapes[0]".to_owned(), 1),
                (open, "limits.handles[0]".to_owned(), 1),
            ]
        );
    }
}

/// The nearest file that lacks the entry is named, for each kind of list, and a file further up where the
/// nearer one has it.
#[test]
fn a_list_names_the_nearest_file_above_that_lacks_the_entry() {
    let mid = "[limits]\nlandscapes = [\"b\"]\nhandles = [\"vault:c/*\"]\n";
    let leaf = "[limits]\nlandscapes = [\"c\", \"b\", \"a\"]\nhandles = [\"vault:d\", \"vault:c/d\", \"vault:a/b\"]\n";
    let of = |place: &str, above| (3, format!("limits.{place}"), above);
    assert_eq!(
        found(&[
            ("projects/top", 1, TOP),
            ("projects/top/mid", 2, mid),
            ("projects/top/mid/leaf", 3, leaf),
        ]),
        [
            (2, "limits.handles[0]".to_owned(), 1),
            // Both files lack it, then the nearer one has it and the other lacks it, then the other way round.
            of("landscapes[0]", 2),
            of("landscapes[2]", 2),
            of("handles[0]", 2),
            of("handles[1]", 1),
            of("handles[2]", 2),
        ]
    );
}

/// Each checkout of the project above is asked, also where another one of it allows the entry, where a third
/// writes the same as the first, and where two differ in one of their two lists alone.
#[test]
fn each_checkout_of_the_project_above_is_asked_with_its_own_lists() {
    let wide = "name = \"shop\"\nparent = \"top\"\n[limits]\nlandscapes = [\"a\", \"c\"]\nhandles = [\"vault:a/*\", \"vault:c/*\"]\n";
    let narrow = "name = \"shop\"\nparent = \"top\"\n[limits]\nlandscapes = [\"a\"]\nhandles = [\"vault:a/*\"]\n";
    let narrow_handles = "name = \"shop\"\nparent = \"top\"\n[limits]\nlandscapes = [\"a\", \"c\"]\nhandles = [\"vault:a/*\"]\n";
    let narrow_landscapes = "name = \"shop\"\nparent = \"top\"\n[limits]\nlandscapes = [\"a\"]\nhandles = [\"vault:a/*\", \"vault:c/*\"]\n";
    let below = "name = \"below\"\nparent = \"top/shop\"\n[limits]\nlandscapes = [\"c\"]\nhandles = [\"vault:c/d\"]\n";
    // The snapshot has the checkouts by their paths.
    for texts in [
        [wide, narrow, narrow],
        [wide, wide, narrow],
        [narrow, wide, wide],
        [wide, narrow_handles, narrow_landscapes],
        [wide, narrow_landscapes, narrow_handles],
    ] {
        let snapshot = world(&[
            ("projects/top", 1, ""),
            ("shop-a", 2, texts[0]),
            ("shop-b", 2, texts[1]),
            ("shop-c", 2, texts[2]),
            ("under", 3, below),
        ]);
        // The first whose text holds a list without the entry.
        let first = |list: &str| {
            let mut files = ["shop-a", "shop-b", "shop-c"].into_iter().zip(texts);
            let file = files.find(|(_, text)| text.contains(list));
            file.map(|(folder, _)| checkout(folder))
        };
        let found = wider(&snapshot);
        let said: Vec<_> = (found.iter())
            .map(|one| (one.at(), Some(one.above.origin.clone())))
            .collect();
        assert_eq!(
            said,
            [
                ("limits.landscapes[0]".to_owned(), first("[\"a\"]")),
                ("limits.handles[0]".to_owned(), first("[\"vault:a/*\"]")),
            ]
        );
    }
}
