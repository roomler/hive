//! Tests of the limits that are wider than those of a project above.

use super::super::tests::{id, world};
use super::wider;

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
