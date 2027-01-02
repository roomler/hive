//! `hive rotate`: the work of an agent goes on in a new session, on the person's word
//! (`docs/concepts/rotation.md`).
//!
//! ```text
//! $ hive rotate developer --show
//! developer: a rotation asks it for a handoff, and its next session starts from that.
//! The next request in its session costs $1.20, a rotation $0.31. The last document that is kept of it is
//! older than its work.
//! ```
//!
//! - `hive rotate <agent>` rotates the agent, `agents.rotate`: the way that Hive decides on, or the one that
//!   `--handoff`, `--latest` or `--pack` names, and at the tier of `--tier`.
//! - `--continue` goes on with the last session of the agent once that ended, `sessions.continue`: in it where
//!   that is cheap, and in the next one otherwise.
//! - `--show` says what each of the two would do now, what it costs and what holds it up, `rotations.get`, and sends
//!   nothing.
//!
//! `--say` gives the words of the person to the session that goes on. `--closed-elsewhere` is their word that the session
//! is closed on another system which shares the profile of the harness: no server sees a process there, and the daemon
//! says where it asks for that word.
//!
//! **It asks nothing once more.** The daemon refuses a rotation that would cut what works, and says so, but for
//! the way `pack`: whoever names it takes that the turn and the background of the session end. The work goes on
//! in the next session all the same, so it is no stop. Where the log holds events that Hive does not know, a
//! rotation is a launch like any other: the person is shown how many, and their yes at a terminal counts for this
//! rotation alone (`steer/launch.rs`).
//!
//! **A rotation is of the session that the command found.** It names that session, so where the agent goes on in another
//! one by then, the daemon refuses it and nothing ends.
//!
//! The agent is named by [`named`]. What the command says of a command that was taken is what is recorded: the
//! daemon stops the session before and starts the next one after its answer, and a step that fails is said in
//! its log. The command line reads no clock.

mod named;

use std::fmt::Write as _;
use std::io::IsTerminal as _;
use std::num::NonZeroU32;

use hive_api::contract::command::Accepted;
use hive_api::contract::rotation::{
    ContinueBody, DocumentKept, RotateBody, RotationView, Way, WayNow,
};
use hive_api::contract::views::{AgentView, CostSum, One};
use hive_core::id::{AgentId, SessionId};
use hive_core::placement::Tier;

use super::client::Client;
use super::code::Code;
use super::look::cockpit::apart;
use super::look::named::Not;
use super::look::{self, Look};
use super::out::figure;
use super::out::text::printable;
use super::steer::session::{Daemon, confirmed, sent};
use super::words::{Call, Command, Kind, Parsed, Run, Value, Word};

/// The tiers, as `--tier` takes them.
const TIERS: [(&str, Tier); 5] = [
    ("deep", Tier::Deep),
    ("standard", Tier::Standard),
    ("fast", Tier::Fast),
    ("bulk", Tier::Bulk),
    ("max", Tier::Max),
];

/// The ways, by the flags that name them.
const WAYS: [(&str, Way); 3] = [
    ("--handoff", Way::Handoff),
    ("--latest", Way::Latest),
    ("--pack", Way::Pack),
];

/// What is said beside a fault where nobody knows whether the daemon took the command.
const MAY_STAND: &str = "What was sent may be recorded all the same: hive sessions shows the sessions of the agent. Look there before you send it once more.";

/// What the command says where the log holds events that Hive does not know and no terminal is there to ask.
const NOT_ASKED: &str = "Nothing was sent: each rotation needs your yes to that, and a pipe gives none. Type it at a terminal.";

/// What the command says where no line said yes.
const NOT_SAID: &str = "Nothing was sent: no line said yes.";

/// The command.
pub const COMMAND: Command = Command {
    name: "rotate",
    phase: 2,
    block: "B35",
    kind: Kind::Local,
    about: "Continues an agent in a new session.",
    words: &[
        Word {
            name: "<agent>",
            value: Value::Text("agent"),
            many: false,
            required: true,
            about: "The agent, by its name or its id, by the name of its run or by a session of it.",
        },
        flag(
            "--handoff",
            "Asks the agent for a handoff, from which its next session starts.",
        ),
        flag(
            "--latest",
            "Starts from the last handoff or pack that is kept of the session.",
        ),
        flag(
            "--pack",
            "Starts from a pack of the transcript, and ends what still runs in the session.",
        ),
        flag(
            "--continue",
            "Goes on with its session that ended: in it where that is cheap, else in a new one.",
        ),
        Word {
            name: "--tier",
            value: Value::OneOf(&["deep", "standard", "fast", "bulk", "max"]),
            many: false,
            required: false,
            about: "The tier of the next session.",
        },
        Word {
            name: "--say",
            value: Value::Text("words"),
            many: false,
            required: false,
            about: "What you say to the session that goes on.",
        },
        flag(
            "--closed-elsewhere",
            "With --continue: says that you closed its session on the other system of this machine.",
        ),
        flag(
            "--show",
            "Says what a rotation would do now and what it costs, and sends nothing.",
        ),
        flag("--json", "Prints the answer of the daemon as JSON."),
    ],
    clashes: &[
        ("--handoff", "--latest"),
        ("--handoff", "--pack"),
        ("--latest", "--pack"),
        ("--continue", "--handoff"),
        ("--continue", "--latest"),
        ("--continue", "--pack"),
        ("--continue", "--tier"),
        ("--show", "--handoff"),
        ("--show", "--latest"),
        ("--show", "--pack"),
        ("--show", "--continue"),
        ("--show", "--tier"),
        ("--show", "--closed-elsewhere"),
        ("--show", "--say"),
    ],
    subcommands: &[],
    run: Run::Parsed(run),
};

/// A flag of the command.
const fn flag(name: &'static str, about: &'static str) -> Word {
    Word {
        name,
        value: Value::Flag,
        many: false,
        required: false,
        about,
    }
}

/// What the command sends.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Asks {
    /// `agents.rotate`.
    Rotate(AgentId, RotateBody),
    /// `sessions.continue`.
    Continue(SessionId, ContinueBody),
}

impl Asks {
    /// The id of its route.
    fn route(&self) -> &'static str {
        match self {
            Self::Rotate(..) => "agents.rotate",
            Self::Continue(..) => "sessions.continue",
        }
    }

    /// Its path and its body.
    fn request(&self) -> serde_json::Result<(String, Vec<u8>)> {
        Ok(match self {
            Self::Rotate(agent, body) => (
                format!("/v1/agents/{agent}/rotate"),
                serde_json::to_vec(body)?,
            ),
            Self::Continue(session, body) => (
                format!("/v1/sessions/{session}/continue"),
                serde_json::to_vec(body)?,
            ),
        })
    }

    /// What the command says where the daemon took it.
    fn done(&self, name: &str, accepted: &Accepted) -> String {
        let event = accepted.event;
        let then = match self {
            Self::Rotate(_, body) if matches!(body.way, None | Some(Way::Handoff)) => {
                "Where it writes its handoff first, its next session follows once that is written."
            }
            Self::Rotate(..) => "Its next session starts once the one before has ended.",
            Self::Continue(..) => "It goes on in the session that ended, or in its next one.",
        };
        format!(
            "{name}: recorded as the event {event}. {then} hive sessions shows its sessions, and where a step fails, the daemon's log says so.\n"
        )
    }
}

fn run(call: &mut Call<'_, '_>) -> Code {
    let is_terminal = std::io::stdin().is_terminal() && std::io::stderr().is_terminal();
    match Client::find(call.home) {
        Ok(client) => act(call, &client, is_terminal),
        Err(error) => call.fault(&look::found(call.home, &error)),
    }
}

/// Runs the words of `call` against `daemon`: the look, the agent, then what was asked for it. `is_terminal` says
/// whether a terminal shows a question and gives its answer.
fn act(call: &mut Call<'_, '_>, daemon: &dyn Daemon, is_terminal: bool) -> Code {
    let look = match Look::open(daemon, None) {
        Ok(look) => look,
        Err(fault) => return call.fault(&fault),
    };
    if let Some(newer) = look.newer() {
        let command = call.command();
        let _ = writeln!(call.errors, "{command}: {newer}");
    }
    let parsed = call.parsed;
    let word = parsed.one("<agent>").unwrap_or_default();
    let agent = match named::agent(&look, word) {
        Ok(agent) => agent,
        Err(not) => return not.said(call),
    };
    let name = printable(agent.agent.name.as_str()).into_owned();
    if parsed.flag("--show") {
        let path = format!("/v1/rotations/{}", agent.agent.id);
        return match look.get::<One<RotationView>>("rotations.get", &path, &[]) {
            Ok(read) => call.show(&read.raw, |_| shown(&name, &read.typed.item)),
            Err(fault) => call.fault(&fault),
        };
    }
    let unknown = look.installation.typed.unknown_events;
    let asks = match asked(&agent, parsed, unknown) {
        Ok(asks) => asks,
        Err(not) => return not.said(call),
    };
    if let Some(events) = unknown {
        let events = apart(&look).said(events);
        let no = if is_terminal {
            let question = format!(
                "{events} Your yes counts for this rotation alone.\nType yes to go on with {name}: "
            );
            (!confirmed(call, &question)).then_some(NOT_SAID)
        } else {
            let _ = writeln!(call.errors, "{events}");
            Some(NOT_ASKED)
        };
        if let Some(no) = no {
            return Not::Named(no.to_owned(), Code::Failed).said(call);
        }
    }
    let (target, body) = match asks.request() {
        Ok(request) => request,
        Err(error) => return Not::Named(error.to_string(), Code::Failed).said(call),
    };
    let commanded = daemon.command(&target, &body);
    let (route, newer) = (asks.route(), look.is_newer());
    sent(call, route, commanded, newer, Some(MAY_STAND), |accepted| {
        asks.done(&name, accepted)
    })
}

/// What the words ask for `agent`, where the person is shown that the log holds `unknown_events`.
fn asked(
    agent: &AgentView,
    parsed: &Parsed,
    unknown_events: Option<NonZeroU32>,
) -> Result<Asks, Not> {
    let text = parsed.one("--say").map(str::to_owned);
    if text.as_deref().is_some_and(|text| text.trim().is_empty()) {
        return Err(Not::Named("--say takes words.".to_owned(), Code::Words));
    }
    let closed_elsewhere = parsed.flag("--closed-elsewhere");
    if parsed.flag("--continue") {
        return match agent.current {
            Some(session) => Ok(Asks::Continue(
                session,
                ContinueBody {
                    text,
                    unknown_events,
                    closed_elsewhere,
                },
            )),
            None => Err(Not::Named(
                format!(
                    "The agent {} had no session yet.",
                    printable(agent.agent.name.as_str())
                ),
                Code::NotThere,
            )),
        };
    }
    if closed_elsewhere {
        return Err(Not::Named(
            "--closed-elsewhere goes with --continue.".to_owned(),
            Code::Words,
        ));
    }
    let tier = parsed.one("--tier");
    let body = RotateBody {
        // What is rotated is the session that the person was shown, or nothing.
        session: agent.current,
        way: WAYS
            .into_iter()
            .find(|(flag, _)| parsed.flag(flag))
            .map(|(_, way)| way),
        account: None,
        tier: TIERS
            .into_iter()
            .find(|(name, _)| Some(*name) == tier)
            .map(|(_, tier)| tier),
        text,
        unknown_events,
    };
    Ok(Asks::Rotate(agent.agent.id, body))
}

/// What a rotation of the agent `name` would do now, and the return to its session, as `view` says it.
fn shown(name: &str, view: &RotationView) -> String {
    let sum = |sum: &Option<CostSum>| {
        sum.as_ref()
            .map_or_else(|| "an unknown sum".to_owned(), figure::money)
    };
    let Some(on_rotate) = &view.on_rotate else {
        let why = if view.session.is_none() {
            "it had no session yet, so there is none to rotate"
        } else {
            "its harness gave no id of its session, so nothing can go on with its work yet"
        };
        return format!("{name}: {why}.\n");
    };
    let way = match on_rotate.way {
        WayNow::Resume => {
            "its session goes on as cheaply as it is, and a rotation is refused unless you name its way."
        }
        WayNow::Handoff => {
            "a rotation asks it for a handoff, and its next session starts from that."
        }
        WayNow::Latest => {
            "a rotation starts its next session from the last document that is kept of it."
        }
        WayNow::Pack => "a rotation starts its next session from a pack of its transcript.",
        WayNow::Other => NEWER_WAY,
    };
    let mut text = format!(
        "{name}: {way}\nThe next request in its session costs {}",
        sum(&view.resume)
    );
    if on_rotate.way != WayNow::Resume {
        let _ = write!(text, ", a rotation {}", sum(&on_rotate.cost));
    }
    text.push_str(match view.document {
        DocumentKept::None => ". No document is kept of it.\n",
        DocumentKept::Behind => ". The last document that is kept of it is older than its work.\n",
        DocumentKept::Current => ". The last document that is kept of it holds all of its work.\n",
        DocumentKept::Other => ".\n",
    });
    // The daemon decides anew at the command, so this is what holds now.
    if let Some(held) = &on_rotate.held {
        let _ = writeln!(text, "It is refused now: {}", printable(&held.message));
    }
    if let Some(on_continue) = &view.on_continue {
        let way = match on_continue.way {
            WayNow::Resume => "the session goes on in its place",
            WayNow::Latest => {
                "its work goes on in the next session, from the last document that is kept of it"
            }
            WayNow::Pack => "its work goes on in the next session, from a pack of its transcript",
            WayNow::Handoff | WayNow::Other => "its work goes a way that this build does not know",
        };
        let costs = sum(&on_continue.cost);
        let _ = writeln!(text, "With --continue {way}, for {costs}.");
        if let Some(held) = &on_continue.held {
            let _ = writeln!(text, "That is refused now: {}", printable(&held.message));
        }
    }
    text
}

/// A way from a later revision of the API.
const NEWER_WAY: &str =
    "a rotation goes a way that this build does not know: run the hive of the daemon's version.";

#[cfg(test)]
mod tests;
