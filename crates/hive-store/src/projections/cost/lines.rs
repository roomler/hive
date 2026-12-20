//! The lines of cost: the finest grain that a sum of cost reads.
//!
//! A line holds the requests of one session that count under one agent, on one day, by one
//! model, with one placement: the grain of `CostLine` of the API, which the server maps a line
//! into and sums with `cost::table`, so that every sum of cost is the same in every view. A line
//! carries the effort of its placement beside it, which the API's line does not, for the effort
//! mix of the measures.
//!
//! A reading makes the lines from the parts of each session ([`super::Chain::parts`]) and the
//! spine of the tree:
//!
//! - a session that does not count yet (its start, the start of its agent or the start of its run
//!   has not come) makes no line, and its amounts are what waits;
//! - the agent of a part is the agent that its envelope names where that agent's run started, and
//!   the agent of the session otherwise, so parts of two envelopes may make one line;
//! - a session that ran with one placement makes one line of each part. A session whose placement
//!   changed after its first request, by an enforced decision or by a resume that names a
//!   placement, is read request by request, each under the placement in force at its point, and
//!   a request stamped before the first placement of its session under that first placement;
//! - a line's account is the account of its placement, as listed: a fingerprint that an account
//!   of the list carries becomes that account. The record of B09 gives a chosen placement whose
//!   account came from the parent or was kept the account of the session's first report that
//!   states one; any other chosen placement that names no account makes a line of no account, as
//!   the reading of the test kit does.
//!
//! A session that has no requests of its own and a reading of its status that states the
//! harness's figure of its cost makes one line of that figure ([`super::status`]), with no
//! request: under the agent of the envelope of that reading, as a request counts, on the day of
//! that reading, by the model of the latest reading that states one, and under the placement in
//! force at that reading's point. Where its session does not count yet, or ran with no placement,
//! the figure waits, as a request does.
//!
//! Every request of a session is in one line or in what waits, and none in both: the lines and
//! what waits add up to the requests that the projection holds, and so does their money, with the
//! figure of each session that has no requests of its own beside them.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::account::Account;
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId, TurnId};
use hive_core::name::{HarnessName, RoleName};
use hive_core::placement::{AccountRef, DialSetting, Placement, PlacementFields, Tier};
use hive_core::spine::AgentRole;
use hive_core::time::Timestamp;

use super::amounts::{Amounts, Beside};
use super::day::Day;
use super::spine::Spine;
use super::{Chain, Cost, Point};

/// One line of cost.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Line {
    /// The project of the run.
    pub project: ProjectId,
    /// The run of the agent.
    pub run: RunId,
    /// The agent that the requests count under.
    pub agent: AgentId,
    /// The session.
    pub session: SessionId,
    /// The tier of a chosen placement; an observed one has none.
    pub tier: Option<Tier>,
    /// The role of the agent, where it has a role of Hive.
    pub role: Option<RoleName>,
    /// The account, as listed.
    pub account: Option<AccountRef>,
    /// The node.
    pub node: NodeId,
    /// The harness.
    pub harness: HarnessName,
    /// The model that answered, `None` for the requests that this build does not read.
    pub model: Option<DialSetting>,
    /// The effort of the placement.
    pub effort: Option<DialSetting>,
    /// The day, in the zone of the projection.
    pub day: Day,
    /// The time of the last request of the line, or of the reading of a line of a figure of the
    /// status.
    pub last_at: Timestamp,
    /// What the requests consumed.
    pub amounts: Amounts,
    /// Hive's price beside the harness's figure.
    pub beside: Beside,
}

/// The lines of one reading, and what waits.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Lines {
    /// The lines, by session, then agent, day, model and placement.
    pub lines: Vec<Line>,
    /// The requests whose session does not count yet: what the person's decision of 2026-12-08
    /// keeps aside until the start of the run comes, the figure that `CostTable` may later carry.
    pub waiting: Amounts,
}

/// The account of a placement as a line names it: a fingerprint that a listed account carries is
/// that account, and every other reference stays as it is.
pub fn listed(accounts: &[Account], reference: &AccountRef) -> AccountRef {
    match reference {
        AccountRef::Fingerprint { fingerprint } => accounts
            .iter()
            .find(|account| account.fingerprint.as_ref() == Some(fingerprint))
            .map_or_else(
                || reference.clone(),
                |account| AccountRef::Listed {
                    account: account.id,
                },
            ),
        AccountRef::Listed { .. } => reference.clone(),
    }
}

/// The key that groups the requests of a session into lines: the agent they count under, the
/// day, the model as its stored text (`None` for the requests that this build does not read), and
/// the placement as its stored text.
pub type LineKey = (AgentId, Day, Option<String>, String);

/// What the requests of one line consumed, Hive's price beside the harness's figure, and the time
/// of the last of them.
type Group = (Amounts, Beside, Timestamp);

/// The stored text of a placement, by which two placements are one or two.
fn text_of(placement: &Placement) -> String {
    serde_json::to_string(placement).unwrap_or_default()
}

/// What is in force at a point of a session, of a list of what took effect from points: the last
/// that took effect at or before the point, and the first for a point before every one of them.
/// A session has a placement from its start, so a request stamped before the first placement of
/// its session is a skew between the clocks of two sources, and counts under that first placement.
/// `None` only for an empty list.
pub(crate) fn in_force<T>(list: &[(Option<Point>, T)], point: Point) -> Option<&T> {
    list.iter()
        .rev()
        .find(|(from, _)| from.is_none_or(|from| from <= point))
        .or_else(|| list.first())
        .map(|(_, value)| value)
}

/// What a line is of, beside its placement and its amounts: the session, the agent it counts
/// under, the model, the day and the time of the last of what it holds.
struct Made {
    session: SessionId,
    agent: AgentId,
    model: Option<DialSetting>,
    day: Day,
    last_at: Timestamp,
}

impl Lines {
    /// Adds a line under a placement, or the amounts to what waits where the run of its agent has
    /// not started.
    fn push(
        &mut self,
        spine: &Spine<'_>,
        accounts: &[Account],
        made: Made,
        placement: &Placement,
        (amounts, beside): (Amounts, Beside),
    ) {
        let Some((record, run)) = spine.agent(made.agent) else {
            self.waiting.add(&amounts);
            return;
        };
        let (tier, effort, account) = match &**placement {
            PlacementFields::Chosen {
                tier,
                effort,
                account,
                ..
            } => (Some(*tier), effort, account),
            PlacementFields::Observed {
                effort, account, ..
            } => (None, effort, account),
        };
        let role = match &record.role {
            Some(AgentRole::Role { role }) => Some(role.clone()),
            _ => None,
        };
        self.lines.push(Line {
            project: run.project,
            run: run.id,
            agent: made.agent,
            session: made.session,
            tier,
            role,
            account: account
                .as_ref()
                .map(|reference| listed(accounts, reference)),
            node: placement.node(),
            harness: placement.harness().clone(),
            model: made.model,
            effort: effort.clone(),
            day: made.day,
            last_at: made.last_at,
            amounts,
            beside,
        });
    }
}

/// Adds to a group.
fn add_to(groups: &mut BTreeMap<LineKey, Group>, key: LineKey, group: &Group) {
    let sum = groups
        .entry(key)
        .or_insert_with(|| (Amounts::default(), Beside::default(), Timestamp::MIN));
    sum.0.add(&group.0);
    sum.1.add(&group.1);
    sum.2 = sum.2.max(group.2);
}

impl Cost {
    /// The lines of the projection, read against the tree of the moment.
    pub fn lines(&self, spine: &Spine<'_>, accounts: &[Account]) -> Lines {
        self.lines_with(spine, accounts, |session| spine.placements(session))
    }

    /// The lines of the sessions `sessions` alone, as [`Cost::lines`] gives them and in its order,
    /// with what of those sessions waits: what a reading of the sessions of a few runs needs, as a
    /// step of the fold reads the groups that it folds, at the cost of those sessions and not of
    /// every session that the projection holds. Over the spine of the runs of whole groups of the
    /// tree (`Spine::of_runs`), the lines of the sessions of those groups are those that
    /// [`Cost::lines`] gives of them over the spine of the whole tree.
    pub fn lines_of(
        &self,
        spine: &Spine<'_>,
        accounts: &[Account],
        sessions: &BTreeSet<SessionId>,
    ) -> Lines {
        self.lines_among(
            spine,
            accounts,
            |session| spine.placements(session),
            Some(sessions),
        )
    }

    /// The lines, with the placements that each session ran with as `placements` gives them.
    fn lines_with(
        &self,
        spine: &Spine<'_>,
        accounts: &[Account],
        placements: impl Fn(SessionId) -> Vec<(Option<Point>, Placement)>,
    ) -> Lines {
        self.lines_among(spine, accounts, placements, None)
    }

    /// [`Cost::lines_with`] of the sessions that `only` names, or of every session where it names
    /// none.
    fn lines_among(
        &self,
        spine: &Spine<'_>,
        accounts: &[Account],
        placements: impl Fn(SessionId) -> Vec<(Option<Point>, Placement)>,
        only: Option<&BTreeSet<SessionId>>,
    ) -> Lines {
        let mut lines = Lines::default();
        let chains: Box<dyn Iterator<Item = (&SessionId, &Chain)>> = match only {
            None => Box::new(self.chains()),
            Some(sessions) => Box::new(
                (sessions.iter()).filter_map(|session| Some((session, self.chain(*session)?))),
            ),
        };
        for (session, chain) in chains {
            if spine.session(*session).is_none() {
                for sums in chain.parts.values() {
                    lines.waiting.add(&sums.amounts);
                }
                continue;
            }
            let placements = placements(*session);
            let texts: Vec<(String, &Placement)> = placements
                .iter()
                .map(|(_, placement)| (text_of(placement), placement))
                .collect();
            let (groups, waiting) = self.split(spine, *session, &placements);
            lines.waiting.add(&waiting);
            for (key, (amounts, beside, last_at)) in groups {
                let (agent, day, model, text) = key;
                let placement = texts
                    .iter()
                    .find(|(known, _)| *known == text)
                    .map(|(_, placement)| *placement);
                let (Some(placement), Ok(model)) =
                    (placement, model.map(DialSetting::try_from).transpose())
                else {
                    lines.waiting.add(&amounts);
                    continue;
                };
                let made = Made {
                    session: *session,
                    agent,
                    model,
                    day,
                    last_at,
                };
                lines.push(spine, accounts, made, placement, (amounts, beside));
            }
        }
        let by_status: Box<dyn Iterator<Item = SessionId>> = match only {
            None => Box::new(self.sessions_by_status()),
            Some(sessions) => Box::new(self.sessions_by_status_of(sessions)),
        };
        for session in by_status {
            let Some(figure) = self.status_cost(session) else {
                continue;
            };
            let amounts = Amounts {
                money: u128::from(figure.money.micros()),
                ..Amounts::default()
            };
            let placements = placements(session);
            let (Some(agent), Some(placement)) = (
                spine.counts_under(figure.agent, session),
                in_force(&placements, figure.point),
            ) else {
                lines.waiting.add(&amounts);
                continue;
            };
            let made = Made {
                session,
                agent,
                model: figure.model.cloned(),
                day: self.zone().day(figure.point.0),
                last_at: figure.point.0,
            };
            lines.push(
                spine,
                accounts,
                made,
                placement,
                (amounts, Beside::default()),
            );
        }
        lines
    }

    /// What every request of a session consumed, whether or not the session counts yet; for a
    /// session with no requests of its own, the harness's figure of the latest reading of its
    /// status that states one, with no request ([`super::status`]).
    pub fn session_amounts(&self, session: SessionId) -> Amounts {
        let mut amounts = Amounts::default();
        if let Some(figure) = self.status_cost(session) {
            amounts.money = u128::from(figure.money.micros());
            return amounts;
        }
        for sums in self
            .chain(session)
            .into_iter()
            .flat_map(|chain| chain.parts.values())
        {
            amounts.add(&sums.amounts);
        }
        amounts
    }

    /// What the requests of one turn consumed.
    pub fn turn_amounts(&self, session: SessionId, turn: TurnId) -> Amounts {
        let mut amounts = Amounts::default();
        for request in self
            .chain(session)
            .into_iter()
            .flat_map(|chain| chain.requests.values())
            .filter(|request| request.turn == Some(turn))
        {
            amounts.add(&Amounts::of(&request.cost, &request.tokens, request.cold));
        }
        amounts
    }

    /// The lines of one session under the placements that it ran with, each from its point: of
    /// its parts where it ran with one, and of its requests one by one, each under the placement
    /// in force at its point ([`in_force`]), where it ran with more than one. Beside them, what
    /// waits: the requests whose agent does not count yet, and every request of a session that
    /// ran with no placement. No request is left out of both.
    fn split(
        &self,
        spine: &Spine<'_>,
        session: SessionId,
        placements: &[(Option<Point>, Placement)],
    ) -> (BTreeMap<LineKey, Group>, Amounts) {
        let mut groups = BTreeMap::new();
        let mut waiting = Amounts::default();
        let Some(chain) = self.chain(session) else {
            return (groups, waiting);
        };
        let texts: Vec<(Option<Point>, String)> = placements
            .iter()
            .map(|(from, placement)| (*from, text_of(placement)))
            .collect();
        if let [(_, text)] = texts.as_slice() {
            for (part, sums) in &chain.parts {
                let Some(agent) = spine.counts_under(part.0, session) else {
                    waiting.add(&sums.amounts);
                    continue;
                };
                let group = (
                    sums.amounts.clone(),
                    sums.beside.clone(),
                    sums.last_at.unwrap_or(Timestamp::MIN),
                );
                add_to(
                    &mut groups,
                    (agent, part.1, part.2.clone(), text.clone()),
                    &group,
                );
            }
            return (groups, waiting);
        }
        for (point, request) in &chain.requests {
            let amounts = Amounts::of(&request.cost, &request.tokens, request.cold);
            let (Some(text), Some(agent)) = (
                in_force(&texts, *point),
                spine.counts_under(request.agent, session),
            ) else {
                waiting.add(&amounts);
                continue;
            };
            let group = (
                amounts,
                Beside::of(&request.cost, self.figure(point.1)),
                point.0,
            );
            let model = request
                .model
                .as_ref()
                .map(|model| model.as_str().to_owned());
            add_to(
                &mut groups,
                (agent, request.day, model, text.clone()),
                &group,
            );
        }
        (groups, waiting)
    }
}

#[cfg(test)]
mod tests {
    use hive_api::contract::cost::{CostAmounts, CostBy, CostLine, table};
    use hive_api::contract::query::CostQuery;
    use hive_api::contract::views::CostSum;
    use hive_core::account::{AccountFields, AccountKind};
    use hive_core::id::{AccountFingerprint, AccountId, WorkspaceId};
    use hive_core::placement::{Reason, TierSource};
    use hive_core::spine::Hosting;
    use hive_core::strategy::config;
    use proptest::prelude::*;
    use uuid::Uuid;

    use super::super::sample::*;
    use super::*;
    use crate::projections::tree::Tree;

    /// The tree and the cost of a log.
    fn both(texts: &[String]) -> (Tree, Cost) {
        (projected(Tree::default(), texts), cost(texts))
    }

    /// One run with one agent in one session of its own.
    fn one_session(log: &mut Log, place: Place) {
        log.run(0, 1);
        log.agent(0, (1, 1), None, Some("builder"), Hosting::OwnSession);
        log.session(1, place);
    }

    /// The fingerprint of the tests.
    fn fingerprint(text: &str) -> AccountFingerprint {
        AccountFingerprint::try_from(text.to_owned()).expect("a fingerprint")
    }

    /// A placement as a session's start observes it, with an effort and an account.
    fn observed(log: &Log, effort: Option<&str>, account: Option<AccountRef>) -> Placement {
        Placement::new(PlacementFields::Observed {
            harness: log.harness().clone(),
            node: log.node(),
            workspace: WorkspaceId::new(time(0), random(8, 1)),
            model: None,
            effort: effort.map(dial),
            account,
        })
        .expect("a placement")
    }

    #[test]
    fn a_request_whose_run_has_not_started_waits_and_is_counted_once_it_starts() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        log.agent(0, (1, 1), None, None, Hosting::OwnSession);
        log.session(1, place);
        // Each request: 10 tokens of input at 3 micro-dollars and 10 of output at 15.
        log.request(2, place, "model-a", tokens(10, 10, 0, &[]), None);
        log.request(3, place, "model-a", tokens(10, 10, 0, &[]), None);
        let (tree, cost) = both(&log.texts);
        let before = cost.lines(&Spine::of(&tree), &[]);
        assert!(
            before.lines.is_empty(),
            "no line while the run has not started"
        );
        assert_eq!(
            (before.waiting.requests, before.waiting.money()),
            (2, Ok(money(360)))
        );
        assert_eq!(cost.session_amounts(place.session), before.waiting);
        // The start of the run comes, after the requests.
        log.run(0, 1);
        let (tree, cost) = both(&log.texts);
        let after = cost.lines(&Spine::of(&tree), &[]);
        assert_eq!(after.waiting, Amounts::default());
        assert_eq!(after.lines.len(), 1);
        let line = &after.lines[0];
        assert_eq!(
            line.amounts, before.waiting,
            "the same amounts, counted now"
        );
        assert_eq!(
            (line.run, line.agent, line.session, line.project),
            (place.run, place.agent, place.session, log.project())
        );
        assert_eq!(
            (line.last_at, line.day),
            (time(3), cost.zone().day(time(3)))
        );
        assert_eq!(
            (line.tier, line.role.clone(), line.account.clone()),
            (None, None, None)
        );
    }

    #[test]
    fn a_session_that_changed_its_placement_makes_a_line_of_each() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        one_session(&mut log, place);
        let written = || tokens(10, 10, 0, &[(FIVE_MINUTES, 100)]);
        log.request(10, place, "model-a", written(), None);
        let decided = log.request(20, place, "model-a", written(), None);
        log.request(30, place, "model-a", written(), None);
        let (tree, cost) = both(&log.texts);
        let spine = Spine::of(&tree);
        let first = spine.placements(place.session);
        assert_eq!(
            first.len(),
            1,
            "the tree of B07 gives the placement observed at the start"
        );
        // An enforced decision moves the session to a chosen placement from its second request.
        let chosen = Placement::new(PlacementFields::Chosen {
            harness: log.harness().clone(),
            node: log.node(),
            workspace: WorkspaceId::new(time(0), random(8, 1)),
            tier: Tier::Deep,
            model: dial("model-a"),
            effort: Some(dial("high")),
            account: None,
            reason: Reason {
                harness: None,
                tier: TierSource::Default {},
                downgraded_from: None,
                account: None,
                node: None,
                workspace: None,
            },
        })
        .expect("a placement");
        let mut changed = first.clone();
        changed.push((Some((time(20), decided)), chosen));
        let lines = cost.lines_with(&spine, &[], |_| changed.clone());
        assert_eq!(lines.lines.len(), 2, "a line of each placement");
        let (before, after) = (&lines.lines[0], &lines.lines[1]);
        let tiers = [before.tier, after.tier];
        assert!(tiers.contains(&None) && tiers.contains(&Some(Tier::Deep)));
        let of = |tier: Option<Tier>| {
            lines
                .lines
                .iter()
                .find(|line| line.tier == tier)
                .expect("a line of the tier")
        };
        assert_eq!(of(None).amounts.requests, 1);
        assert_eq!(of(Some(Tier::Deep)).amounts.requests, 2);
        assert_eq!(of(Some(Tier::Deep)).effort, Some(dial("high")));
        assert_eq!(
            (of(None).last_at, of(Some(Tier::Deep)).last_at),
            (time(10), time(30))
        );
        // The first request was the cold start, and the sum is the session's.
        assert_eq!(
            (
                of(None).amounts.cold_starts,
                of(Some(Tier::Deep)).amounts.cold_starts
            ),
            (1, 0)
        );
        let mut sum = Amounts::default();
        for line in &lines.lines {
            sum.add(&line.amounts);
        }
        assert_eq!(sum, cost.session_amounts(place.session));
        // With the one placement of the tree, one line.
        assert_eq!(cost.lines(&spine, &[]).lines.len(), 1);
    }

    #[test]
    fn a_hosted_agent_counts_its_requests_under_itself_once_its_run_started() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        one_session(&mut log, place);
        log.request(10, place.turn(1), "model-a", tokens(1, 0, 0, &[]), None);
        log.request(11, place.hosted(2), "model-a", tokens(2, 0, 0, &[]), None);
        log.request(12, place.hosted(2), "model-a", tokens(4, 0, 0, &[]), None);
        // Before the start of the hosted agent, every request counts under the session's agent.
        let (tree, cost) = both(&log.texts);
        let lines = cost.lines(&Spine::of(&tree), &[]);
        let under: Vec<(AgentId, u64)> = lines
            .lines
            .iter()
            .map(|line| (line.agent, line.amounts.requests))
            .collect();
        assert_eq!(under, [(place.agent, 3)]);
        // The hosted agent starts in the run: its requests count under it.
        log.agent(5, (1, 2), Some(1), Some("reviewer"), Hosting::InSession);
        let (tree, cost) = both(&log.texts);
        let lines = cost.lines(&Spine::of(&tree), &[]);
        let mut under: Vec<(AgentId, u128, Option<String>)> = lines
            .lines
            .iter()
            .map(|line| {
                let role = line.role.as_ref().map(|role| role.as_str().to_owned());
                (line.agent, line.amounts.money, role)
            })
            .collect();
        under.sort();
        let mut expected = vec![
            (place.agent, 3, Some("builder".to_owned())),
            (agent_id(2), 18, Some("reviewer".to_owned())),
        ];
        expected.sort();
        assert_eq!(under, expected);
        assert!(lines.lines.iter().all(|line| line.session == place.session));
        // A turn is read from the requests of the session that name it.
        assert_eq!(cost.turn_amounts(place.session, turn_id(1)).money, 3);
    }

    /// What a group of requests consumed, as the API writes it.
    fn api_amounts(amounts: &Amounts) -> CostAmounts {
        CostAmounts {
            cost: CostSum {
                money: amounts.money().expect("an amount"),
                unpriced: Amounts::count(amounts.unpriced).expect("a count"),
            },
            requests: Amounts::count(amounts.requests).expect("a count"),
            tokens: amounts.tokens.counts().expect("a count of tokens"),
            cold_starts: Amounts::count(amounts.cold_starts).expect("a count"),
            cold_start_cost: CostSum {
                money: amounts.cold_money().expect("an amount"),
                unpriced: Amounts::count(amounts.cold_unpriced).expect("a count"),
            },
        }
    }

    /// A line as the API's `CostLine`, as the server maps it.
    fn api_line(line: &Line) -> CostLine {
        CostLine {
            project: line.project,
            run: line.run,
            agent: line.agent,
            session: line.session,
            tier: line.tier,
            role: line.role.clone(),
            account: line.account.clone(),
            node: line.node,
            harness: line.harness.clone(),
            model: line.model.clone(),
            day: line.day.to_string().parse().expect("a day of the API"),
            last_at: line.last_at,
            amounts: api_amounts(&line.amounts),
        }
    }

    #[test]
    fn a_request_this_build_cannot_read_is_in_the_lines_the_run_the_day_and_what_waits() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        one_session(&mut log, place);
        // A session whose start has not come: its requests wait.
        let waits = Place::of(1, 1, 2);
        // Each request read: 10 tokens of input at 3 micro-dollars and 10 of output at 15.
        let plain = || tokens(10, 10, 0, &[]);
        log.request(10, place, "model-a", plain(), None);
        log.request(20, place, "model-a", plain(), None);
        log.request(30, waits, "model-a", plain(), None);
        log.request(40, waits, "model-a", plain(), None);
        let mut texts = log.texts.clone();
        for at in [texts.len() - 3, texts.len() - 1] {
            texts[at] = later_version(&texts[at]);
        }
        let (tree, cost) = both(&texts);
        let spine = Spine::of(&tree);
        let account = AccountRef::Listed {
            account: AccountId::new(time(0), random(11, 1)),
        };
        let ran = vec![(None, observed(&log, None, Some(account.clone())))];
        let lines = cost.lines_with(&spine, &[], |_| ran.clone());
        let mut models: Vec<(Option<String>, u64, u64, u128)> = lines
            .lines
            .iter()
            .map(|line| {
                let model = line.model.as_ref().map(|model| model.as_str().to_owned());
                let amounts = &line.amounts;
                (model, amounts.requests, amounts.unpriced, amounts.money)
            })
            .collect();
        models.sort();
        assert_eq!(
            models,
            [(None, 1, 1, 0), (Some("model-a".to_owned()), 1, 0, 180)],
            "the request that this build does not read is a line of no model and of unknown cost"
        );
        assert_eq!(
            (
                lines.waiting.requests,
                lines.waiting.unpriced,
                lines.waiting.money
            ),
            (2, 1, 180),
            "what waits counts it"
        );
        let mapped: Vec<CostLine> = lines.lines.iter().map(api_line).collect();
        let sum = |by: Vec<CostBy>, day: Option<&str>| {
            let day: Option<hive_api::contract::query::Day> =
                day.map(|day| day.parse().expect("a day"));
            let query = CostQuery {
                project: None,
                run: None,
                by,
                from: day.clone(),
                to: day,
            };
            let (rows, total) = table(&mapped, &query, None).expect("the sums lie within bounds");
            let rows: Vec<(u64, u64, u64)> = rows
                .iter()
                .map(|row| {
                    let amounts = &row.amounts;
                    (
                        amounts.requests.get(),
                        amounts.cost.unpriced.get(),
                        amounts.cost.money.micros(),
                    )
                })
                .collect();
            (rows, total.requests.get(), total.cost.unpriced.get())
        };
        assert_eq!(
            sum(vec![CostBy::Run], None),
            (vec![(2, 1, 180)], 2, 1),
            "the run counts it"
        );
        let today = cost.zone().day(time(20)).to_string();
        assert_eq!(
            sum(vec![CostBy::Account], Some(&today)),
            (vec![(2, 1, 180)], 2, 1),
            "the figure of the account for today counts it"
        );
        let mut counted = lines.waiting.clone();
        for line in &lines.lines {
            counted.add(&line.amounts);
        }
        let mut held = cost.session_amounts(place.session);
        held.add(&cost.session_amounts(waits.session));
        assert_eq!(counted, held);
    }

    /// What the lines and what waits hold together.
    fn counted(lines: &Lines) -> Amounts {
        let mut counted = lines.waiting.clone();
        for line in &lines.lines {
            counted.add(&line.amounts);
        }
        counted
    }

    #[test]
    fn a_request_before_the_first_placement_counts_under_it() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        one_session(&mut log, place);
        log.request(10, place, "model-a", tokens(10, 10, 0, &[]), None);
        let later = log.request(20, place, "model-a", tokens(10, 10, 0, &[]), None);
        log.request(30, place, "model-a", tokens(10, 10, 0, &[]), None);
        let (tree, cost) = both(&log.texts);
        let spine = Spine::of(&tree);
        // The placements start at 15 and at 20 seconds, the first after the first request, as a
        // skew between the clocks of two sources may stamp them.
        let ran = vec![
            (Some((time(15), later)), observed(&log, Some("low"), None)),
            (Some((time(20), later)), observed(&log, Some("high"), None)),
        ];
        let lines = cost.lines_with(&spine, &[], |_| ran.clone());
        let by_effort: Vec<(Option<String>, u64)> = lines
            .lines
            .iter()
            .map(|line| {
                let effort = line
                    .effort
                    .as_ref()
                    .map(|effort| effort.as_str().to_owned());
                (effort, line.amounts.requests)
            })
            .collect();
        assert_eq!(
            by_effort,
            [(Some("high".to_owned()), 2), (Some("low".to_owned()), 1)],
            "the request at 10 seconds counts under the first placement: in_force in crates/hive-store/src/projections/cost/lines.rs"
        );
        assert_eq!(lines.waiting, Amounts::default());
        assert_eq!(counted(&lines), cost.session_amounts(place.session));
        assert_eq!(counted(&lines).money, 540);
    }

    proptest! {
        #![proptest_config(config())]

        /// Any list of placements, from any points, and any requests of a session, of three
        /// models, by the session's agent or by an agent hosted in it whose start has not come,
        /// read or not by this build, in a session whose start has come or not: the requests of
        /// the lines and of what waits add up to the requests that the session holds, and so do
        /// their money, their tokens and their cold starts.
        #[test]
        fn the_lines_and_what_waits_add_up_to_the_requests_of_the_session(
            from in proptest::collection::vec((proptest::option::of(0_u64..60), 0_usize..3), 0..4),
            requests in proptest::collection::vec(
                (0_u64..60, 0_usize..3, any::<bool>(), any::<bool>(), any::<bool>()),
                0..12,
            ),
            started in any::<bool>(),
        ) {
            let mut log = Log::new();
            let place = Place::of(1, 1, 1);
            if started {
                one_session(&mut log, place);
            } else {
                log.run(0, 1);
                log.agent(0, (1, 1), None, None, Hosting::OwnSession);
            }
            for (second, model, hosted, written, unread) in &requests {
                let by = if *hosted { place.hosted(2) } else { place };
                let writes: &[(u64, u64)] = if *written { &[(FIVE_MINUTES, 50)] } else { &[] };
                let model = ["model-a", "model-b", "model-x"][*model];
                log.request(*second, by, model, tokens(10, 10, 0, writes), None);
                if *unread {
                    let last = log.texts.len() - 1;
                    log.texts[last] = later_version(&log.texts[last]);
                }
            }
            let (tree, cost) = both(&log.texts);
            let spine = Spine::of(&tree);
            let efforts = ["low", "high", "max"];
            let mut ran: Vec<(Option<Point>, Placement)> = from
                .iter()
                .zip(1_u128..)
                .map(|((second, effort), number)| {
                    let point = second.map(|second| (time(second), Uuid::from_u128(number)));
                    (point, observed(&log, Some(efforts[*effort]), None))
                })
                .collect();
            ran.sort_by_key(|(point, _)| *point);
            let lines = cost.lines_with(&spine, &[], |_| ran.clone());
            let held = cost.session_amounts(place.session);
            prop_assert_eq!(&counted(&lines), &held);
            prop_assert_eq!(held.requests, u64::try_from(requests.len()).expect("a count"));
        }
    }

    #[test]
    fn a_fingerprint_of_a_listed_account_is_that_account() {
        let known = fingerprint("0123456789abcdef");
        let other = fingerprint("fedcba9876543210");
        let id = AccountId::new(time(0), random(11, 1));
        let account = Account::new(AccountFields {
            id,
            name: "personal".parse().expect("a name"),
            provider: "provider-a".parse().expect("a name"),
            kind: AccountKind::Subscription,
            fingerprint: Some(known.clone()),
            tags: Vec::new(),
        })
        .expect("an account");
        let accounts = [account];
        let by = |fingerprint: &AccountFingerprint| AccountRef::Fingerprint {
            fingerprint: fingerprint.clone(),
        };
        let listed_one = AccountRef::Listed { account: id };
        assert_eq!(listed(&accounts, &by(&known)), listed_one);
        assert_eq!(listed(&accounts, &by(&other)), by(&other));
        assert_eq!(listed(&accounts, &listed_one), listed_one);
        assert_eq!(listed(&[], &by(&known)), by(&known));
        // A line names the account of its placement as listed.
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        one_session(&mut log, place);
        log.request(10, place, "model-a", tokens(1, 0, 0, &[]), None);
        let (tree, cost) = both(&log.texts);
        let spine = Spine::of(&tree);
        let ran = vec![(None, observed(&log, Some("low"), Some(by(&known))))];
        let accounts_of = |accounts: &[Account]| -> Vec<(Option<AccountRef>, Option<DialSetting>)> {
            cost.lines_with(&spine, accounts, |_| ran.clone())
                .lines
                .into_iter()
                .map(|line| (line.account, line.effort))
                .collect()
        };
        assert_eq!(
            accounts_of(&accounts),
            [(Some(listed_one), Some(dial("low")))]
        );
        assert_eq!(accounts_of(&[]), [(Some(by(&known)), Some(dial("low")))]);
    }

    proptest! {
        #![proptest_config(config())]

        /// Any requests and readings of the status over three groups of runs: runs 1, 2 and 3,
        /// each with an agent in a session of its own and maybe a worker hosted in that session,
        /// some of whose runs have not started, and a worker of agent 1 in a run 4 of its own,
        /// hosted in session 1, which joins run 4 to the group of run 1. The requests are by an
        /// agent, by a worker, or by an agent hosted in a session whose start has not come. Asked
        /// for the runs and the sessions of any of those groups, with a run that the tree does
        /// not hold, the spine of those runs alone (`Spine::of_runs`) holds their sessions and
        /// their agents that count and no other, and the lines of those sessions read over it
        /// (`Cost::lines_of`) are those that the lines of the whole tree give of them, in their
        /// order, and with what of them waits they add up to all that those sessions hold, as a
        /// step of the fold reads the groups that it folds.
        #[test]
        fn the_lines_of_the_sessions_of_groups_read_alone_are_those_of_the_whole_tree(
            requests in proptest::collection::vec((0_u64..60, 1_u16..4, 0_u8..4), 0..20),
            readings in proptest::collection::vec((0_u64..60, 1_u16..4, 1_u64..500), 0..6),
            started in proptest::collection::vec(any::<bool>(), 4),
            workers in proptest::collection::vec(any::<bool>(), 4),
        ) {
            let mut log = Log::new();
            let place = |run: u16| Place::of(run, run, run);
            for (run, started) in (1_u16..4).zip(&started) {
                if *started {
                    log.run(0, run);
                }
                log.agent(0, (run, run), None, None, Hosting::OwnSession);
                log.session(1, place(run));
                if workers[usize::from(run)] {
                    log.agent(2, (run, 20 + run), Some(run), None, Hosting::InSession);
                }
            }
            // A worker of agent 1 in a run of its own, hosted in session 1.
            if started[3] {
                log.run(0, 4);
            }
            if workers[0] {
                log.agent(2, (4, 40), Some(1), None, Hosting::InSession);
            }
            for (second, run, by) in &requests {
                let at = match by {
                    0 => place(*run),
                    1 => place(*run).hosted(20 + run),
                    2 => place(*run).hosted(10 + run),
                    _ if *run == 1 => place(1).hosted(40),
                    _ => place(*run),
                };
                log.request(*second, at, "model-a", tokens(10, 10, 0, &[]), None);
            }
            for (second, run, micros) in &readings {
                let read = hive_core::event::session::StatusRead {
                    harness_cost: Some(money(*micros)),
                    ..super::super::status::tests::nothing()
                };
                super::super::status::tests::status(&mut log, *second, place(*run), read);
            }
            let (tree, cost) = both(&log.texts);
            let whole = Spine::of(&tree);
            let all = cost.lines(&whole, &[]);
            // Each group: its runs and its sessions.
            let groups: [(&[u16], &[u16]); 3] = [(&[1, 4], &[1]), (&[2], &[2]), (&[3], &[3])];
            for mask in 1_u8..8 {
                let mut runs: BTreeSet<RunId> = [run_id(99)].into();
                let mut sessions = BTreeSet::new();
                for (index, (of_runs, of_sessions)) in groups.iter().enumerate() {
                    if mask & (1 << index) != 0 {
                        runs.extend(of_runs.iter().map(|run| run_id(*run)));
                        sessions.extend(of_sessions.iter().map(|session| session_id(*session)));
                    }
                }
                let spine = Spine::of_runs(&tree, &runs);
                // The spine is narrowed: a session or an agent that counts in the whole tree
                // counts in it where its run is asked for, and not otherwise.
                for (session, counted) in whole.counted() {
                    let asked = runs.contains(&counted.run.id);
                    prop_assert_eq!(spine.session(*session).is_some(), asked, "mask {}", mask);
                }
                prop_assert!(
                    spine.counted().all(|(_, counted)| runs.contains(&counted.run.id)),
                    "mask {}", mask
                );
                for agent in [1, 2, 3, 11, 12, 13, 21, 22, 23, 40] {
                    let asked = whole
                        .agent(agent_id(agent))
                        .is_some_and(|(_, run)| runs.contains(&run.id));
                    prop_assert_eq!(spine.agent(agent_id(agent)).is_some(), asked, "mask {}", mask);
                }
                let alone = cost.lines_of(&spine, &[], &sessions);
                let of_whole: Vec<&Line> = (all.lines.iter())
                    .filter(|line| sessions.contains(&line.session))
                    .collect();
                prop_assert_eq!(alone.lines.iter().collect::<Vec<_>>(), of_whole, "mask {}", mask);
                // With the lines those of the whole tree, what waits is what else the sessions
                // asked for hold, every amount and not their money alone, and nothing of a
                // session not asked for.
                let mut held = Amounts::default();
                for session in &sessions {
                    held.add(&cost.session_amounts(*session));
                }
                prop_assert_eq!(counted(&alone), held, "mask {}", mask);
            }
        }
    }
}
