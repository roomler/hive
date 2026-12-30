//! What each layer of the opening block costs a day: its tokens, times the requests that send it,
//! times the price.
//!
//! The tokens of a layer are estimated from its bytes, [`BYTES`] to a token, since no harness says
//! how many a file has. That is good enough to rank the layers and to weigh a saving, and every
//! number made of it is an estimate. What the opening block holds beyond the layers that Hive knows,
//! the base prompt, the definitions of the tools, the list of skills and the brief, is one row:
//! the tokens of a first request less those of the layers.
//!
//! A layer is written to the cache by the first request of a session and by each one that finds the
//! cache cold, and read from it by the others, so the requests of a day come in two counts with a
//! price each ([`Load`]).

use std::collections::BTreeMap;

use hive_core::cost::{CostError, Money};
use hive_core::id::ProjectId;

use super::{Opening, Owner};

/// The bytes that stand for one token.
pub const BYTES: u64 = 4;

/// The requests that the sessions of one project send in a day at one pair of prices, as those of
/// one model.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Load {
    /// The project.
    pub project: ProjectId,
    /// The requests that read the opening block from the cache.
    pub reads: u64,
    /// The price of a million tokens read from it.
    pub read: Money,
    /// The requests that write it.
    pub writes: u64,
    /// The price of a million tokens written.
    pub written: Money,
}

/// What a row of the measure is of.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum What {
    /// A layer, by its place in [`Opening::layers`].
    Layer(usize),
    /// What the sessions of a project carry beyond the layers that Hive knows.
    Rest(ProjectId),
}

/// One row of the measure.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row {
    /// What it is of.
    pub what: What,
    /// Its tokens.
    pub tokens: u64,
    /// The requests that carry it in a day.
    pub requests: u64,
    /// What it costs a day.
    pub per_day: Money,
}

/// The tokens of a text of so many bytes, a part of one as a whole.
pub fn tokens(bytes: usize) -> u64 {
    (bytes as u64).div_ceil(BYTES)
}

/// The rows of the opening blocks, the dearest first. `firsts` gives the tokens of the first
/// request of a session in the middle of those of a project, for each project where they are known.
pub fn measure(
    opening: &Opening<'_>,
    loads: &[Load],
    firsts: &BTreeMap<ProjectId, u64>,
) -> Result<Vec<Row>, CostError> {
    let row = |what, tokens, reach: Reach| -> Result<Row, CostError> {
        Ok(Row {
            what,
            tokens,
            requests: carried(opening, loads, reach)
                .map(|load| load.reads + load.writes)
                .sum(),
            per_day: price(opening, loads, reach, tokens)?,
        })
    };
    let mut rows = Vec::new();
    for (at, layer) in opening.layers.iter().enumerate() {
        let tokens = tokens(layer.text.whole().len());
        rows.push(row(What::Layer(at), tokens, Reach::Of(layer.owner))?);
    }
    for (project, first) in firsts {
        let known: u64 = opening
            .layers
            .iter()
            .filter(|layer| reaches(opening, layer.owner, *project))
            .map(|layer| tokens(layer.text.whole().len()))
            .sum();
        let rest = first.saturating_sub(known);
        rows.push(row(What::Rest(*project), rest, Reach::Only(*project))?);
    }
    rows.sort_by(|one, two| {
        let by_cost = two.per_day.micros().cmp(&one.per_day.micros());
        by_cost
            .then(two.tokens.cmp(&one.tokens))
            .then(one.what.cmp(&two.what))
    });
    Ok(rows)
}

/// What a file of an owner costs less a day where it grows by so many bytes, `None` where it grows
/// or no request is known that carries it.
pub fn saving(
    opening: &Opening<'_>,
    loads: &[Load],
    owner: Owner,
    grows: i64,
) -> Result<Option<Money>, CostError> {
    let reach = Reach::Of(owner);
    // A part of a token is none here. The saving is an estimate all the same: a file of a folder
    // counts with every session of its project, also with one that does not load it.
    let tokens = u64::try_from(-grows).unwrap_or(0) / BYTES;
    if tokens == 0 || carried(opening, loads, reach).next().is_none() {
        return Ok(None);
    }
    price(opening, loads, reach, tokens).map(Some)
}

/// Whose sessions carry a thing.
#[derive(Clone, Copy)]
enum Reach {
    /// Those that load a layer of this owner.
    Of(Owner),
    /// Those of this project alone.
    Only(ProjectId),
}

/// Whether the sessions of a project load a layer of an owner. On which node a session runs is not
/// known here, so a layer of a node counts for none.
fn reaches(opening: &Opening<'_>, owner: Owner, project: ProjectId) -> bool {
    match owner {
        Owner::Person => true,
        Owner::Project(of) => opening.within_seal(project).contains(&of),
        Owner::Node(_) => false,
    }
}

/// The loads that carry a thing.
fn carried<'a>(
    opening: &'a Opening<'_>,
    loads: &'a [Load],
    reach: Reach,
) -> impl Iterator<Item = &'a Load> {
    loads.iter().filter(move |load| match reach {
        Reach::Of(owner) => reaches(opening, owner, load.project),
        Reach::Only(project) => load.project == project,
    })
}

/// What so many tokens cost in a day.
fn price(
    opening: &Opening<'_>,
    loads: &[Load],
    reach: Reach,
    tokens: u64,
) -> Result<Money, CostError> {
    let mut millionths: u128 = 0;
    for load in carried(opening, loads, reach) {
        for (requests, price) in [(load.reads, load.read), (load.writes, load.written)] {
            let one = u128::from(tokens) * u128::from(price.micros());
            let all = one.checked_mul(u128::from(requests));
            let sum = all.and_then(|all| millionths.checked_add(all));
            millionths = sum.ok_or(CostError::TooLarge)?;
        }
    }
    Money::from_millionths(millionths)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{id, layer, project};
    use super::*;

    fn dollars(text: &str) -> Money {
        Money::from_dollars(text).expect("an amount")
    }

    fn load(n: usize, reads: u64, writes: u64) -> Load {
        Load {
            project: id(n),
            reads,
            read: dollars("0.5"),
            writes,
            written: dollars("10"),
        }
    }

    #[test]
    fn a_layer_costs_its_tokens_times_the_requests_that_carry_it() {
        let projects = [
            project(1, None, false),
            project(2, Some(1), false),
            project(3, Some(1), true),
        ];
        let layers = [
            layer(Owner::Person, &"a".repeat(4_000)),
            layer(Owner::Project(id(1)), &"a".repeat(8_000)),
            layer(Owner::Project(id(2)), &"a".repeat(3_999)),
            layer(Owner::Node(id(9)), "a"),
        ];
        let opening = Opening {
            layers: &layers,
            projects: &projects,
            ..Opening::default()
        };
        let loads = [load(2, 1_000, 10), load(2, 1_000, 0), load(3, 2_000, 0)];
        let firsts = BTreeMap::from([(id(2), 10_000), (id(3), 500)]);
        let rows = measure(&opening, &loads, &firsts).expect("it is measured");
        let read: Vec<(What, u64, u64, Money)> = rows
            .iter()
            .map(|row| (row.what, row.tokens, row.requests, row.per_day))
            .collect();
        // A thousand tokens read a thousand times are a million, at $0.50, and written ten times
        // ten thousand, at $0.10. What is sealed gets nothing from above but the person's own.
        assert_eq!(
            read,
            [
                (What::Rest(id(2)), 6_000, 2_010, dollars("6.6")),
                (What::Layer(1), 2_000, 2_010, dollars("2.2")),
                (What::Layer(0), 1_000, 4_010, dollars("2.1")),
                (What::Layer(2), 1_000, 2_010, dollars("1.1")),
                (What::Layer(3), 1, 0, Money::ZERO),
                (What::Rest(id(3)), 0, 2_000, Money::ZERO),
            ]
        );

        let saved = |owner, grows| saving(&opening, &loads, owner, grows).expect("an amount");
        assert_eq!(saved(Owner::Project(id(2)), -4_003), Some(dollars("1.1")));
        assert_eq!(saved(Owner::Person, -4_000), Some(dollars("2.1")));
        assert_eq!(saved(Owner::Person, -3), None, "less than a token");
        assert_eq!(saved(Owner::Person, 400), None, "it grows");
        assert_eq!(saved(Owner::Node(id(9)), -400), None, "no request is known");
    }

    #[test]
    fn an_amount_that_no_number_holds_is_an_error() {
        let layers = [layer(Owner::Person, "a")];
        let opening = Opening {
            layers: &layers,
            ..Opening::default()
        };
        let mut load = load(1, u64::MAX, 0);
        load.read = Money::from_micros(hive_core::cost::MAX_EXACT).expect("an amount");
        let rows = measure(&opening, &[load], &BTreeMap::new());
        assert_eq!(rows, Err(CostError::TooLarge));
    }
}
