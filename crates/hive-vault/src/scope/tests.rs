//! The tests of scope. The projects, roles, nodes and handles come from small pools, so that a
//! list and a line name the same ones often.

use hive_core::event::secret::DenyReason;
use hive_core::handle::Handle;
use hive_core::id::{NodeId, ProjectId};
use hive_core::name::RoleName;
use hive_core::strategy::config;
use hive_core::time::Timestamp;
use hive_registry::kinds::project::HandlePattern;
use proptest::prelude::*;

use super::{Line, Reach, Scope, Step, Tree, UseOf, allows};

/// Project `n` of the pool.
fn project(n: u8) -> ProjectId {
    ProjectId::new(Timestamp::from_unix_millis(i64::from(n)).unwrap(), [n; 10])
}

/// Node `n` of the pool.
fn node(n: u8) -> NodeId {
    NodeId::new(Timestamp::from_unix_millis(i64::from(n)).unwrap(), [n; 10])
}

/// The role `name`.
fn role(name: &str) -> RoleName {
    name.parse().unwrap()
}

/// The handle `vault:<path>`.
fn handle(path: &str) -> Handle {
    Handle::try_from(format!("vault:{path}")).unwrap()
}

/// The limit of a project file that lists `patterns`.
fn limit(patterns: &[&str]) -> Option<Vec<HandlePattern>> {
    Some(
        patterns
            .iter()
            .map(|text| HandlePattern::new(text).unwrap())
            .collect(),
    )
}

/// Only `these`.
fn only<T>(these: Vec<T>) -> Reach<T> {
    Reach::Only { only: these }
}

/// Every one.
fn every<T>() -> Reach<T> {
    Reach::Every {}
}

/// A project of a line, not sealed and with no list.
fn open(n: u8) -> Step {
    Step {
        project: project(n),
        sealed: false,
        limit: None,
    }
}

/// A sealed project of a line whose file lists `patterns`.
fn sealed(n: u8, patterns: &[&str]) -> Step {
    Step {
        project: project(n),
        sealed: true,
        limit: limit(patterns),
    }
}

/// A scope of every project, role and node.
fn everything() -> Scope {
    Scope {
        projects: every(),
        roles: every(),
        nodes: every(),
    }
}

/// A use on node 1 by a `reviewer` on `line`, outside any run.
fn use_on(line: Vec<Step>) -> UseOf {
    UseOf {
        node: node(1),
        tree: Tree::default(),
        line: Line(line),
        role: Some(role("reviewer")),
        actor: None,
    }
}

/// Whether the handle `vault:acme/db`, held on node 1 under `scope`, may be used by `of`.
fn decide(scope: &Scope, of: &UseOf) -> Result<(), DenyReason> {
    allows(&handle("acme/db"), &node(1), scope, of)
}

/// The scope that names projects `named` and every role and node.
fn naming(named: &[u8]) -> Scope {
    Scope {
        projects: only(named.iter().copied().map(project).collect()),
        ..everything()
    }
}

#[test]
fn a_scope_that_names_a_project_covers_those_below_it() {
    let scope = naming(&[1]);
    // Project 3 lies below 2, which lies below 1.
    assert_eq!(
        decide(&scope, &use_on(vec![open(3), open(2), open(1)])),
        Ok(())
    );
    assert_eq!(decide(&scope, &use_on(vec![open(1)])), Ok(()));
    // A scope that names two projects covers what lies below either.
    let two = naming(&[4, 1]);
    assert_eq!(
        decide(&two, &use_on(vec![open(3), open(2), open(1)])),
        Ok(())
    );
    assert_eq!(decide(&two, &use_on(vec![open(2), open(4)])), Ok(()));
    // Project 2 lies below 4, which the scope does not name.
    assert_eq!(
        decide(&scope, &use_on(vec![open(2), open(4)])),
        Err(DenyReason::Project {})
    );
}

#[test]
fn an_empty_list_covers_nothing() {
    let line = vec![open(3), open(2), open(1)];
    assert_eq!(
        decide(&naming(&[]), &use_on(line.clone())),
        Err(DenyReason::Project {})
    );
    assert_eq!(
        decide(&naming(&[]), &use_on(Vec::new())),
        Err(DenyReason::Project {})
    );
    let no_role = Scope {
        roles: only(Vec::new()),
        ..everything()
    };
    assert_eq!(
        decide(&no_role, &use_on(line.clone())),
        Err(DenyReason::Role {})
    );
    let no_node = Scope {
        nodes: only(Vec::new()),
        ..everything()
    };
    assert_eq!(decide(&no_node, &use_on(line)), Err(DenyReason::Node {}));
}

#[test]
fn a_seal_stops_what_a_project_above_it_is_given() {
    let scope = naming(&[1]);
    let line = vec![open(3), sealed(2, &["vault:acme/*"]), open(1)];
    assert_eq!(
        decide(&scope, &use_on(line.clone())),
        Err(DenyReason::Project {})
    );
    // Every project is the installation's, and reaches below no seal either.
    assert_eq!(
        decide(&everything(), &use_on(line)),
        Err(DenyReason::Project {})
    );
}

#[test]
fn a_sealed_project_is_covered_where_the_scope_names_it() {
    let line = vec![open(3), sealed(2, &["vault:acme/db"]), open(1)];
    assert_eq!(decide(&naming(&[2]), &use_on(line.clone())), Ok(()));
    // A project between the use and its seal, named, covers it as well.
    assert_eq!(decide(&naming(&[3]), &use_on(line.clone())), Ok(()));
    // The use in the sealed project itself.
    assert_eq!(decide(&naming(&[2]), &use_on(line[1..].to_vec())), Ok(()));
}

#[test]
fn every_project_covers_a_use_outside_any_project_and_none_under_a_seal() {
    assert_eq!(decide(&everything(), &use_on(Vec::new())), Ok(()));
    assert_eq!(
        decide(&everything(), &use_on(vec![open(2), open(1)])),
        Ok(())
    );
    assert_eq!(
        decide(&everything(), &use_on(vec![sealed(2, &["vault:acme/db"])])),
        Err(DenyReason::Project {})
    );
    // A scope that names projects alone covers no use outside every project.
    assert_eq!(
        decide(&naming(&[1]), &use_on(Vec::new())),
        Err(DenyReason::Project {})
    );
}

#[test]
fn a_limit_of_a_project_file_tightens_down_to_the_next_seal() {
    let limited = |patterns: &[&str]| Step {
        limit: limit(patterns),
        ..open(1)
    };
    let scope = naming(&[1]);
    // A list that covers the handle lets it through, by name or by a path above it.
    for patterns in [
        &["vault:acme/db"][..],
        &["vault:acme/*"][..],
        &["vault:other/key", "vault:acme/*"][..],
    ] {
        assert_eq!(
            decide(&scope, &use_on(vec![open(3), open(2), limited(patterns)])),
            Ok(()),
            "{patterns:?}"
        );
    }
    // A list that does not, on the project of the use or on one above it, refuses it.
    for patterns in [
        &["vault:acme/api"][..],
        &["vault:acme/db/*"][..],
        &["vault:other/*"][..],
        &[][..],
    ] {
        assert_eq!(
            decide(&scope, &use_on(vec![open(3), open(2), limited(patterns)])),
            Err(DenyReason::Project {}),
            "{patterns:?}"
        );
    }
    let own = Step {
        limit: limit(&["vault:acme/api"]),
        ..open(3)
    };
    assert_eq!(
        decide(&scope, &use_on(vec![own, open(2), open(1)])),
        Err(DenyReason::Project {})
    );
    // The limits above the named project hold too, up to and including the nearest seal: naming
    // a project lets it escape no limit of a project above it.
    let named = naming(&[3]);
    assert_eq!(
        decide(
            &named,
            &use_on(vec![open(3), open(2), limited(&["vault:other/*"])])
        ),
        Err(DenyReason::Project {})
    );
    assert_eq!(
        decide(
            &named,
            &use_on(vec![open(3), sealed(2, &["vault:other/key"]), open(1)])
        ),
        Err(DenyReason::Project {})
    );
    // A limit above the nearest seal does not reach below it.
    let line = vec![
        open(3),
        sealed(2, &["vault:acme/db"]),
        limited(&["vault:other/key"]),
    ];
    assert_eq!(decide(&naming(&[2]), &use_on(line)), Ok(()));
}

#[test]
fn a_sealed_project_whose_file_lists_no_handle_is_given_none() {
    let none = Step {
        project: project(2),
        sealed: true,
        limit: None,
    };
    assert_eq!(
        decide(&naming(&[2]), &use_on(vec![open(3), none.clone()])),
        Err(DenyReason::Project {})
    );
    assert_eq!(
        decide(&naming(&[3]), &use_on(vec![open(3), none])),
        Err(DenyReason::Project {})
    );
}

#[test]
fn a_role_outside_the_list_is_refused_as_role() {
    let scope = Scope {
        roles: only(vec![role("reviewer"), role("tester")]),
        ..everything()
    };
    assert_eq!(decide(&scope, &use_on(Vec::new())), Ok(()));
    let builder = UseOf {
        role: Some(role("builder")),
        ..use_on(Vec::new())
    };
    assert_eq!(decide(&scope, &builder), Err(DenyReason::Role {}));
    // A use with no role, as one of Hive's own, needs every role.
    let none = UseOf {
        role: None,
        ..use_on(Vec::new())
    };
    assert_eq!(decide(&scope, &none), Err(DenyReason::Role {}));
    assert_eq!(decide(&everything(), &none), Ok(()));
}

#[test]
fn a_node_outside_the_list_or_away_from_the_value_is_refused_as_node() {
    let scope = Scope {
        nodes: only(vec![node(1), node(2)]),
        ..everything()
    };
    assert_eq!(decide(&scope, &use_on(Vec::new())), Ok(()));
    let on = |n: u8| UseOf {
        node: node(n),
        ..use_on(Vec::new())
    };
    assert_eq!(decide(&scope, &on(3)), Err(DenyReason::Node {}));
    // Node 2 is named, but the value lives on node 1 and never leaves it.
    assert_eq!(decide(&scope, &on(2)), Err(DenyReason::Node {}));
    assert_eq!(decide(&everything(), &on(2)), Err(DenyReason::Node {}));
}

#[test]
fn the_first_rule_that_refuses_names_the_reason_in_the_order_node_project_role() {
    let scope = Scope {
        projects: only(vec![project(1)]),
        roles: only(vec![role("tester")]),
        nodes: only(vec![node(1)]),
    };
    let away = UseOf {
        node: node(2),
        ..use_on(vec![open(4)])
    };
    assert_eq!(decide(&scope, &away), Err(DenyReason::Node {}));
    assert_eq!(
        decide(&scope, &use_on(vec![open(4)])),
        Err(DenyReason::Project {})
    );
    assert_eq!(
        decide(&scope, &use_on(vec![open(1)])),
        Err(DenyReason::Role {})
    );
    let tester = UseOf {
        role: Some(role("tester")),
        ..use_on(vec![open(1)])
    };
    assert_eq!(decide(&scope, &tester), Ok(()));
}

#[test]
fn a_scope_survives_its_text_and_refuses_a_list_too_long_or_twice() {
    let scope = Scope {
        projects: only(vec![project(1), project(2)]),
        roles: every(),
        nodes: only(vec![node(1)]),
    };
    let text = serde_json::to_string(&scope).unwrap();
    let read: Scope = serde_json::from_str(&text).unwrap();
    assert_eq!(read, scope);
    assert!(read.fits());
    let roles = |n: usize| -> Vec<String> { (0..n).map(|n| format!("\"role-{n}\"")).collect() };
    let with_roles = |names: &[String]| -> Scope {
        let text = format!(
            r#"{{"projects":{{"kind":"every"}},"roles":{{"kind":"only","only":[{}]}},"nodes":{{"kind":"every"}}}}"#,
            names.join(",")
        );
        serde_json::from_str(&text).unwrap()
    };
    assert!(with_roles(&roles(Reach::<RoleName>::MOST)).fits());
    assert!(!with_roles(&roles(Reach::<RoleName>::MOST + 1)).fits());
    let mut twice = roles(3);
    twice.push(twice[0].clone());
    assert!(!with_roles(&twice).fits());
    for text in [
        r#"{"projects":{"kind":"every"},"roles":{"kind":"every"}}"#,
        r#"{"projects":{"kind":"all"},"roles":{"kind":"every"},"nodes":{"kind":"every"}}"#,
        r#"{"projects":{"kind":"every"},"roles":{"kind":"every"},"nodes":{"kind":"every"},"handles":[]}"#,
    ] {
        assert!(serde_json::from_str::<Scope>(text).is_err(), "{text}");
    }
}

/// The pools that the properties draw from.
const PROJECTS: u8 = 5;
const NODES: u8 = 3;
const ROLES: [&str; 3] = ["reviewer", "tester", "builder"];
const HANDLES: [&str; 3] = ["acme/db", "acme/api", "other/key"];
const PATTERNS: [&str; 4] = [
    "vault:acme/*",
    "vault:acme/db",
    "vault:other/key",
    "vault:other/*",
];

/// A list of the pool of `size`: every one, or some of them, none twice.
fn reach_of(size: u8) -> impl Strategy<Value = Reach<u8>> {
    prop_oneof![
        Just(Reach::Every {}),
        proptest::sample::subsequence((0..size).collect::<Vec<_>>(), 0..=usize::from(size))
            .prop_map(|only| Reach::Only { only }),
    ]
}

/// A list of numbers of a pool, made into a list of what they number.
fn reach_map<T>(reach: &Reach<u8>, make: impl Fn(u8) -> T) -> Reach<T> {
    match reach {
        Reach::Every {} => Reach::Every {},
        Reach::Only { only } => Reach::Only {
            only: only.iter().copied().map(make).collect(),
        },
    }
}

/// A project of a line, by its number in the pool, sealed or not, with or without a list.
fn step() -> impl Strategy<Value = (bool, Option<Vec<u8>>)> {
    (
        any::<bool>(),
        proptest::option::of(proptest::sample::subsequence(vec![0u8, 1, 2, 3], 0..=4)),
    )
}

/// A case: the lists of a scope by numbers, the line by numbers, the node and role of the use,
/// the handle and the node that holds it.
#[derive(Clone, Debug)]
struct Case {
    projects: Reach<u8>,
    roles: Reach<u8>,
    nodes: Reach<u8>,
    line: Vec<(u8, bool, Option<Vec<u8>>)>,
    node: u8,
    role: Option<u8>,
    handle: u8,
    held: u8,
}

fn case() -> impl Strategy<Value = Case> {
    (
        (reach_of(PROJECTS), reach_of(3), reach_of(NODES)),
        proptest::sample::subsequence((0..PROJECTS).collect::<Vec<_>>(), 0..=usize::from(PROJECTS))
            .prop_shuffle(),
        proptest::collection::vec(step(), usize::from(PROJECTS)),
        (0..NODES, proptest::option::of(0u8..3), 0u8..3, 0..NODES),
    )
        .prop_map(
            |((projects, roles, nodes), projects_of_line, steps, (node, role, handle, held))| {
                let line = projects_of_line
                    .into_iter()
                    .zip(steps)
                    .map(|(project, (sealed, limit))| (project, sealed, limit))
                    .collect();
                Case {
                    projects,
                    roles,
                    nodes,
                    line,
                    node,
                    role,
                    handle,
                    held,
                }
            },
        )
}

impl Case {
    /// What `allows` says of the case.
    fn decide(&self) -> Result<(), DenyReason> {
        let scope = Scope {
            projects: reach_map(&self.projects, project),
            roles: reach_map(&self.roles, |n| role(ROLES[usize::from(n)])),
            nodes: reach_map(&self.nodes, node),
        };
        let line = self
            .line
            .iter()
            .map(|(n, sealed, limit)| Step {
                project: project(*n),
                sealed: *sealed,
                limit: limit.as_ref().map(|patterns| {
                    patterns
                        .iter()
                        .map(|p| HandlePattern::new(PATTERNS[usize::from(*p)]).unwrap())
                        .collect()
                }),
            })
            .collect();
        let of = UseOf {
            node: node(self.node),
            tree: Tree::default(),
            line: Line(line),
            role: self.role.map(|n| role(ROLES[usize::from(n)])),
            actor: None,
        };
        allows(
            &handle(HANDLES[usize::from(self.handle)]),
            &node(self.held),
            &scope,
            &of,
        )
    }
}

/// `reach` with one more of the pool named, where it names only some.
fn one_more(reach: &Reach<u8>, more: u8) -> Reach<u8> {
    match reach {
        Reach::Every {} => Reach::Every {},
        Reach::Only { only } if only.contains(&more) => reach.clone(),
        Reach::Only { only } => Reach::Only {
            only: only.iter().copied().chain([more]).collect(),
        },
    }
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn naming_one_more_project_role_or_node_never_takes_a_use_away(
        case in case(),
        list in 0u8..3,
        more in 0u8..PROJECTS,
    ) {
        // The value lives on the node of the use, so that more of the cases are let through.
        let case = Case { held: case.node, ..case };
        let mut wider = case.clone();
        match list {
            0 => wider.projects = one_more(&case.projects, more),
            1 => wider.roles = one_more(&case.roles, more % 3),
            _ => wider.nodes = one_more(&case.nodes, more % NODES),
        }
        if case.decide().is_ok() {
            prop_assert_eq!(wider.decide(), Ok(()));
        }
    }

    /// A seal cuts what lies above it, its limits and its seals as well as what the scope names
    /// there, so the line above the project that is sealed is held open and unlimited: the unit
    /// test of limits holds that a limit above a seal no longer reaches below it.
    #[test]
    fn sealing_a_project_never_lets_more_through(
        case in case(),
        at in any::<prop::sample::Index>(),
        own in proptest::sample::subsequence(vec![0u8, 1, 2, 3], 0..=4),
    ) {
        prop_assume!(!case.line.is_empty());
        let case = Case { held: case.node, ..case };
        let at = at.index(case.line.len());
        let mut open = case.clone();
        for step in &mut open.line[at + 1..] {
            step.1 = false;
            step.2 = None;
        }
        open.line[at].1 = false;
        open.line[at].2 = Some(own);
        let mut closed = open.clone();
        closed.line[at].1 = true;
        if closed.decide().is_ok() {
            prop_assert_eq!(open.decide(), Ok(()));
        }
    }
}
