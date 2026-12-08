//! Cost, grouped as a request asks: `GET /v1/cost?by=tier,day&project=...&from=...&to=...`.
//!
//! The projection of cost (B10) prices every request once, by the one function of `hive-core`,
//! and sums the requests of a session for each day, model and tier into a [`CostLine`]. A line is
//! the finest grain that the API answers from: every key that a request may group by is a fact of
//! the line. [`table`] sums lines into the rows that a request asks for. The server (B14) and the
//! mock server both call it, so a grouping means the same on both, and neither prices anything.
//! A sum adds whole micro-dollars and rounds nothing, and a request whose cost is unknown is counted
//! apart, never as nothing.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use hive_core::cost::{CostError, Count, TokenCounts};
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId};
use hive_core::name::{HarnessName, RoleName};
use hive_core::placement::{AccountRef, DialSetting, Tier};
use hive_core::time::Timestamp;

use super::cursor::Cursor;
use super::query::{CostQuery, Day};
use super::views::CostSum;

/// What a request groups by. Serialised as its name, as in `by=tier,day`.
///
/// A key that a later revision adds is read as `other` in an answer, and a request cannot name
/// `other`.
#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CostBy {
    /// The project of the run.
    Project,
    /// The run.
    Run,
    /// The agent.
    Agent,
    /// The session.
    Session,
    /// The tier of the session's placement.
    Tier,
    /// The role of the agent.
    Role,
    /// The account of the session.
    Account,
    /// The node of the session.
    Node,
    /// The model that answered.
    Model,
    /// The harness of the session.
    Harness,
    /// The day, in the zone of the installation.
    Day,
    /// A key that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

impl CostBy {
    /// Every key that a request may group by. [`CostBy::Other`] is none of them.
    pub const ALL: [Self; 11] = [
        Self::Project,
        Self::Run,
        Self::Agent,
        Self::Session,
        Self::Tier,
        Self::Role,
        Self::Account,
        Self::Node,
        Self::Model,
        Self::Harness,
        Self::Day,
    ];
}

/// The value of one key of a row. Serialised with the key it is for:
/// `{"by":"tier","tier":"deep"}`, `{"by":"day","day":"2026-12-06"}`. A `null` value is a group of
/// its own, such as the requests of sessions whose tier nobody chose. A key that a later revision
/// adds is read as `{"by":"other"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "by", rename_all = "snake_case")]
pub enum CostKey {
    /// The project.
    Project {
        /// The project.
        project: ProjectId,
    },
    /// The run.
    Run {
        /// The run.
        run: RunId,
    },
    /// The agent.
    Agent {
        /// The agent.
        agent: AgentId,
    },
    /// The session.
    Session {
        /// The session.
        session: SessionId,
    },
    /// The tier.
    Tier {
        /// The tier, or `null` for an observed placement.
        tier: Option<Tier>,
    },
    /// The role.
    Role {
        /// The role, or `null` for an agent that nothing gave one.
        role: Option<RoleName>,
    },
    /// The account.
    Account {
        /// The account, or `null` while no harness reported it.
        account: Option<AccountRef>,
    },
    /// The node.
    Node {
        /// The node.
        node: NodeId,
    },
    /// The model.
    Model {
        /// The model, or `null` where the harness reported none.
        model: Option<DialSetting>,
    },
    /// The harness.
    Harness {
        /// The harness.
        harness: HarnessName,
    },
    /// The day.
    Day {
        /// The day.
        day: Day,
    },
    /// A key that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

impl CostKey {
    /// The value of `by` for a line. [`CostBy::Other`] has none.
    pub fn of(line: &CostLine, by: CostBy) -> Option<Self> {
        Some(match by {
            CostBy::Project => Self::Project {
                project: line.project,
            },
            CostBy::Run => Self::Run { run: line.run },
            CostBy::Agent => Self::Agent { agent: line.agent },
            CostBy::Session => Self::Session {
                session: line.session,
            },
            CostBy::Tier => Self::Tier { tier: line.tier },
            CostBy::Role => Self::Role {
                role: line.role.clone(),
            },
            CostBy::Account => Self::Account {
                account: line.account.clone(),
            },
            CostBy::Node => Self::Node { node: line.node },
            CostBy::Model => Self::Model {
                model: line.model.clone(),
            },
            CostBy::Harness => Self::Harness {
                harness: line.harness.clone(),
            },
            CostBy::Day => Self::Day {
                day: line.day.clone(),
            },
            CostBy::Other => return None,
        })
    }

    /// What a row is ordered by in its column: the value as it is serialised, and a `null` value
    /// after every other.
    fn order(&self) -> (bool, String) {
        let value = match serde_json::to_value(self) {
            Ok(serde_json::Value::Object(mut fields)) => {
                let by = fields.remove("by");
                let by = by
                    .as_ref()
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                fields.remove(by).unwrap_or(serde_json::Value::Null)
            }
            _ => serde_json::Value::Null,
        };
        match value {
            serde_json::Value::Null => (true, String::new()),
            serde_json::Value::String(text) => (false, text),
            other => (false, other.to_string()),
        }
    }
}

/// What a group of requests consumed. Its default is what no request consumed.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CostAmounts {
    /// Their cost.
    pub cost: CostSum,
    /// The requests.
    pub requests: Count,
    /// Their tokens by class.
    pub tokens: TokenCounts,
    /// The requests that found the cache of their session cold and wrote its context again.
    pub cold_starts: Count,
    /// What those requests cost.
    pub cold_start_cost: CostSum,
}

impl Default for CostAmounts {
    fn default() -> Self {
        Self {
            cost: CostSum::default(),
            requests: Count::ZERO,
            tokens: TokenCounts::ZERO,
            cold_starts: Count::ZERO,
            cold_start_cost: CostSum::default(),
        }
    }
}

impl CostAmounts {
    /// The sum of two, amount by amount, or [`CostError::TooLarge`] past what a JSON reader holds
    /// exactly. Nothing is rounded.
    pub fn checked_add(&self, other: &Self) -> Result<Self, CostError> {
        let Self {
            cost,
            requests,
            tokens,
            cold_starts,
            cold_start_cost,
        } = other;
        Ok(Self {
            cost: self.cost.checked_add(*cost)?,
            requests: self.requests.checked_add(*requests)?,
            tokens: self.tokens.checked_add(tokens)?,
            cold_starts: self.cold_starts.checked_add(*cold_starts)?,
            cold_start_cost: self.cold_start_cost.checked_add(*cold_start_cost)?,
        })
    }
}

/// One row: the values of the keys asked for, in the order of `by`, and the amounts.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CostRow {
    /// The values, one for each key of `by`, in its order.
    pub key: Vec<CostKey>,
    /// What the requests of the row consumed.
    pub amounts: CostAmounts,
}

/// `GET /v1/cost`: the rows, by the order of their keys, and the total of the rows.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CostTable {
    /// The cursor of the last event that the table reflects.
    pub cursor: Cursor,
    /// When the server made it.
    pub at: Timestamp,
    /// The projects it covers, every subtree expanded, or `null` for all.
    pub narrowed: Option<Vec<ProjectId>>,
    /// The zone of its days.
    pub zone: String,
    /// The keys, as asked.
    pub by: Vec<CostBy>,
    /// The rows.
    pub rows: Vec<CostRow>,
    /// All rows together.
    pub total: CostAmounts,
}

/// The finest grain of cost: the requests of one session on one day with one model. The projection
/// of cost makes lines and the server sums them. It is no answer of a route: it is what a golden
/// log's views hold for cost, and what the server reads from the projection of its own build, so
/// it refuses a field that it does not know.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CostLine {
    /// The project of the run.
    pub project: ProjectId,
    /// The run.
    pub run: RunId,
    /// The agent.
    pub agent: AgentId,
    /// The session.
    pub session: SessionId,
    /// The tier of its placement, or `null` for an observed one.
    pub tier: Option<Tier>,
    /// The role of its agent.
    pub role: Option<RoleName>,
    /// Its account.
    pub account: Option<AccountRef>,
    /// Its node.
    pub node: NodeId,
    /// Its harness.
    pub harness: HarnessName,
    /// The model that answered.
    pub model: Option<DialSetting>,
    /// The day.
    pub day: Day,
    /// The last request of the line, so that a table can say how fresh it is.
    pub last_at: Timestamp,
    /// What its requests consumed.
    pub amounts: CostAmounts,
}

/// Sums the lines that the query admits into the rows that it asks for, with their total.
///
/// A line is admitted where its project is in `projects`, the set of the query expanded already
/// (`None` for every project), its run is the query's run where it names one, and its day lies from
/// `from` to `to`, both included, where they are given. Each distinct value of the keys of `by`, in
/// their order, is one row, and the rows are ordered by their keys, the first key first, each by
/// its value as it is serialised, a `null` value last. With no key, every admitted line is one row
/// with an empty key. Where no line is admitted there is no row, and the total is nothing. A key
/// of [`CostBy::Other`] groups nothing: the reader of the query refuses it.
pub fn table(
    lines: &[CostLine],
    query: &CostQuery,
    projects: Option<&[ProjectId]>,
) -> Result<(Vec<CostRow>, CostAmounts), CostError> {
    let admitted = lines.iter().filter(|line| {
        projects.is_none_or(|projects| projects.contains(&line.project))
            && query.run.is_none_or(|run| run == line.run)
            && query.from.as_ref().is_none_or(|from| &line.day >= from)
            && query.to.as_ref().is_none_or(|to| &line.day <= to)
    });
    let mut rows: Vec<(Vec<(bool, String)>, CostRow)> = Vec::new();
    let mut total = CostAmounts::default();
    for line in admitted {
        let key: Vec<CostKey> = query
            .by
            .iter()
            .filter_map(|by| CostKey::of(line, *by))
            .collect();
        total = total.checked_add(&line.amounts)?;
        match rows.iter_mut().find(|(_, row)| row.key == key) {
            Some((_, row)) => row.amounts = row.amounts.checked_add(&line.amounts)?,
            None => {
                let order = key.iter().map(CostKey::order).collect();
                let amounts = line.amounts.clone();
                rows.push((order, CostRow { key, amounts }));
            }
        }
    }
    rows.sort_by(|(a, _), (b, _)| a.cmp(b));
    Ok((rows.into_iter().map(|(_, row)| row).collect(), total))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hive_core::cost::{Money, TokenCountFields};

    const PROJECT_A: &str = "019af463-8f9b-7002-8203-0405060708a1";
    const PROJECT_B: &str = "019af463-8f9b-7002-8203-0405060708b1";

    /// An id of the given kind whose last digits are `n`.
    fn id<T: core::str::FromStr>(kind: u8, n: u8) -> T
    where
        T::Err: core::fmt::Debug,
    {
        format!("019af463-8f9b-700{kind}-8203-0405060708{n:02x}")
            .parse()
            .expect("a text of the test reads as its type")
    }

    fn amounts(micros: u64, unpriced: u64, input: u64) -> CostAmounts {
        CostAmounts {
            cost: CostSum {
                money: Money::from_micros(micros).expect("an amount within the bounds of money"),
                unpriced: Count::new(unpriced).expect("an amount within the bounds of money"),
            },
            requests: Count::new(1 + unpriced).expect("an amount within the bounds of money"),
            tokens: TokenCounts::new(TokenCountFields {
                input: Count::new(input).expect("a count within its bounds"),
                ..TokenCountFields::default()
            })
            .expect("a count within its bounds"),
            cold_starts: Count::new(micros % 2).expect("a count within its bounds"),
            cold_start_cost: CostSum {
                money: Money::from_micros(micros / 10)
                    .expect("an amount within the bounds of money"),
                unpriced: Count::default(),
            },
        }
    }

    /// The line `n` of a set in which every key takes two values, so that each key alone splits
    /// the set in two and only that key does.
    fn line(n: u8) -> CostLine {
        let bit = |b: u8| (n >> b) & 1;
        CostLine {
            project: if bit(0) == 0 { PROJECT_A } else { PROJECT_B }
                .parse()
                .expect("a text of the test reads as its type"),
            run: id(1, bit(1)),
            agent: id(3, bit(2)),
            session: id(4, bit(3)),
            tier: [Some(Tier::Deep), None][usize::from(bit(4))],
            role: [
                Some(
                    "reviewer"
                        .parse()
                        .expect("a text of the test reads as its type"),
                ),
                None,
            ][usize::from(bit(5))]
            .clone(),
            account: [None, Some(AccountRef::Listed { account: id(5, 1) })][usize::from(bit(6))]
                .clone(),
            node: id(6, bit(7)),
            harness: ["claude-code", "codex"][usize::from(bit(0) ^ bit(1))]
                .parse()
                .expect("a text of the test reads as its type"),
            model: [
                None,
                Some(DialSetting::from_reported("claude-opus-5").expect("a reported dial reads")),
            ][usize::from(bit(1) ^ bit(2))]
            .clone(),
            day: ["2026-12-05", "2026-12-06"][usize::from(bit(2) ^ bit(3))]
                .parse()
                .expect("a reported dial reads"),
            last_at: Timestamp::from_unix_millis(1_765_000_000_000).expect("a time of the test"),
            amounts: amounts(1_000 * u64::from(n) + 7, u64::from(n % 3), u64::from(n)),
        }
    }

    fn lines() -> Vec<CostLine> {
        (0..=255).map(line).collect()
    }

    fn sum(lines: &[&CostLine]) -> CostAmounts {
        lines.iter().fold(CostAmounts::default(), |total, line| {
            total
                .checked_add(&line.amounts)
                .expect("a sum within the bounds of money")
        })
    }

    #[test]
    fn each_key_alone_splits_the_lines_by_its_own_value() {
        let lines = lines();
        for by in CostBy::ALL {
            let query = CostQuery {
                by: vec![by],
                ..CostQuery::default()
            };
            let (rows, total) =
                table(&lines, &query, None).expect("the cost lines of the test sum");
            assert_eq!(
                rows.len(),
                2,
                "cost::table by {by:?} gives {} rows where the lines hold two values of it: the key is left out of the grouping in CostKey::of or table",
                rows.len()
            );
            for row in &rows {
                let [key] = row.key.as_slice() else {
                    panic!("a row by {by:?} has {} keys", row.key.len());
                };
                let members: Vec<&CostLine> = lines
                    .iter()
                    .filter(|line| CostKey::of(line, by).as_ref() == Some(key))
                    .collect();
                assert_eq!(members.len(), 128, "{key:?} groups {} lines", members.len());
                assert_eq!(
                    row.amounts,
                    sum(&members),
                    "the row {key:?} by {by:?} is not the sum of its lines: an amount is left out of CostAmounts::checked_add"
                );
            }
            assert_eq!(total, sum(&lines.iter().collect::<Vec<_>>()));
        }
    }

    #[test]
    fn two_keys_group_by_both_in_the_order_asked() {
        let lines = lines();
        let query = CostQuery {
            by: vec![CostBy::Day, CostBy::Tier],
            ..CostQuery::default()
        };
        let (rows, total) = table(&lines, &query, None).expect("the cost lines of the test sum");
        let keys: Vec<String> = rows
            .iter()
            .map(|row| serde_json::to_string(&row.key).expect("a value of the test writes as JSON"))
            .collect();
        assert_eq!(
            keys,
            [
                r#"[{"by":"day","day":"2026-12-05"},{"by":"tier","tier":"deep"}]"#,
                r#"[{"by":"day","day":"2026-12-05"},{"by":"tier","tier":null}]"#,
                r#"[{"by":"day","day":"2026-12-06"},{"by":"tier","tier":"deep"}]"#,
                r#"[{"by":"day","day":"2026-12-06"},{"by":"tier","tier":null}]"#,
            ]
        );
        let rows_total = rows.iter().fold(CostAmounts::default(), |sum, row| {
            sum.checked_add(&row.amounts)
                .expect("a sum within the bounds of money")
        });
        assert_eq!(rows_total, total, "the rows do not add up to the total");
    }

    #[test]
    fn the_query_admits_by_project_run_and_days() {
        let lines = lines();
        let a: ProjectId = PROJECT_A
            .parse()
            .expect("a text of the test reads as its type");
        let run: RunId = id(1, 1);
        let query = CostQuery {
            run: Some(run),
            from: Some(
                "2026-12-06"
                    .parse()
                    .expect("a text of the test reads as its type"),
            ),
            to: Some(
                "2026-12-06"
                    .parse()
                    .expect("a text of the test reads as its type"),
            ),
            ..CostQuery::default()
        };
        let (rows, total) =
            table(&lines, &query, Some(&[a])).expect("the cost lines of the test sum");
        let admitted: Vec<&CostLine> = lines
            .iter()
            .filter(|l| l.project == a && l.run == run && l.day.as_str() == "2026-12-06")
            .collect();
        assert_eq!(admitted.len(), 32);
        assert_eq!(total, sum(&admitted));
        assert_eq!(rows.len(), 1);
        assert!(
            rows[0].key.is_empty(),
            "a table by nothing has one row with an empty key"
        );
        let (rows, total) =
            table(&lines, &query, Some(&[])).expect("the cost lines of the test sum");
        assert!(rows.is_empty(), "no project admits no line");
        assert_eq!(total, CostAmounts::default());
        let before = CostQuery {
            to: Some(
                "2026-12-04"
                    .parse()
                    .expect("a text of the test reads as its type"),
            ),
            ..CostQuery::default()
        };
        assert!(
            table(&lines, &before, None)
                .expect("the cost lines of the test sum")
                .0
                .is_empty(),
            "no line is admitted before the first day of the lines"
        );
    }

    #[test]
    fn a_sum_past_what_a_reader_holds_is_refused_and_not_rounded() {
        let mut big = line(0);
        big.amounts.cost.money = Money::from_micros(hive_core::cost::MAX_EXACT)
            .expect("an amount within the bounds of money");
        let query = CostQuery::default();
        assert_eq!(
            table(&[big.clone(), big], &query, None),
            Err(CostError::TooLarge)
        );
    }

    #[test]
    fn a_key_is_written_with_its_name_and_a_later_one_reads_as_other() {
        let key = CostKey::of(&line(0), CostBy::Day).expect("the line has a key by day");
        assert_eq!(
            serde_json::to_string(&key).expect("a value of the test writes as JSON"),
            r#"{"by":"day","day":"2026-12-05"}"#
        );
        let later: CostKey = serde_json::from_str(r#"{"by":"week","week":"2026-W49"}"#)
            .expect("the JSON of the test reads as its type");
        assert_eq!(later, CostKey::Other);
        let later: CostBy =
            serde_json::from_str(r#""week""#).expect("the JSON of the test reads as its type");
        assert_eq!(later, CostBy::Other);
        assert_eq!(CostKey::of(&line(0), CostBy::Other), None);
        for by in CostBy::ALL {
            let key = CostKey::of(&line(0), by).unwrap_or_else(|| {
                panic!("CostKey::of gives no key for {by:?}: every key of CostBy::ALL has its value in a line of cost (cost.rs)")
            });
            let text = serde_json::to_value(&key).expect("a value of the test writes as JSON");
            assert_eq!(
                text["by"],
                serde_json::to_value(by).expect("a value of the test writes as JSON")
            );
            assert_eq!(
                serde_json::from_value::<CostKey>(text)
                    .expect("the JSON of the test reads as its type"),
                key
            );
        }
    }

    #[test]
    fn a_line_refuses_a_field_it_does_not_know() {
        let mut text = serde_json::to_value(line(3)).expect("a value of the test writes as JSON");
        assert_eq!(
            serde_json::from_value::<CostLine>(text.clone())
                .expect("the JSON of the test reads as its type"),
            line(3)
        );
        text["later"] = 1.into();
        assert!(
            serde_json::from_value::<CostLine>(text).is_err(),
            "a line refuses a field that it does not know"
        );
    }
}
