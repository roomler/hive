//! The sample run `ep-7` of the test kit, replayed through shadow mode with the rules of
//! `crates/hive-router/fixtures/ep-7`, gives the table "What shadow mode shows of this day" of
//! `docs/examples/content-production.md`, to the cent.
//!
//! The replay takes the joins that the daemon takes. The sample states no role, so each agent is
//! given the label that `roles.toml` names for it, in the text of its `agent.started` and nowhere
//! else. The registry (B11) reads `router.toml` as the router file of the project `media`, and
//! `rules::files` makes the policy of each session from it at the time of its start. The writer
//! of shadow mode decides every session, its events are appended to the log, and the ledger takes
//! them. Each session is then made an item of `router.sessions` from the ledger and the
//! projection of cost (B10) at the kit's prices, and the items are grouped by rule as
//! `hive router report` groups them.
//!
//! The test reads the page by a path that names it whole, so that a change to the page runs it
//! (`tools/ci/scope.mjs`). A row of the page that the report does not give, or a row of the report
//! that the page does not hold, fails it, and so does a cent of difference.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use hive::cli::router::By;
use hive::cli::router::report::{Key, RuleKey, Sums, Tree, dollars, group, saving};
use hive::cli::router::view::view_of;
use hive_api::contract::router::{RouterDecision, RouterSessionView};
use hive_core::clock::Draw;
use hive_core::event::{Event, EventId};
use hive_core::id::{NodeId, ProjectId, RANDOM_BYTES};
use hive_core::placement::{DialSetting, Tier, TierSource};
use hive_core::spine::AgentRole;
use hive_core::time::Timestamp;
use hive_registry::file::{Memory, Root};
use hive_registry::format::{Format, read};
use hive_registry::kinds::every;
use hive_registry::registry::{Origin, load};
use hive_router::rules::files;
use hive_router::shadow::drift::Spellings;
use hive_router::shadow::ledger::Ledger;
use hive_router::shadow::writer::Shadow;
use hive_store::contract::{MemoryStore, Store, StoreId, Writer, rebuild};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_testkit::golden::samples::Sample;
use hive_testkit::runner::bench;

/// The page, by the one path form that the CI's detection of a page read knows.
fn page() -> String {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/content-production.md");
    std::fs::read_to_string(path)
        .expect("the page of the content production")
        .replace("\r\n", "\n")
}

/// A file of the fixture.
fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../hive-router/fixtures/ep-7")
        .join(name);
    std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("the fixture {name}: {error}"))
        .replace("\r\n", "\n")
}

/// The heading of the table.
const HEADING: &str = "### What shadow mode shows of this day";

/// The header of the table, which the cells of each row are read by.
const HEADER: &str = "| Rule | Agents, and the role that labels them | Tier | Sessions | Measured | Predicted | Saving |";

/// The name of the project of the sample.
const PROJECT: &str = "media";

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

/// The texts of the sample, with each agent given the role that `roles.toml` names for it: its
/// `"role":null` becomes the role, and no other byte of the log changes.
fn labelled(texts: &[String], labels: &BTreeMap<String, String>) -> Vec<String> {
    let mut unused: BTreeSet<&String> = labels.keys().collect();
    let texts = texts
        .iter()
        .map(|text| {
            let value: serde_json::Value =
                serde_json::from_str(text).expect("an event of the sample reads");
            if value["kind"] != "agent.started" {
                return text.clone();
            }
            let name = value["data"]["name"]
                .as_str()
                .expect("an agent of the sample has a name");
            let label = labels
                .get(name)
                .unwrap_or_else(|| panic!("roles.toml gives the agent {name} a role"));
            unused.remove(&name.to_owned());
            assert_eq!(
                text.matches("\"role\":null").count(),
                1,
                "the agent {name} of the sample states no role"
            );
            text.replace(
                "\"role\":null",
                &format!("\"role\":{{\"kind\":\"role\",\"role\":\"{label}\"}}"),
            )
        })
        .collect();
    assert!(
        unused.is_empty(),
        "roles.toml names no agent that the sample does not hold: {unused:?}"
    );
    texts
}

/// The texts of events, as the store holds them.
fn texts_of(events: Vec<Event>) -> Vec<String> {
    events
        .iter()
        .map(|event| serde_json::to_string(event).expect("an event is written"))
        .collect()
}

/// The ledger of every text of the store.
fn ledger_of(store: &MemoryStore) -> Ledger {
    let mut ledger = Ledger::new();
    rebuild(&mut ledger, &store.reader()).expect("the store in memory reads");
    ledger
}

/// The key of the report that a cell of the column `Rule` names.
fn key(cell: &str, project: ProjectId) -> Key {
    let rule = match quoted(cell)[..] {
        [name] => RuleKey::Rule {
            name: name.to_owned(),
            project: Some(project),
        },
        [] if cell == "the default" => RuleKey::Default,
        _ => panic!("a rule in backticks, or the default: {cell}"),
    };
    Key::Rule(Some(rule))
}

/// The tier of a cell of the column `Tier`.
fn tier(cell: &str) -> Tier {
    hive_registry::kinds::router::tier_of(cell).unwrap_or_else(|| panic!("{cell} is a tier"))
}

/// The figures of a row, as the page writes them.
fn figures(sums: &Sums) -> [String; 4] {
    [
        sums.sessions.to_string(),
        dollars(sums.measured),
        dollars(sums.predicted),
        saving(sums),
    ]
}

/// The sessions of the sample, each as the route of the router gives it, after shadow mode
/// decided them with the rules of the fixture.
fn replayed() -> (Vec<RouterSessionView>, ProjectId) {
    let sample = Sample::Ep7.read().expect("the sample ep-7 reads");
    let labels = read::<BTreeMap<String, String>>(Format::Toml, &fixture("roles.toml"))
        .expect("roles.toml reads")
        .fields;
    let texts = labelled(&sample.texts, &labels);
    let first: serde_json::Value = serde_json::from_str(&texts[0]).expect("the first event reads");
    assert_eq!(first["kind"], "run.started", "the sample starts its run");
    let project: ProjectId = first["data"]["project"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .expect("the run names its project");
    let start: Timestamp = first["at"]
        .as_str()
        .and_then(|at| at.parse().ok())
        .expect("the run has a time");

    let mut store = MemoryStore::new(StoreId::new(Draw::given(start, [7; RANDOM_BYTES])));
    store.append(texts).expect("the store in memory appends");

    // The registry reads the fixture as the router file of the project in its checkout.
    let checkout = Path::new("work").join(PROJECT);
    let memory = Memory::new();
    memory.write(
        &checkout.join(".hive").join("project.toml"),
        format!("id = \"{project}\"\nname = \"{PROJECT}\"\n").as_bytes(),
    );
    memory.write(
        &checkout.join(".hive").join("router.toml"),
        fixture("router.toml").as_bytes(),
    );
    let snapshot = load(&every(), &[Root::Repository(checkout.clone())], &memory);
    assert_eq!(snapshot.problems(), &[], "the fixture loads as it stands");
    let own = Origin::Root(Root::Repository(checkout));

    // Shadow mode decides each session once, with the policy at the time of its start.
    let mut shadow = Shadow::new();
    let mut policy_of = |facts: &hive_router::shadow::decide::Facts| {
        files::policy(&snapshot, facts.project, Some(&own), facts.started_at)
    };
    let decided = shadow.decide(&mut ledger_of(&store), &mut policy_of);
    assert!(
        shadow.refused().is_empty(),
        "the router refuses no session of the sample: {:?}",
        shadow.refused()
    );
    let node = NodeId::new(start, [9; RANDOM_BYTES]);
    let events = decided
        .into_iter()
        .enumerate()
        .map(|(index, event)| {
            let mut random = [0; RANDOM_BYTES];
            random[..8].copy_from_slice(&(index as u64).to_be_bytes());
            let id = EventId::new(event.at, random);
            Event::new(event.fields(id, node)).expect("a shadow decision is an event")
        })
        .collect();
    store
        .append(texts_of(events))
        .expect("the store in memory appends the decisions");
    let mut ledger = ledger_of(&store);
    assert!(
        shadow.decide(&mut ledger, &mut policy_of).is_empty(),
        "a decided session is not decided again"
    );
    assert_eq!(ledger.twice(), 0, "no session has two shadow decisions");

    // Each session as the route gives it, at the prices of the kit.
    let mut cost = Cost::new(bench::prices(Timestamp::MIN), Zone::utc());
    rebuild(&mut cost, &store.reader()).expect("the store in memory reads");
    let spellings = Spellings::of_models(
        &bench::MODELS
            .iter()
            .map(|model| vec![DialSetting::from_reported(model.name).expect("a model of the kit")])
            .collect::<Vec<_>>(),
    );
    let views = ledger
        .sessions()
        .map(|session| {
            view_of(
                &ledger,
                session,
                ledger
                    .start(session)
                    .and_then(|start| shadow.refused().get(&(session, start.agent))),
                &cost,
                &spellings,
            )
            .expect("the sums of the sample fit")
            .expect("the ledger knows each session that it started")
        })
        .collect();
    (views, project)
}

#[test]
fn the_sample_ep7_gives_the_table_of_its_page_to_the_cent() {
    let (views, project) = replayed();
    let tree = Tree {
        projects: BTreeMap::from([(project, (PROJECT.to_owned(), None))]),
    };
    let report = group(&views, By::Rule, &tree);

    let total = &report.total;
    assert_eq!(
        (
            total.sessions,
            total.decided,
            total.undecided,
            total.refused,
            total.later
        ),
        (35, 35, 0, 0, 0),
        "every session of the sample is decided"
    );
    assert_eq!(
        (
            total.requests,
            total.compared,
            total.measured_unpriced,
            total.predicted_unpriced
        ),
        (3_049, 3_049, 0, 0),
        "every request of the sample is priced, as it ran and at the model decided"
    );
    assert_eq!(
        total.drifted, 0,
        "the sample's requests are answered as asked"
    );
    assert!(
        report.off_line.is_empty(),
        "every rule is of the run's project"
    );

    let text = page();
    let rows = rows(&text);
    let (all, rules) = rows.split_last().expect("the table has rows");
    assert_eq!(all[0], "all", "the last row is the total");
    assert_eq!(
        all[4..],
        figures(total)[1..],
        "the total of the page is the total of the report"
    );
    assert_eq!(all[3], figures(total)[0], "the sessions of the total");

    let mut wrong = Vec::new();
    let mut named = BTreeSet::new();
    for row in rules {
        assert_eq!(row.len(), 7, "seven cells: {row:?}");
        let key = key(&row[0], project);
        named.insert(key.clone());
        let Some((_, sums)) = report.rows.iter().find(|(of, _)| *of == key) else {
            wrong.push(format!(
                "the page names {}, which decided no session",
                row[0]
            ));
            continue;
        };
        let own: Vec<&RouterSessionView> = views
            .iter()
            .filter(|view| match &view.decision {
                RouterDecision::Decided { decided, .. } => {
                    Key::Rule(Some(RuleKey::of(&decided.placement.reason.tier))) == key
                }
                _ => false,
            })
            .collect();
        let roles: BTreeSet<String> = own
            .iter()
            .map(|view| match &view.role {
                Some(AgentRole::Role { role }) => role.as_str().to_owned(),
                other => panic!("each agent is labelled with a role of Hive: {other:?}"),
            })
            .collect();
        let page_roles: BTreeSet<String> = quoted(&row[1]).into_iter().map(str::to_owned).collect();
        if roles != page_roles {
            wrong.push(format!(
                "{}: the page names the roles {page_roles:?}, the sessions have {roles:?}",
                row[0]
            ));
        }
        let tiers: Vec<Tier> = own
            .iter()
            .filter_map(|view| match &view.decision {
                RouterDecision::Decided { decided, .. } => Some(decided.placement.tier),
                _ => None,
            })
            .collect();
        if tiers.is_empty() || tiers.iter().any(|one| *one != tier(&row[2])) {
            wrong.push(format!(
                "{}: the page says the tier {}, the decisions give {tiers:?}",
                row[0], row[2]
            ));
        }
        if row[3..] != figures(sums)[..] {
            wrong.push(format!(
                "{}: the page says {:?}, the report gives {:?}",
                row[0],
                &row[3..],
                figures(sums)
            ));
        }
    }
    for (key, _) in &report.rows {
        if !named.contains(key) {
            wrong.push(format!(
                "the report gives the row {}, which the page does not hold",
                key.label(&tree)
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));

    // The tier of each decision was chosen by a rule of the project, or by the default.
    for view in &views {
        let RouterDecision::Decided { decided, .. } = &view.decision else {
            unreachable!("every session is decided");
        };
        assert!(
            matches!(
                &decided.placement.reason.tier,
                TierSource::Rule { project: Some(of), .. } if *of == project
            ) || matches!(&decided.placement.reason.tier, TierSource::Default {}),
            "a rule of the project or the default: {:?}",
            decided.placement.reason.tier
        );
    }
}
