//! The rows of the cockpit's first screen (`docs/concepts/cockpit.md`, the terminal layout), made
//! from the views of the seed log through the API of the mock server, and nothing else: the head,
//! the needs-you rows, the runs as trees, the limits and today.
//!
//! What the screen shows and no route gives is left out of a row and named here, as a field that
//! the contract misses or a block that brings it:
//!
//! - the question of a needs-you item and how many it blocks, and the items of a budget and of a
//!   plan: the inbox (B33), budgets (B36) and plans (B45);
//! - the row of the plan in a run's tree: plans (B45);
//! - the progress of a run's tasks, `4/6`: tasks (`RunView::tasks`) are `null` in phase 1;
//! - the tier of a session that the router did not choose: an observed placement has no tier, so
//!   the shares of today by tier are all of no tier in shadow;
//! - the name of a workspace, `w1`: a placement names its workspace by id, and no route gives the
//!   name (B43);
//! - the letter of an account, `A`: the screen shows the account's name in its place;
//! - the day of the week of the head: the API gives the time, and a client writes the day.

#[cfg(test)]
mod tests {
    use serde::de::DeserializeOwned;

    use hive_api::contract::cost::CostTable;
    use hive_api::contract::views::{
        AccountPage, AgentPage, CostSum, NodePage, NodeState, One, RunPage, RunTree, SessionPage,
        SessionState, SessionView,
    };
    use hive_core::account::LimitWindow;
    use hive_core::cost::TokenClass;
    use hive_core::placement::{AccountRef, PlacementFields};
    use hive_core::time::Timestamp;

    use super::super::client;
    use super::super::serve::tests::{Running, start};

    fn get<T: DeserializeOwned>(api: &Running, target: &str) -> T {
        let headers = [
            ("Host", api.address().to_string()),
            ("Authorization", format!("Bearer {}", api.token().as_str())),
        ];
        let answer = client::ask(&api.address().to_string(), "GET", target, &headers, b"")
            .unwrap_or_else(|why| panic!("GET {target} is answered: {why}"));
        serde_json::from_slice(&answer.body).unwrap_or_else(|why| {
            panic!("GET {target} is {} and does not read: {why}", answer.status)
        })
    }

    /// Money as the screen writes it, with the requests that no price covers beside it.
    fn money(sum: &CostSum) -> String {
        let micros = sum.money.micros();
        let dollars = format!("${}.{:02}", micros / 1_000_000, micros % 1_000_000 / 10_000);
        match sum.unpriced.get() {
            0 => dollars,
            n => format!("{dollars} +{n} unpriced"),
        }
    }

    /// Minutes as the screen writes them.
    fn minutes(millis: u64) -> String {
        let minutes = millis / 60_000;
        if minutes >= 60 {
            format!("{}h{:02}m", minutes / 60, minutes % 60)
        } else {
            format!("{minutes}m")
        }
    }

    fn until(from: Timestamp, to: Timestamp) -> String {
        minutes(to.since(from).map(|d| d.as_millis()).unwrap_or(0))
    }

    /// A share of a million as a whole percent.
    fn percent(parts: u32) -> String {
        format!("{}%", parts / 10_000)
    }

    /// The rows of the first screen, made through the API.
    fn rows(api: &Running) -> Vec<String> {
        let mut rows = Vec::new();
        let runs: RunPage = get(api, "/v1/runs");
        let now = runs.at;
        let nodes: NodePage = get(api, "/v1/nodes");
        let accounts: AccountPage = get(api, "/v1/accounts");
        let home = nodes.items.iter().find(|node| node.home);
        let online = nodes
            .items
            .iter()
            .filter(|node| node.state == NodeState::Online)
            .count();
        rows.push(format!(
            "HIVE  {} · {online} nodes online · projects: all  {now}",
            home.and_then(|node| node.name.as_ref())
                .map(|name| name.as_str().to_owned())
                .unwrap_or_default()
        ));
        let agents: AgentPage = get(api, "/v1/agents");
        let agent_name = |id| {
            agents
                .items
                .iter()
                .find(|view| view.agent.id == id)
                .map(|view| view.agent.name.as_str().to_owned())
                .unwrap_or_default()
        };
        let account_name = |reference: &Option<AccountRef>| {
            accounts
                .items
                .iter()
                .find(|view| Some(&view.reference) == reference.as_ref())
                .and_then(|view| view.account.as_ref())
                .map(|account| account.name.as_str().to_owned())
                .unwrap_or_else(|| "-".to_owned())
        };
        let node_name = |id| {
            nodes
                .items
                .iter()
                .find(|view| view.node == id)
                .and_then(|view| view.name.as_ref())
                .map(|name| name.as_str().to_owned())
                .unwrap_or_default()
        };
        let needs: SessionPage = get(api, "/v1/sessions?needs_you=true");
        rows.push(format!("NEEDS YOU ({})", needs.items.len()));
        for session in &needs.items {
            let run: One<hive_api::contract::views::RunView> =
                get(api, &format!("/v1/runs/{}", session.run));
            let state = match session.state {
                SessionState::Waiting => "waiting",
                _ => "idle for you",
            };
            let cold = session
                .cache
                .as_ref()
                .map(|cache| format!("cold in {}", until(now, cache.cold_at)))
                .unwrap_or_default();
            rows.push(format!(
                "{}  {}/{}  {state}  {cold}",
                agent_name(session.session.agent),
                run.item.project_path,
                run.item.run.name.as_str()
            ));
        }
        let active = runs
            .items
            .iter()
            .filter(|run| run.run.end.is_none())
            .count();
        rows.push(format!("RUNS ({active} active)"));
        for run in &runs.items {
            let state = match (&run.run.end, run.needs_you) {
                (Some(end), _) => serde_json::to_value(end.outcome)
                    .ok()
                    .and_then(|value| value.as_str().map(str::to_owned))
                    .unwrap_or_default(),
                (None, 0) => "running".to_owned(),
                (None, _) => "needs you".to_owned(),
            };
            rows.push(format!(
                "{}  {}  {}  {}  {state}",
                run.run.name.as_str(),
                run.project_path,
                minutes(run.duration.as_millis()),
                money(&run.cost)
            ));
            let tree: One<RunTree> = get(api, &format!("/v1/runs/{}/tree", run.run.id));
            for agent in &tree.item.agents {
                let session: Option<&SessionView> = tree
                    .item
                    .sessions
                    .iter()
                    .rfind(|view| view.session.agent == agent.agent.id);
                let Some(session) = session else {
                    continue;
                };
                let (node, account) = match &*session.session.placement {
                    PlacementFields::Observed { node, account, .. }
                    | PlacementFields::Chosen { node, account, .. } => (*node, account.clone()),
                };
                let cache = match &session.cache {
                    Some(cache) if cache.warm => format!("warm {}", until(now, cache.cold_at)),
                    Some(_) => "cold".to_owned(),
                    None => "no cache".to_owned(),
                };
                let context = session
                    .context
                    .as_ref()
                    .and_then(|context| context.share)
                    .map(|share| format!("ctx {}", percent(share.parts())))
                    .unwrap_or_else(|| "ctx -".to_owned());
                let state = serde_json::to_value(session.state)
                    .ok()
                    .and_then(|value| value.as_str().map(str::to_owned))
                    .unwrap_or_default();
                let indent = if agent.agent.parent.is_some() {
                    "  "
                } else {
                    ""
                };
                rows.push(format!(
                    "  {indent}{}  {}  {}  g{}  {}  {cache}  {context}  {state}  {}",
                    agent.agent.name.as_str(),
                    account_name(&account),
                    node_name(node),
                    session.session.generation.get(),
                    minutes(agent.time.total.as_millis()),
                    money(&agent.cost)
                ));
            }
        }
        rows.push("LIMITS".to_owned());
        for account in &accounts.items {
            let reading = |window: fn(&LimitWindow) -> bool| {
                account
                    .limits
                    .iter()
                    .find(|limit| window(&limit.limit.window))
                    .map(|limit| percent(limit.used_now.parts()))
                    .unwrap_or_else(|| "-".to_owned())
            };
            rows.push(format!(
                "{}  5h {}  wk {}",
                account_name(&Some(account.reference.clone())),
                reading(|window| matches!(window, LimitWindow::FiveHour {})),
                reading(|window| matches!(window, LimitWindow::Weekly {}))
            ));
        }
        let today: CostTable = get(
            api,
            &format!(
                "/v1/cost?from={0}&to={0}",
                runs.at.to_string().get(..10).unwrap_or("")
            ),
        );
        let total = &today.total;
        let prompt: u64 = total
            .tokens
            .by_class()
            .filter(|(class, _)| !matches!(class, TokenClass::Output {}))
            .map(|(_, n)| n)
            .sum();
        let read: u64 = total
            .tokens
            .by_class()
            .filter(|(class, _)| matches!(class, TokenClass::CacheRead {}))
            .map(|(_, n)| n)
            .sum();
        rows.push(format!(
            "TODAY  {}  cache hit {}%  cold starts {}  {}",
            money(&total.cost),
            (read * 100).checked_div(prompt).unwrap_or(0),
            total.cold_starts.get(),
            money(&total.cold_start_cost)
        ));
        rows
    }

    #[test]
    fn the_first_screen_is_made_from_the_views_through_the_api() {
        let api = start(false);
        let rows = rows(&api);
        let want = [
            "HIVE  laptop · 2 nodes online · projects: all  2026-12-06T10:00:00.000Z",
            "NEEDS YOU (2)",
            "editor-1  media/ep-7  waiting  cold in 15m",
            "coordinator  media/ep-7  idle for you  cold in 5m",
            "RUNS (1 active)",
            "promo-3  media/clips  12m  $0.00  met",
            "  coordinator  a  laptop  g2  6m  no cache  ctx -  ended  $0.00",
            "trailer-2  media/clips  13m  $0.00 +1 unpriced  met",
            "  cutter  b  spare  g1  10m  no cache  ctx -  ended  $0.00 +1 unpriced",
            "teaser-1  media/clips  18m  $0.00  stopped",
            "ep-7  media  1h00m  $0.51  needs you",
            "  coordinator  a  laptop  g1  58m  warm 5m  ctx 1%  idle  $0.42",
            "    editor-1  a  laptop  g1  48m  warm 15m  ctx 3%  waiting  $0.09",
            "LIMITS",
            "a  5h 46%  wk 70%",
            "b  5h -  wk -",
            "TODAY  $0.51 +1 unpriced  cache hit 0%  cold starts 2  $0.51",
        ];
        assert_eq!(
            rows, want,
            "the rows of the first screen, made through the API of the mock from the seed log, are not those that the views of the seed log hold: read the module doc of mock_api/screen.rs for what each row takes"
        );
    }
}
