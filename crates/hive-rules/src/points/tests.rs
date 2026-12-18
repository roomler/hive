//! The names of the points and the check of what stands on them.

use super::*;
use crate::contract::{Answered, Ask, Runner, Verdict};
use hive_core::name::RuleName;

#[test]
fn every_point_has_one_stored_name_and_back() {
    assert_eq!(NAMES.len(), Point::ALL.len());
    for &point in Point::ALL {
        assert_eq!(named(name(point)), Some(point), "{point:?}");
        assert_eq!(of_stored(&stored(point)), Some(point), "{point:?}");
    }
}

/// A name is a point's only as it is stored: not in another case, not cut short, not grown.
#[test]
fn a_point_is_named_only_by_its_stored_name_exactly() {
    for (point, name) in NAMES {
        let short = &name[..name.len() - 1];
        for near in [
            name.to_uppercase(),
            short.to_owned(),
            format!("{name}_"),
            format!(" {name}"),
        ] {
            assert_eq!(named(&near), None, "{near:?} names no point, not {point:?}");
        }
    }
    assert_eq!(named(""), None);
    assert_eq!(named("tool"), None);
}

#[test]
fn no_name_of_a_point_is_the_name_of_a_kind() {
    let ledger =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../hive-core/golden/ledger.txt");
    let text = std::fs::read_to_string(&ledger)
        .unwrap_or_else(|error| panic!("{}: {error}", ledger.display()));
    let kinds: Vec<&str> = text
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_whitespace().nth(1))
        .collect();
    assert!(
        kinds.contains(&"tool.called"),
        "the ledger names its kinds in its second column"
    );
    for (point, name) in NAMES {
        assert!(
            !kinds.contains(name),
            "the stored name of {point:?}, {name}, is the name of a kind of the ledger. Give the point a name that no kind has in NAMES of crates/hive-rules/src/points/mod.rs"
        );
    }
}

/// A rule that runs what it is given on the points it is given, and decides nothing.
struct On {
    name: RuleName,
    points: Vec<Point>,
    runs: Runner,
}

impl Rule for On {
    fn name(&self) -> &RuleName {
        &self.name
    }
    fn points(&self) -> &[Point] {
        &self.points
    }
    fn runs(&self) -> Runner {
        self.runs
    }
    fn reports_only(&self) -> bool {
        false
    }
    fn unreachable(&self) -> Unreachable {
        Unreachable::Open
    }
    fn answered(&self) -> Answered {
        Answered::Home
    }
    fn evaluate(&self, _: &Ask) -> Option<Verdict> {
        None
    }
}

/// On each point of milliseconds, a rule that runs `runs` is refused, and the refusal names it.
fn refused_on_every_hot_point(runs: Runner) {
    let hot_points: Vec<Point> = Point::ALL
        .iter()
        .copied()
        .filter(|point| hot(*point))
        .collect();
    assert!(!hot_points.is_empty(), "some point is one of milliseconds");
    let name: RuleName = "slow-on-a-hot-point"
        .parse()
        .unwrap_or_else(|error| panic!("{error:?}"));
    for &point in &hot_points {
        let rule = On {
            name: name.clone(),
            points: vec![point],
            runs,
        };
        let refusal = stands(&rule).expect_err("a rule that is not code stands on no hot point");
        assert_eq!(
            refusal,
            ListError::MayNotRun {
                rule: name.clone(),
                point,
                runs,
            }
        );
        assert!(
            refusal.to_string().contains("slow-on-a-hot-point"),
            "{refusal}"
        );
    }
    for &point in Point::ALL.iter().filter(|point| !hot(**point)) {
        let rule = On {
            name: name.clone(),
            points: vec![point],
            runs: Runner::Code,
        };
        assert_eq!(stands(&rule), Ok(()), "code stands on {point:?}");
    }
}

#[test]
fn an_agent_on_a_point_of_milliseconds_is_refused_by_name() {
    refused_on_every_hot_point(Runner::Agent);
}

#[test]
fn a_script_on_a_point_of_milliseconds_is_refused_by_name() {
    refused_on_every_hot_point(Runner::Script);
}
