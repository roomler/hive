//! The thirty example requests of `docs/concepts/router.md` give the placements that the page
//! documents, by the rules of the sketch on the same page.
//!
//! The page is the one list: its table "Thirty example requests" names each request (its role, its
//! kind, its paths, and for a retry the rule and the tier that failed) and the placement that the
//! page documents for it (the harness, the tier, the model, the effort and what chose the tier, or
//! the ladder that refused it), in the one state that the page states above the table. This test
//! reads the page by a path that names it whole, so that a change to the page runs it
//! (`tools/ci/scope.mjs`), loads the sketch with the registry (B11) as the router's file of a
//! project in a repository, makes the policy with `rules::files`, and routes each row. A row that
//! it cannot read fails it, and so does a table of other than thirty rows.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use hive_adapter::{AdapterLevel, Declaration, IdScope};
use hive_core::event::artifact::WorkspacePath;
use hive_core::id::{NodeId, ProjectId, RANDOM_BYTES, WorkspaceId};
use hive_core::name::HarnessName;
use hive_core::placement::{Tier, TierSource};
use hive_registry::file::{Memory, Root};
use hive_registry::kinds::every;
use hive_registry::kinds::prices;
use hive_registry::kinds::router::tier_of;
use hive_registry::registry::{Origin, load};
use hive_registry::sketch::{Marked, sketches};
use hive_router::contract::{For, NoPlacement, Request, Retry, Router, State, TaskKind};
use hive_router::rules::Rules;
use hive_router::rules::files;

/// The page, by the one path form that the CI's detection of a page read knows.
fn page() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/concepts/router.md");
    std::fs::read_to_string(path)
        .expect("the router page")
        .replace("\r\n", "\n")
}

/// The heading of the table.
const HEADING: &str = "### Thirty example requests";

/// The header of the table, which the cells of each row are read by.
const HEADER: &str =
    "| # | Role | Kind | Paths | Retry | Harness | Tier | Model | Effort | Tier chosen by |";

/// The project of the sketch.
const PROJECT: &str = "019b0000-0000-7000-8000-000000000019";

/// The cells of each row of the table, without the bars at the ends, in the order of the page.
fn rows(text: &str) -> Vec<Vec<String>> {
    let after = text
        .split_once(HEADING)
        .map(|(_, after)| after)
        .expect("the page has the heading of the table");
    let mut lines = after
        .lines()
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'));
    assert_eq!(lines.next(), Some(HEADER), "the header of the table");
    assert!(
        lines.next().is_some_and(|line| line.starts_with("|---")),
        "the line under the header"
    );
    lines
        .map(|line| {
            let inner = line
                .strip_prefix('|')
                .and_then(|line| line.strip_suffix('|'))
                .unwrap_or_else(|| panic!("a row between bars: {line}"));
            inner
                .split('|')
                .map(|cell| cell.trim().to_owned())
                .collect()
        })
        .collect()
}

/// The texts in backticks of a cell, in their order.
fn quoted(cell: &str) -> Vec<&str> {
    cell.split('`').skip(1).step_by(2).collect()
}

/// The one text in backticks of a cell, or none where the cell is empty.
fn one(cell: &str) -> Option<&str> {
    let texts = quoted(cell);
    assert!(texts.len() <= 1, "one value at most: {cell}");
    assert_eq!(
        cell.is_empty(),
        texts.is_empty(),
        "a value in backticks: {cell}"
    );
    texts.first().copied()
}

fn tier(text: &str) -> Tier {
    tier_of(text).unwrap_or_else(|| panic!("{text} is a tier"))
}

fn tier_word(tier: Tier) -> &'static str {
    match tier {
        Tier::Deep => "deep",
        Tier::Standard => "standard",
        Tier::Fast => "fast",
        Tier::Bulk => "bulk",
        Tier::Max => "max",
    }
}

fn harness(text: &str) -> HarnessName {
    text.parse()
        .unwrap_or_else(|error| panic!("{text} is a harness: {error:?}"))
}

/// A cell of a value: the value in backticks, or empty.
fn cell(value: Option<&str>) -> String {
    value.map_or_else(String::new, |value| format!("`{value}`"))
}

/// What chose a tier, in the words of the table.
fn chosen_by(source: &TierSource) -> String {
    match source {
        TierSource::Rule { rule, .. } => format!("rule `{rule}`"),
        TierSource::Default {} => "the default".to_owned(),
        TierSource::Escalation { rule, .. } => format!("the ladder of `{rule}`"),
        other => panic!("no row of the page is chosen by {other:?}"),
    }
}

/// The request of a row, in the project, with the workspace.
fn request(row: &[String], project: ProjectId, workspace: WorkspaceId) -> Request {
    let mut request = Request::new(For::Launch, project);
    request.role = one(&row[1]).map(|role| {
        role.parse()
            .unwrap_or_else(|error| panic!("{role} is a role: {error:?}"))
    });
    request.kind =
        one(&row[2]).map(|kind| TaskKind::new(kind).unwrap_or_else(|| panic!("{kind} is a kind")));
    request.paths = quoted(&row[3])
        .into_iter()
        .map(|path| {
            WorkspacePath::try_from(path.to_owned())
                .unwrap_or_else(|error| panic!("{path} is a path: {error}"))
        })
        .collect();
    request.workspaces = vec![workspace];
    request.retry = match quoted(&row[4])[..] {
        [] => None,
        [rule, failed] => {
            assert_eq!(row[4], format!("`{rule}` failed at `{failed}`"));
            Some(Retry {
                failed: tier(failed),
                rule: rule
                    .parse()
                    .unwrap_or_else(|error| panic!("{rule} is a rule: {error:?}")),
                project: Some(project),
            })
        }
        _ => panic!("a retry names a rule and a tier: {}", row[4]),
    };
    request
}

/// The cells of a placement, from the harness on, as the router gave it.
fn placed(decided: Result<hive_router::contract::Decision, NoPlacement>) -> Vec<String> {
    match decided {
        Ok(decision) => {
            let chosen = decision.chosen();
            vec![
                cell(Some(chosen.harness.as_str())),
                cell(Some(tier_word(chosen.tier))),
                cell(Some(chosen.model.as_str())),
                cell(chosen.effort.as_ref().map(|effort| effort.as_str())),
                chosen_by(&chosen.reason.tier),
            ]
        }
        Err(NoPlacement::LadderDone { rule, .. }) => vec![
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            format!("no placement: the ladder of `{rule}` is done"),
        ],
        Err(other) => panic!("no row of the page is refused by {other:?}"),
    }
}

#[test]
fn the_examples_of_the_router_page_give_their_placements() {
    let text = page();
    let sketch = sketches("docs/concepts/router.md", &text)
        .into_iter()
        .find(|sketch| {
            matches!(&sketch.marked, Marked::File(path) if path.written == ".hive/router.toml")
        })
        .expect("the page sketches .hive/router.toml");
    let checkout = Path::new("work").join("sketch");
    let memory = Memory::new();
    memory.write(
        &checkout.join(".hive").join("project.toml"),
        format!("id = \"{PROJECT}\"\nname = \"sketch\"\n").as_bytes(),
    );
    memory.write(
        &checkout.join(".hive").join("router.toml"),
        sketch.text.as_bytes(),
    );
    let snapshot = load(&every(), &[Root::Repository(checkout.clone())], &memory);
    assert_eq!(snapshot.problems(), &[], "the sketch loads as it stands");
    let project: ProjectId = PROJECT.parse().expect("the id of the project");
    let now = prices::of(&snapshot).expect("the shipped prices").as_of();
    let own = Origin::Root(Root::Repository(checkout));
    let policy = files::policy(&snapshot, project, Some(&own), now).expect("the policy");
    let router = Rules::new(policy);

    let at = hive_core::time::Timestamp::from_unix_millis(1_700_000_000_000).expect("a time");
    let (node, workspace) = (
        NodeId::new(at, [1; RANDOM_BYTES]),
        WorkspaceId::new(at, [2; RANDOM_BYTES]),
    );
    let both = [harness("claude-code"), harness("other-family")];
    let declarations: Vec<Declaration> = both
        .iter()
        .map(|name| {
            Declaration::new(
                name.clone(),
                BTreeSet::from([AdapterLevel::Exec]),
                IdScope::Node,
            )
        })
        .collect();
    let mut runs_both = hive_router::contract::NodeState::new(node);
    runs_both.harnesses = both.to_vec();
    runs_both.workspaces = vec![workspace];
    let nodes = [runs_both];
    let state = State::new(now, &declarations, &[], &nodes);

    let rows = rows(&text);
    assert_eq!(rows.len(), 30, "the table holds thirty requests");
    let mut wrong = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(row.len(), 10, "row {}: ten cells", index + 1);
        assert_eq!(
            row[0],
            (index + 1).to_string(),
            "the rows are numbered in order"
        );
        let got = placed(router.route(&request(row, project, workspace), &state));
        if got[..] != row[5..] {
            wrong.push(format!(
                "row {}: the page says {:?}, the router gives {:?}",
                index + 1,
                &row[5..],
                got
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
