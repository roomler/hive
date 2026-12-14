//! The fourth line of the checklist: the numbers of the sample cards of the cockpit page, printed
//! for a reviewer who holds each to a hand calculation. Beside it, the measures of the cost page
//! held to the `ep-7` sample.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use hive_core::cost::{CostError, Money};
use hive_core::id::{AgentId, SessionId};
use hive_core::time::{Duration, Timestamp};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::amounts::Amounts;
use hive_store::projections::cost::lines::Line;
use hive_store::projections::cost::measures::{
    coordinator_share, effort_mix, generations, hit_ratio, per_million, tier_mix,
};
use hive_store::projections::cost::spine::Spine;
use hive_store::projections::tree::Tree;
use hive_testkit::golden::format::GoldenLog;
use serde_json::Value;
use uuid::Uuid;

use super::world::{self, Projected, World};

/// The golden log of a name.
fn named(name: &str) -> GoldenLog {
    let folder = world::folders()
        .into_iter()
        .find(|folder| folder.file_name().is_some_and(|file| file == name))
        .unwrap_or_else(|| panic!("the kit holds the golden log {name}"));
    GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"))
}

/// Micro-dollars as dollars, to the micro-dollar.
fn dollars(micros: u128) -> String {
    format!("${}.{:06}", micros / 1_000_000, micros % 1_000_000)
}

/// A cost that may be unknown.
fn money(cost: &Result<Money, CostError>) -> String {
    cost.as_ref().map_or_else(
        |why| format!("unknown ({why:?})"),
        |money| dollars(u128::from(money.micros())),
    )
}

/// A duration in seconds, to the millisecond.
fn seconds(duration: Duration) -> String {
    let millis = duration.as_millis();
    format!("{}.{:03} s", millis / 1_000, millis % 1_000)
}

/// Parts per million as a percentage, to the ten-thousandth.
fn percent(parts: Option<u32>) -> String {
    parts.map_or_else(
        || "none".to_owned(),
        |parts| format!("{}.{:04} %", parts / 10_000, parts % 10_000),
    )
}

/// The positions of the events of a log, from 1, by their ids.
fn positions(log: &GoldenLog) -> BTreeMap<Uuid, usize> {
    log.texts
        .iter()
        .enumerate()
        .map(|(place, text)| {
            let value: Value = serde_json::from_str(text).expect("a stored text is JSON");
            let id = value["id"]
                .as_str()
                .and_then(|id| id.parse().ok())
                .expect("an event states its id");
            (id, place + 1)
        })
        .collect()
}

/// Positions as runs of consecutive numbers: `3-5, 9`.
fn spans(mut numbers: Vec<usize>) -> String {
    numbers.sort_unstable();
    let mut text = String::new();
    let mut place = 0;
    while place < numbers.len() {
        let first = numbers[place];
        let mut last = first;
        while place + 1 < numbers.len() && numbers[place + 1] == last + 1 {
            place += 1;
            last = numbers[place];
        }
        if !text.is_empty() {
            text.push_str(", ");
        }
        if first == last {
            let _ = write!(text, "{first}");
        } else {
            let _ = write!(text, "{first}-{last}");
        }
        place += 1;
    }
    if text.is_empty() {
        "no event".to_owned()
    } else {
        format!("events {text}")
    }
}

/// The amounts of a group of lines.
fn summed<'l>(lines: impl IntoIterator<Item = &'l Line>) -> Amounts {
    let mut sum = Amounts::default();
    for line in lines {
        sum.add(&line.amounts);
    }
    sum
}

/// The amounts of a card, in one line.
fn amounts(amounts: &Amounts) -> String {
    let tokens = &amounts.tokens;
    let written: u128 = tokens.cache_write.values().sum();
    format!(
        "{} over {} requests, {} unpriced; tokens {} in, {} out, {} read, {} written; \
         {} cold starts, {} and {} unpriced; cache hit {}",
        dollars(amounts.money),
        amounts.requests,
        amounts.unpriced,
        tokens.input,
        tokens.output,
        tokens.cache_read,
        written,
        amounts.cold_starts,
        dollars(amounts.cold_money),
        amounts.cold_unpriced,
        percent(hit_ratio(tokens)),
    )
}

/// The positions of the requests that make up a line.
fn of_line(
    projected: &Projected,
    spine: &Spine<'_>,
    at: &BTreeMap<Uuid, usize>,
    line: &Line,
) -> String {
    let Some(chain) = projected.cost.chain(line.session) else {
        return spans(Vec::new());
    };
    let found = chain
        .requests
        .iter()
        .filter(|(_, request)| {
            request.model == line.model
                && request.day == line.day
                && spine.counts_under(request.agent, line.session) == Some(line.agent)
        })
        .filter_map(|(point, _)| at.get(&point.1).copied())
        .collect();
    spans(found)
}

/// The positions of the requests of a session.
fn of_session(projected: &Projected, at: &BTreeMap<Uuid, usize>, session: SessionId) -> String {
    let found = projected
        .cost
        .chain(session)
        .map(|chain| {
            chain
                .requests
                .keys()
                .filter_map(|point| at.get(&point.1).copied())
                .collect()
        })
        .unwrap_or_default();
    spans(found)
}

/// The numbers of the cards of one log at its last checkpoint.
fn cards(name: &str) -> String {
    let log = named(name);
    let end = log.views.checkpoints.last().expect("a last checkpoint");
    let world = World::of(&log, end);
    let projected = world::projected(&log, end.after, &world);
    let spine = Spine::of(&projected.tree);
    let lines = projected.cost.lines(&spine, &world.accounts);
    let at = positions(&log);
    let now = end.at;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "== {name}, after {} events, at {now}, days in {}",
        end.after,
        world.zone.name()
    );
    let _ = writeln!(out, "waiting: {}", amounts(&lines.waiting));
    for run in spine.runs() {
        let of_run: Vec<&Line> = lines
            .lines
            .iter()
            .filter(|line| line.run == run.id)
            .collect();
        let _ = writeln!(
            out,
            "run {} ({}): {}",
            run.name,
            run.id,
            amounts(&summed(of_run.iter().copied()))
        );
        if let Some(time) = projected.time.run(&spine, run.id, now) {
            let _ = writeln!(
                out,
                "  duration {}, agent time {}",
                seconds(time.duration),
                seconds(time.agent_time)
            );
        }
        let owned: Vec<Line> = of_run.iter().map(|line| (*line).clone()).collect();
        let _ = writeln!(
            out,
            "  coordinator's share {}",
            percent(coordinator_share(&owned, &spine, run.id))
        );
        for (tier, sum) in tier_mix(&owned) {
            let _ = writeln!(out, "  tier {tier:?}: {}", amounts(&sum));
        }
        for (effort, sum) in effort_mix(&owned) {
            let _ = writeln!(out, "  effort {effort:?}: {}", amounts(&sum));
        }
        let generations = generations(&spine, run.id);
        for agent in spine.agents_of(run.id) {
            agent_card(&mut out, &projected, &spine, &at, agent.id, now);
            let _ = writeln!(
                out,
                "    {} generations",
                generations.get(&agent.id).copied().unwrap_or(0)
            );
            for line in owned.iter().filter(|line| line.agent == agent.id) {
                let _ = writeln!(
                    out,
                    "    line {} {} {} tier {:?} effort {:?} account {:?}: {} from {}",
                    line.session,
                    line.day,
                    line.model.as_ref().map_or("unread", |model| model.as_str()),
                    line.tier,
                    line.effort.as_ref().map(|effort| effort.as_str()),
                    line.account,
                    amounts(&line.amounts),
                    of_line(&projected, &spine, &at, line)
                );
            }
        }
    }
    for account in projected.limits.accounts(&world.accounts) {
        for state in projected.limits.of(&account, &world.accounts, now) {
            let read = projected
                .limits
                .readings(&account, &world.accounts, &state.limit.window)
                .last()
                .and_then(|(point, _)| at.get(&point.1).copied());
            let _ = writeln!(
                out,
                "account {account:?} window {:?}: {} used now, read at {}, resets {:?}, burn {} an hour, used up at {:?}, from {}",
                state.limit.window,
                percent(Some(state.used_now.parts())),
                state.read_at,
                state.limit.resets_at,
                percent(state.burn_per_hour.map(|share| share.parts())),
                state.used_up_at,
                spans(read.into_iter().collect())
            );
        }
    }
    out
}

/// The card of one agent: its time, its tools and each of its sessions.
fn agent_card(
    out: &mut String,
    projected: &Projected,
    spine: &Spine<'_>,
    at: &BTreeMap<Uuid, usize>,
    agent: AgentId,
    now: Timestamp,
) {
    let name = spine.agent(agent).map_or_else(
        || agent.to_string(),
        |(agent, _)| agent.name.as_str().to_owned(),
    );
    let _ = writeln!(out, "  agent {name} ({agent})");
    if let Some(split) = projected.time.agent(spine, agent, now) {
        let _ = writeln!(
            out,
            "    total {}, model {}, tools {}, waiting {}",
            seconds(split.total),
            seconds(split.model),
            seconds(split.tools),
            seconds(split.waiting)
        );
    }
    let _ = writeln!(out, "    {} tool calls", projected.time.calls(spine, agent));
    for used in projected.time.uses(spine, agent, now) {
        let _ = writeln!(
            out,
            "    tool {} {:?}: {} calls, {} failures, {}",
            used.tool,
            used.class,
            used.calls,
            used.failures,
            seconds(used.time)
        );
    }
    for session in spine.sessions_of(agent) {
        let _ = writeln!(
            out,
            "    session {} ({})",
            session.id,
            of_session(projected, at, session.id)
        );
        if let Some(cache) = projected.cost.cache(session.id, now) {
            let _ = writeln!(
                out,
                "      cache {}, lifetime {}, cold at {}, {} left, next message on a cold cache {}",
                if cache.warm { "warm" } else { "cold" },
                seconds(cache.lifetime.duration()),
                cache.cold_at,
                seconds(cache.left),
                money(&cache.cold_start)
            );
        }
        if let Some(context) = projected.cost.context(session.id, &World::window) {
            let _ = writeln!(
                out,
                "      context {} of {:?}, {}; peak {:?}, {} compactions",
                context.tokens.get(),
                context.window.map(|window| window.get()),
                percent(context.share.map(|share| share.parts())),
                projected.cost.peak(session.id).map(|peak| peak.get()),
                projected.cost.compactions(session.id)
            );
        }
    }
}

/// Prints, for the end of `export-214`, `ep-7` and `cache`, every number that a card of the
/// cockpit page shows (`docs/concepts/cockpit.md`): the cost, the requests and the tokens of each
/// run, agent and session; the cold starts and what they cost; the cache of each session, warm or
/// cold, the time left and the cost of the next message on a cold cache; the context and its
/// share of the window; the time of each agent, model, tools and waiting; each account's windows;
/// the measures of the cost page; and beside each number, the events it was computed from, by
/// position, so that the reviewer can redo the sum by hand.
#[test]
#[ignore = "prints the numbers of the sample cards for the reviewer of the fourth line of the checklist"]
fn print_the_numbers_of_the_sample_cards() {
    for name in ["export-214", "ep-7", "cache"] {
        println!("{}", cards(name));
    }
}

/// The measures of the cost page on `ep-7`, as its docs page states them: the coordinator, the
/// one root agent of the run, spent 31 % of it in whole percent, 35 sessions ran in it, and the
/// tier mix and the effort mix each hold the whole run.
#[test]
fn the_measures_of_ep_7_are_those_of_its_page() {
    let log = named("ep-7");
    let end = log.views.checkpoints.last().expect("a last checkpoint");
    let world = World::of(&log, end);
    // Only the tree and cost are read, so only they are rebuilt.
    let store = world::store(&log, end.after);
    let tree = world::rebuilt(Tree::default(), &store);
    let cost = world::rebuilt(Cost::new(world.prices.clone(), world.zone.clone()), &store);
    let spine = Spine::of(&tree);
    let lines = cost.lines(&spine, &world.accounts).lines;
    let runs = spine.runs();
    let [run] = runs.as_slice() else {
        panic!("ep-7 is one run");
    };
    let roots: Vec<&str> = spine
        .agents_of(run.id)
        .into_iter()
        .filter(|agent| agent.parent.is_none())
        .map(|agent| agent.name.as_str())
        .collect();
    assert_eq!(roots, ["coordinator"]);
    let whole = summed(&lines);
    let coordinator = summed(lines.iter().filter(|line| {
        spine
            .agent(line.agent)
            .is_some_and(|(agent, _)| agent.parent.is_none())
    }));
    assert_eq!(
        (dollars(coordinator.money), dollars(whole.money)),
        ("$70.420000".to_owned(), "$228.990196".to_owned())
    );
    let share = coordinator_share(&lines, &spine, run.id).expect("the run spent money");
    assert_eq!(Some(share), per_million(coordinator.money, whole.money));
    assert_eq!((share + 5_000) / 10_000, 31, "the coordinator's share");
    let generations = generations(&spine, run.id);
    assert_eq!(generations.values().sum::<u32>(), 35);
    assert_eq!(generations.get(&spine.agents_of(run.id)[0].id), Some(&1));
    let tiers = tier_mix(&lines);
    assert_eq!(
        tiers.iter().map(|(_, sum)| sum.requests).sum::<u64>(),
        3_049
    );
    assert_eq!(
        tiers.iter().map(|(_, sum)| sum.money).sum::<u128>(),
        whole.money
    );
    let efforts = effort_mix(&lines);
    assert_eq!(efforts.values().map(|sum| sum.requests).sum::<u64>(), 3_049);
    assert_eq!(
        efforts.values().map(|sum| sum.money).sum::<u128>(),
        whole.money
    );
}
