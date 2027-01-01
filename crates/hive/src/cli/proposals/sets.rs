//! `hive proposals sets`: what the sessions of each role were given and never used, as the daemon counted it
//! (`GET /v1/proposals/sets`).
//!
//! ```text
//! $ hive proposals sets
//! What each role was given since 2026-12-01 and never used, counted on 2026-12-31. A server counts as used
//! with the first use of one of its tools: which of the others nobody used is not told.
//!
//! The role reviewer
//! of the project
//! | clients/shop
//! 30 sessions say what they were given. Never used:
//! | press
//! is an MCP server with 12 tools. 24 sessions were given it, and 480 requests carried it. Another role ...
//! ```
//!
//! It writes nothing and proposes nothing. The daemon counts when it is asked and lets nobody wait, so the first
//! answer after a while may be that the count is made now.

use hive_api::contract::error::ErrorCode;
use hive_api::contract::proposals::{
    Doubt, DoubtfulUse, HeldBack, RoleSetView, ThingSort, UnusedSets, UnusedThing,
};
use hive_core::cost::Count;
use hive_core::spine::AgentRole;
use hive_tui::actions::rules::Line;

use super::decide::{projects, said};
use super::page::{Projects, day, says, words};
use crate::cli::answer::show::{Fit, Rows};
use crate::cli::answer::terminal::{Own, Terminal as _};
use crate::cli::client::Api;
use crate::cli::code::Code;
use crate::cli::look::{self, Fault, Look};
use crate::cli::steer::rules::laid_out;
use crate::cli::words::Call;

#[cfg(test)]
mod tests;

const SETS: &str = "/v1/proposals/sets";

/// What the command says of a daemon that does not serve the route.
const NOT_YET: &str =
    "This daemon does not count what a role never used: it is older than this command.";

/// What the command says where no count stands yet.
const COUNTING: &str = "What the roles were given is counted now. Ask again in a few seconds.";

/// What the command says where the daemon begins no count.
const NO_COUNT: &str = "Nothing is counted: the daemon ends.";

/// `hive proposals sets`.
pub fn command(call: &mut Call<'_, '_>) -> Code {
    let size = Own.size();
    let fit = Fit::of(Rows::All, size.map(|size| size.columns));
    match look::started(call.home) {
        Ok(client) => tells(call, &client, fit),
        Err(fault) => call.fault(&fault),
    }
}

fn tells(call: &mut Call<'_, '_>, daemon: &dyn Api, fit: Fit) -> Code {
    let look = match Look::open(daemon, None) {
        Ok(look) => look,
        Err(fault) => return call.fault(&fault),
    };
    if let Some(newer) = look.newer() {
        said(call, Code::Done, &newer);
    }
    let read = match look.get::<UnusedSets>("proposals.sets", SETS, &[]) {
        Ok(read) => read,
        Err(Fault::Refused { problem, .. })
            if matches!(problem.error, ErrorCode::NotBuilt | ErrorCode::NotFound) =>
        {
            return said(call, Code::Version, NOT_YET);
        }
        Err(fault) => return call.fault(&fault),
    };
    let sets = read.typed;
    let projects = if sets.roles.is_empty() {
        Projects::default()
    } else {
        projects(&look)
    };
    call.show(&read.raw, |_| laid_out(&page(&sets, &projects), fit))
}

/// Whoever reads no word of a role does not know that it uses all it is given.
const OF_SERVERS: &str = "A server counts as used with the first use of one of its tools: which of the others nobody used is not told.";

/// What the person reads.
fn page(sets: &UnusedSets, projects: &Projects) -> Vec<Line> {
    let Some(count) = &sets.count else {
        return vec![says(if sets.counting { COUNTING } else { NO_COUNT })];
    };
    let (since, at) = (count.since.to_string(), count.at.to_string());
    let (since, at) = (day(&since), day(&at));
    let mut lines = vec![says(if sets.roles.is_empty() {
        format!(
            "Since {since} no role is known to have been given what it never used, counted on {at}. Hive says it of what at least 20 sessions of a role were given. {OF_SERVERS}"
        )
    } else {
        format!(
            "What each role was given since {since} and never used, counted on {at}. {OF_SERVERS}"
        )
    })];
    if sets.counting {
        lines.push(says("A newer count is made now."));
    }
    for one in &sets.roles {
        lines.push(Line::Gap);
        role(one, projects, &mut lines);
    }
    if sets.left_out > Count::ZERO {
        let more = match sets.left_out.get() {
            1 => "1 more role is not shown.".to_owned(),
            many => format!("{many} more roles are not shown."),
        };
        lines.extend([Line::Gap, says(more)]);
    }
    lines
}

fn role(one: &RoleSetView, projects: &Projects, lines: &mut Vec<Line>) {
    match &one.role {
        Some(AgentRole::Role { role }) => lines.push(says(format!("The role {role}"))),
        Some(AgentRole::Reported { name }) => {
            lines.push(says("The workers that the harness calls"));
            lines.push(words(name.as_str()));
        }
        None => lines.push(says("The sessions without a role")),
    }
    lines.push(says("of the project"));
    let path = projects.get(&one.project);
    lines.push(words(path.unwrap_or(&one.project.to_string())));
    let sessions = match one.sessions.get() {
        1 => "1 session says what it was given.".to_owned(),
        many => format!("{many} sessions say what they were given."),
    };
    let all = if one.unused.is_empty() {
        " Nothing is known to be unused."
    } else {
        " Never used:"
    };
    lines.push(says(format!("{sessions}{all}")));
    for thing in &one.unused {
        lines.push(words(&thing.name));
        lines.push(says(what(thing)));
    }
    if one.left_out > Count::ZERO {
        let more = many(one.left_out, "thing", "things");
        lines.push(says(format!("and {more} more.")));
    }
    if one.held.things > Count::ZERO {
        held(&one.held, lines);
    }
}

/// What a thing is and how often it was sent, behind its name.
fn what(one: &UnusedThing) -> String {
    let sort = match one.sort {
        ThingSort::Tool => "is a tool",
        ThingSort::Server => "is an MCP server",
        ThingSort::Skill => "is a skill",
        ThingSort::Other => "is of a sort that is not known here",
    };
    let tools = if one.tools > Count::ZERO {
        format!(" with {}", many(one.tools, "tool", "tools"))
    } else {
        String::new()
    };
    let look = if one.elsewhere {
        "Another role of the project uses it, so look whether this one needs it."
    } else {
        "No other role of the project used it either."
    };
    let sessions = match one.sessions.get() {
        1 => "1 session was given it".to_owned(),
        many => format!("{many} sessions were given it"),
    };
    let requests = many(one.requests, "request", "requests");
    format!("{sort}{tools}. {sessions}, and {requests} carried it. {look}")
}

/// What is not told, and the uses for which it is not.
fn held(held: &HeldBack, lines: &mut Vec<Line>) {
    let things = many(held.things, "more thing", "more things");
    lines.push(says(format!(
        "{things} may have been used, since nobody can say of what these were a use:"
    )));
    for Doubt { use_of, name } in &held.by {
        let what = match use_of {
            DoubtfulUse::Unread => "a use that this daemon cannot read",
            DoubtfulUse::SkillCall => "a call for a skill that was not loaded",
            DoubtfulUse::Resources => "a call that reads what the MCP servers hold",
            DoubtfulUse::Skill => "the load of the skill",
            DoubtfulUse::Tool => "a call of the tool",
            DoubtfulUse::Other => "a use that is not known here",
        };
        lines.push(says(what));
        lines.extend(name.as_deref().map(words));
    }
    if held.left_out > Count::ZERO {
        let more = many(held.left_out, "use", "uses");
        lines.push(says(format!("and {more} more.")));
    }
}

fn many(count: Count, one: &str, more: &str) -> String {
    match count.get() {
        1 => format!("1 {one}"),
        many => format!("{many} {more}"),
    }
}
