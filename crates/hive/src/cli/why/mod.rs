//! `hive why`: the placement that the router decided for a session, and what decided each part of
//! it (`docs/concepts/router.md`).
//!
//! ```text
//! coordinator in hive/ep-7
//! session 019af463-8f9b-7001-8203-040506070001
//! newest decision, 47m ago, at enforce: set at the launch
//!  part       chosen            by
//!  harness    claude-code       the default of the routes
//!  tier       deep              rule reviewers of hive/web
//!  budget     standard          lowered the tier from deep
//!  model      sonnet-5.5, high  the model set for this tier
//!  account    personal-max      the person's order
//!                               an account passed over is not recorded
//!  node       laptop            the node that fits
//!  workspace  8db08377          made for the agent
//!  runs with  sonnet-5.5, high  set by the decision, held against no report
//!   harness   claude-code
//!   account   personal-max
//!   node      laptop
//! ```
//!
//! A decision is of the session itself or of a worker that the session hosts, so a session may
//! have several: each is shown, newest first, under the name of its agent. Without a session it
//! shows the one of the newest decision. The head says the level, and what became of the decision
//! by it. The time of a decision at the level `shadow` is that of the start that it was made for, and
//! not the time at which Hive made it, which is later for a session that was imported or that ran
//! while the daemon did not: so its head says the age of the start. The part `budget` is there where
//! a budget lowered the tier, and then the row above it holds the tier that its source gave. A rule
//! is named with the project whose routes declare it, since a pin of a parent holds in its children.
//!
//! It says what the record says. A decision that was held to limits says them, so below the row of the
//! budget stand the place, the cap, the spend and what was held of each budget that lowered the tier,
//! below the model the budget that lost the warm cache of the session before, and below the account each
//! one that was passed over, with why, and whether the lists of the project could be asked. A budget that
//! nobody could weigh has a row of its own. A decision without limits, as the first version of
//! `placement.decided` is, names none of it: where an order gave its account, a line below it says that an
//! account passed over is not recorded, and its row of the budget says no more than that the budget
//! lowered the tier.
//!
//! Below what was decided stands what runs, as the record of the session holds it, so that a choice
//! which was only reported shows beside what ran. Where that record was observed, a row ends with
//! `as decided` or `differs` where the router chose the part and the record holds it. A decision at
//! the level `enforce` is the record of its session itself, and what the harness reported is not in
//! it. So where the record was chosen, the look says what set it and that it is held against no
//! report, and no row says `as decided`.
//!
//! The record is of the session: for a worker that another agent's session hosts, the head and the
//! row name that host, and no word is said of the model of the worker, which the record does not
//! hold. Where a decision set the record of the host, its values are no report of what the host runs
//! with, and none is shown.
//!
//! The session is named as for every command (`look::named`): by its id, by the characters of it that
//! the surfaces show, or by the name of its run.
//!
//! `--limit` and `--next` page as the API does, and the last line names the session with the
//! `--next` of the page after it. With `--json` it prints the page of `GET /v1/placements` as the
//! daemon gave it, and asks nothing for the names. A session that the daemon does not have ends the
//! look with the code 4.

use hive_api::contract::resource::Resource;
use hive_api::contract::views::{
    AccountPage, AccountView, CostSum, NodePage, One, PlacementPage, PlacementView, ProjectPage,
    ProjectView, RunTree, SessionView,
};
use hive_core::cost::{Count, Money};
use hive_core::event::budget::{BoundPlace, BudgetBound, LeftOut, LeftOutWhy};
use hive_core::event::placement::{Decided, DecidedLimits, Level, ListsAsked, Unweighed};
use hive_core::id::{AccountFingerprint, NodeId, ProjectId, RunId, SessionId};
use hive_core::name::RuleName;
use hive_core::placement::{
    AccountRef, AccountSource, DialSetting, HarnessSource, NodeSource, PlacementFields, Reason,
    Tier, TierSource, WorkspaceSource,
};
use hive_core::time::Timestamp;

use super::code::Code;
use super::events::short;
use super::look::{Fault, Look, named};
use super::out::figure;
use super::out::text::{Align, Column, Table, WIDTH, cut, printable};
use super::runs::PAGE;
use super::sessions::Names;
use super::words::{Call, Command, Kind, Run, Value, Word};

/// The command.
pub const COMMAND: Command = Command {
    name: "why",
    phase: 2,
    block: "B36",
    kind: Kind::Look,
    about: "The placement of a session, and what decided each part.",
    words: &[
        Word {
            name: "<session>",
            value: Value::Session,
            many: false,
            required: false,
            about: "The session, by its id or the name of its run: that of the newest decision where none is given.",
        },
        PAGE[0],
        PAGE[1],
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(run),
};

/// What is not known, or not there.
const NONE: &str = "-";

/// The columns.
const COLUMNS: [Column; 3] = [
    Column {
        head: "part",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "chosen",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "by",
        align: Align::Left,
        shrinks: true,
    },
];

/// What names the parts of a decision.
#[derive(Clone, Debug, Default)]
pub struct Read {
    /// The trees of the runs, and the nodes.
    pub names: Names,
    /// The projects.
    pub projects: Vec<ProjectView>,
    /// The accounts.
    pub accounts: Vec<AccountView>,
}

/// Whose record it is that a decision stands beside.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Host {
    /// The session is the agent's own.
    Own,
    /// The session of another agent, of this name, hosts the worker.
    Other(String),
    /// The tree of the run does not hold the session.
    Unknown,
}

impl Read {
    /// Asks for the names of `items`: the tree of each of their runs once, and the three lists. A
    /// run whose tree the daemon does not have is named by its id, and so is a node or an account
    /// where the daemon does not serve their list.
    fn of(look: &Look<'_>, items: &[PlacementView]) -> Result<Self, Fault> {
        let mut read = Self::default();
        let mut runs: Vec<RunId> = Vec::new();
        for view in items {
            if runs.contains(&view.run) {
                continue;
            }
            runs.push(view.run);
            let path = format!("/v1/runs/{}/tree", view.run);
            match look.get::<One<RunTree>>("runs.tree", &path, &[]) {
                Ok(tree) => read.names.trees.push(tree.typed.item),
                Err(fault) if fault.code() == Code::NotThere => {}
                Err(fault) => return Err(fault),
            }
        }
        // The daemon narrows its list by `--project`, and a rule may stand in a project above those:
        // the look read the whole list to resolve the words.
        read.projects = if look.projects.is_some() {
            look.tree.clone()
        } else {
            look.get::<ProjectPage>("projects.list", "/v1/projects", &[])?
                .typed
                .items
        };
        if look.serves(Resource::Nodes) {
            read.names.nodes = look
                .get::<NodePage>("nodes.list", "/v1/nodes", &[])?
                .typed
                .items;
        }
        if look.serves(Resource::Accounts) {
            read.accounts = look
                .get::<AccountPage>("accounts.list", "/v1/accounts", &[])?
                .typed
                .items;
        }
        Ok(read)
    }

    /// Whose session the decision names: the agent that it is for, or the one that hosts it.
    fn host(&self, view: &PlacementView) -> Host {
        let session = self
            .names
            .trees
            .iter()
            .flat_map(|tree| tree.sessions.iter().map(move |session| (tree, session)))
            .find(|(_, session)| session.session.id == view.session);
        match session {
            None => Host::Unknown,
            Some((_, session)) if session.session.agent == view.agent => Host::Own,
            Some((tree, session)) => {
                Host::Other(self.names.agent(tree.run.run.id, session.session.agent))
            }
        }
    }

    /// The name of a node, else the start of its id.
    fn node(&self, node: NodeId) -> String {
        match self.names.node(node) {
            name if name.is_empty() => short(node),
            name => name,
        }
    }

    /// The fingerprint of an account, where it is known.
    fn fingerprint<'a>(&'a self, account: &'a AccountRef) -> Option<&'a AccountFingerprint> {
        match account {
            AccountRef::Fingerprint { fingerprint } => Some(fingerprint),
            AccountRef::Listed { account } => self
                .accounts
                .iter()
                .filter_map(|view| view.account.as_ref())
                .find(|listed| listed.id == *account)
                .and_then(|listed| listed.fingerprint.as_ref()),
        }
    }

    /// Whether two references name one account, or `None` where nothing says so: one is of the
    /// list, the other a fingerprint, and the list does not know the fingerprint of the first.
    fn same_account(&self, one: &AccountRef, other: &AccountRef) -> Option<bool> {
        match (one, other) {
            (AccountRef::Listed { account: one }, AccountRef::Listed { account: other }) => {
                Some(one == other)
            }
            _ => Some(self.fingerprint(one)? == self.fingerprint(other)?),
        }
    }

    /// A rule with the project whose routes declare it, or with the installation.
    fn rule(&self, rule: &RuleName, project: Option<ProjectId>) -> String {
        let of = match project {
            None => "the installation".to_owned(),
            Some(project) => self.project(project),
        };
        format!("rule {} of {of}", rule.as_str())
    }

    /// The path of a project, else the start of its id.
    fn project(&self, project: ProjectId) -> String {
        self.projects
            .iter()
            .find(|view| view.project.id == project)
            .map_or_else(|| short(project), |view| printable(&view.path).into_owned())
    }

    /// The place of a budget: a run, or the day of a project or of an account.
    fn place(&self, place: &BoundPlace) -> String {
        match place {
            BoundPlace::Run { run } => format!("the run {}", self.names.run_path(*run)),
            BoundPlace::Project { project } => format!("the day of {}", self.project(*project)),
            BoundPlace::Account { account } => {
                format!("the day of {}", self.account(Some(account)))
            }
        }
    }

    /// The name of an account in the person's list, else the start of its fingerprint or its id.
    fn account(&self, account: Option<&AccountRef>) -> String {
        let Some(account) = account else {
            return NONE.to_owned();
        };
        let listed = self
            .accounts
            .iter()
            .filter_map(|view| view.account.as_ref())
            .find(|listed| match account {
                AccountRef::Listed { account } => listed.id == *account,
                AccountRef::Fingerprint { fingerprint } => {
                    listed.fingerprint.as_ref() == Some(fingerprint)
                }
            });
        match (listed, account) {
            (Some(listed), _) => printable(listed.name.as_str()).into_owned(),
            (None, AccountRef::Listed { account }) => short(account),
            (None, AccountRef::Fingerprint { fingerprint }) => short(fingerprint.as_str()),
        }
    }
}

/// The word of a tier.
fn tier(tier: Tier) -> &'static str {
    match tier {
        Tier::Deep => "deep",
        Tier::Standard => "standard",
        Tier::Fast => "fast",
        Tier::Bulk => "bulk",
        Tier::Max => "max",
    }
}

/// A model with its effort, where it has one: `opus-5.5, high`.
fn dial(model: &DialSetting, effort: Option<&DialSetting>) -> String {
    let text = match effort {
        Some(effort) => format!("{}, {}", model.as_str(), effort.as_str()),
        None => model.as_str().to_owned(),
    };
    printable(&text).into_owned()
}

/// The words of a part that the agent has from the session that hosts it.
const PARENT: &str = "the session that hosts the agent";
/// The words of a part that a rotation kept.
const KEPT: &str = "kept at the rotation";
/// The words of a part that the router took as the session was found.
const FOUND: &str = "as the session was found";
/// The words of what the routes give where no rule does.
const DEFAULT: &str = "the default of the routes";
/// The words of a choice of the person.
const PERSON: &str = "the person";
/// The line below an account that an order gave where the decision has no limits: the record names no
/// account before it.
const PASSED_OVER: &str = "an account passed over is not recorded";
/// The words of a record that the decision shown set: no report of the harness is in it.
const SET: &str = "set by the decision, held against no report";
/// The words of a record that something else than the decision shown set.
const SET_ELSEWHERE: &str = "set by another decision or a resume";

/// What chose the harness.
fn by_harness(source: Option<&HarnessSource>, read: &Read) -> String {
    match source {
        None => FOUND.to_owned(),
        Some(HarnessSource::Rule { rule, project }) => read.rule(rule, *project),
        Some(HarnessSource::Template { template }) => format!("template {}", template.as_str()),
        Some(HarnessSource::Workflow { workflow, step }) => {
            format!("step {} of workflow {}", step.as_str(), workflow.as_str())
        }
        Some(HarnessSource::Swarm { swarm }) => format!("swarm {}", swarm.as_str()),
        Some(HarnessSource::Default {}) => DEFAULT.to_owned(),
        Some(HarnessSource::Fit {}) => "the first harness that fits the role".to_owned(),
        Some(HarnessSource::Parent {}) => PARENT.to_owned(),
        Some(HarnessSource::Kept {}) => KEPT.to_owned(),
    }
}

/// What gave the tier.
fn by_tier(source: &TierSource, read: &Read) -> String {
    match source {
        TierSource::Rule { rule, project } => read.rule(rule, *project),
        TierSource::Role { role } => format!("role {}", role.as_str()),
        TierSource::Template { template } => format!("template {}", template.as_str()),
        TierSource::Workflow { workflow, step } => {
            format!("step {} of workflow {}", step.as_str(), workflow.as_str())
        }
        TierSource::Default {} => DEFAULT.to_owned(),
        TierSource::Escalation { rule, project } => {
            format!("the ladder of {}", read.rule(rule, *project))
        }
        TierSource::Person { .. } => PERSON.to_owned(),
    }
}

/// What gave the model and the effort. A rotation that keeps the account of the session keeps them
/// with it, since both are kept for the warm cache of the session before, and else the account is
/// chosen again.
fn by_model(reason: &Reason) -> &'static str {
    match reason.account {
        Some(AccountSource::Kept {}) => KEPT,
        _ => "the model set for this tier",
    }
}

/// What chose the account. Without a source nothing chose it: the router took a session as it was
/// found, which the harness has no source for either, or it knew no order of accounts. An account
/// that is shared or kept may not be `known`, since no harness has reported it.
fn by_account(reason: &Reason, known: bool) -> &'static str {
    match &reason.account {
        None if reason.harness.is_none() => "the router did not choose the account",
        None => "no order of accounts was known",
        Some(AccountSource::Priority {}) => "the person's order",
        Some(AccountSource::MostHeadroom {}) => "the account with the most left",
        Some(AccountSource::Kept {}) if !known => "not known: kept at the rotation",
        Some(AccountSource::Kept {}) => KEPT,
        Some(AccountSource::Parent {}) if !known => "not known: that of the hosting session",
        Some(AccountSource::Parent {}) => PARENT,
        Some(AccountSource::Person { .. }) => PERSON,
    }
}

/// What chose the node.
fn by_node(source: Option<&NodeSource>) -> String {
    match source {
        None => FOUND.to_owned(),
        Some(NodeSource::Workflow { workflow, step }) => {
            format!("step {} of workflow {}", step.as_str(), workflow.as_str())
        }
        Some(NodeSource::Fit {}) => "the node that fits".to_owned(),
        Some(NodeSource::Parent {}) => PARENT.to_owned(),
        Some(NodeSource::Kept {}) => KEPT.to_owned(),
        Some(NodeSource::Person { .. }) => PERSON.to_owned(),
    }
}

/// What chose the workspace.
fn by_workspace(source: Option<&WorkspaceSource>) -> &'static str {
    match source {
        None => FOUND,
        Some(WorkspaceSource::Project {}) => "the checkout of the project",
        Some(WorkspaceSource::Made {}) => "made for the agent",
        Some(WorkspaceSource::Parent {}) => PARENT,
        Some(WorkspaceSource::Kept {}) => KEPT,
    }
}

/// The lines of what a decision was held to, each a row with words in its last column alone.
fn below(lines: impl IntoIterator<Item = String>) -> impl Iterator<Item = [String; 3]> {
    lines
        .into_iter()
        .map(|line| [String::new(), String::new(), line])
}

/// What a budget had spent of its cap when it bound the work, and what it held for other work.
fn spent(bound: &BudgetBound) -> String {
    let money = |money: Money, unpriced: Count| figure::money(&CostSum { money, unpriced });
    let held = match bound.held {
        Money::ZERO => String::new(),
        held => format!(", {} held", money(held, Count::ZERO)),
    };
    format!(
        "{} of {} spent{held}",
        money(bound.spent, bound.unpriced),
        money(bound.cap, Count::ZERO)
    )
}

/// The lines below the row of the budget: each budget that lowered the tier.
fn lowered(limits: &DecidedLimits, read: &Read) -> Vec<String> {
    let lines = |bound: &BudgetBound| [format!("by {}", read.place(&bound.place)), spent(bound)];
    limits.lowered.iter().flat_map(lines).collect()
}

/// The lines below the model: the budget that lost the warm cache of the session before.
fn lost(limits: &DecidedLimits, read: &Read) -> Vec<String> {
    let lines = |bound: &BudgetBound| {
        [
            "without the cache of the session before".to_owned(),
            format!("by {}", read.place(&bound.place)),
            spent(bound),
        ]
    };
    limits.lost.iter().flat_map(lines).collect()
}

/// An account that was passed over, with why. A window that was used up says how long after the
/// decision at `at` it reset.
fn passed_over(left: &LeftOut, read: &Read, at: Timestamp) -> Vec<String> {
    let of = match &left.account {
        Some(account) => read.account(Some(account)),
        None => "the former account".to_owned(),
    };
    match &left.why {
        LeftOutWhy::NotAllowed {} => vec![format!("passed over {of}: not allowed here")],
        LeftOutWhy::UsedUp { resets } => {
            let until = resets
                .and_then(|resets| figure::countdown(at, resets))
                .map_or_else(String::new, |left| format!(" for {left} more"));
            vec![format!("passed over {of}: used up{until}")]
        }
        LeftOutWhy::Budget { bound } => {
            let its = matches!(&bound.place, BoundPlace::Account { account } if left.account.as_ref() == Some(account));
            let by = if its {
                "its budget".to_owned()
            } else {
                read.place(&bound.place)
            };
            // The place on a line of its own, since the path of a project may be long.
            vec![
                format!("passed over {of}"),
                format!("by {by}"),
                spent(bound),
            ]
        }
    }
}

/// The lines below the account: each one that was passed over, and whether the lists of the project
/// could be asked for the chosen one.
fn accounts(limits: &DecidedLimits, read: &Read, at: Timestamp) -> Vec<String> {
    let asked = match limits.accounts {
        ListsAsked::Asked => None,
        ListsAsked::Unknown => Some("not known whether the project allows it"),
        ListsAsked::Unread => Some("a project file did not read: no list asked"),
    };
    limits
        .left_out
        .iter()
        .flat_map(|left| passed_over(left, read, at))
        .chain(asked.map(str::to_owned))
        .collect()
}

/// The row of a budget that nobody could weigh.
fn unweighed(one: &Unweighed) -> [String; 3] {
    let of = match one {
        Unweighed::Account => "one of the account, which is not known",
        Unweighed::Runs => "one of a run above, which is not known",
    };
    ["budget".to_owned(), "not weighed".to_owned(), of.to_owned()]
}

/// The word of a level, and what it made of the choice.
fn level(level: Level, host: &Host) -> String {
    match (level, host) {
        (Level::Shadow, _) => "shadow: reported, and nothing changed",
        (Level::Advise, _) => "advise: the person or the coordinator applies it",
        (Level::Enforce, Host::Own) => "enforce: set at the launch",
        (Level::Enforce, Host::Other(_)) => "enforce: set as the worker started",
        (Level::Enforce, Host::Unknown) => "enforce: set by Hive",
    }
    .to_owned()
}

/// Whether what runs is what was decided, or nothing where that is not known.
fn held(same: Option<bool>) -> String {
    match same {
        None => String::new(),
        Some(true) => "as decided".to_owned(),
        Some(false) => "differs".to_owned(),
    }
}

/// Whether a chosen record is what `decided` set: a decision at the level `enforce` with every
/// part that the record holds. An account that the decision did not know is no difference, since a
/// report fills it in the record, and neither is the workspace, which shows as the one of its place.
fn set_by(decided: &Decided, record: &PlacementFields) -> bool {
    let PlacementFields::Chosen {
        harness,
        node,
        tier,
        model,
        effort,
        reason,
        account,
        workspace: _,
    } = record
    else {
        return false;
    };
    let chosen = &decided.placement;
    decided.level == Level::Enforce
        && (harness, node, tier) == (&chosen.harness, &chosen.node, &chosen.tier)
        && (model, effort, reason) == (&chosen.model, &chosen.effort, &chosen.reason)
        && (chosen.account.is_none() || *account == chosen.account)
}

/// The rows of what runs, as the record of the session holds it. Only a record that was observed is
/// held against the decision: a chosen one is a decision itself, or a resume that named one.
fn runs_with(view: &PlacementView, read: &Read, host: &Host) -> Vec<[String; 3]> {
    let row = |part: &str, runs: String, says: String| [part.to_owned(), runs, says];
    let part = match host {
        Host::Other(_) => "host runs",
        Host::Own | Host::Unknown => "runs with",
    };
    let Some(runs) = view.runs_with.as_deref() else {
        let says = "the session has not started".to_owned();
        return vec![row(part, NONE.to_owned(), says)];
    };
    let chosen = &view.decided.placement;
    let (observed, model, effort, account) = match runs {
        PlacementFields::Chosen {
            model,
            effort,
            account,
            ..
        } => {
            // What a decision set is no report of the host, and the look names no model for it.
            if let Host::Other(host) = host {
                let says = format!("a decision set the record of {host}");
                return vec![row(part, NONE.to_owned(), says)];
            }
            (false, Some(model), effort.as_ref(), account.as_ref())
        }
        PlacementFields::Observed {
            model,
            effort,
            account,
            ..
        } => (true, model.as_ref(), effort.as_ref(), account.as_ref()),
    };
    let held = |same: Option<bool>| held(same.filter(|_| observed));
    let says = match (host, model) {
        (_, None) => "no model is reported yet".to_owned(),
        (Host::Other(host), _) => format!("the model of {host}, which hosts the worker"),
        (Host::Unknown, _) => "the record of the session".to_owned(),
        (Host::Own, _) if set_by(&view.decided, runs) => SET.to_owned(),
        (Host::Own, _) if !observed => SET_ELSEWHERE.to_owned(),
        (Host::Own, Some(model)) if *model != chosen.model => held(Some(false)),
        (Host::Own, _) if effort == chosen.effort.as_ref() => held(Some(true)),
        // An observed session has no effort until its harness reports one.
        (Host::Own, _) if effort.is_none() => "as decided, and no effort is reported".to_owned(),
        (Host::Own, _) => held(Some(false)),
    };
    let reason = &chosen.reason;
    let same_account = chosen
        .account
        .as_ref()
        .zip(account)
        .and_then(|(chosen, runs)| read.same_account(chosen, runs));
    vec![
        row(
            part,
            model.map_or_else(|| NONE.to_owned(), |model| dial(model, effort)),
            says,
        ),
        row(
            " harness",
            printable(runs.harness().as_str()).into_owned(),
            held(
                reason
                    .harness
                    .as_ref()
                    .map(|_| *runs.harness() == chosen.harness),
            ),
        ),
        row(" account", read.account(account), held(same_account)),
        row(
            " node",
            read.node(runs.node()),
            held(reason.node.as_ref().map(|_| runs.node() == chosen.node)),
        ),
    ]
}

/// The rows of a decision: each part, what was chosen, and what chose it.
fn rows(view: &PlacementView, read: &Read, host: &Host) -> Vec<[String; 3]> {
    let chosen = &view.decided.placement;
    let reason = &chosen.reason;
    let limits = view.decided.limits.as_deref();
    let mut rows = vec![
        [
            "harness".to_owned(),
            printable(chosen.harness.as_str()).into_owned(),
            by_harness(reason.harness.as_ref(), read),
        ],
        [
            "tier".to_owned(),
            tier(reason.downgraded_from.unwrap_or(chosen.tier)).to_owned(),
            by_tier(&reason.tier, read),
        ],
    ];
    if let Some(from) = reason.downgraded_from {
        rows.push([
            "budget".to_owned(),
            tier(chosen.tier).to_owned(),
            format!("lowered the tier from {}", tier(from)),
        ]);
    }
    rows.extend(below(limits.map_or_else(Vec::new, |of| lowered(of, read))));
    rows.extend(
        limits
            .iter()
            .flat_map(|of| of.unweighed.iter().map(unweighed)),
    );
    rows.push([
        "model".to_owned(),
        dial(&chosen.model, chosen.effort.as_ref()),
        by_model(reason).to_owned(),
    ]);
    rows.extend(below(limits.map_or_else(Vec::new, |of| lost(of, read))));
    rows.push([
        "account".to_owned(),
        read.account(chosen.account.as_ref()),
        by_account(reason, chosen.account.is_some()).to_owned(),
    ]);
    let ordered = matches!(
        reason.account,
        Some(AccountSource::Priority {} | AccountSource::MostHeadroom {})
    );
    rows.extend(below(match limits {
        Some(of) => accounts(of, read, view.at),
        None if ordered => vec![PASSED_OVER.to_owned()],
        None => Vec::new(),
    }));
    rows.extend([
        [
            "node".to_owned(),
            read.node(chosen.node),
            by_node(reason.node.as_ref()),
        ],
        [
            "workspace".to_owned(),
            short(chosen.workspace),
            by_workspace(reason.workspace.as_ref()).to_owned(),
        ],
    ]);
    rows.extend(runs_with(view, read, host));
    rows
}

/// The head of a decision: its agent, with the one that hosts it, its session, its age and its
/// level. `newest` says that it is the newest of several of its session. A decision at the level
/// `shadow` has the time of the start that it was made for, so its age is said to be that.
fn head(view: &PlacementView, read: &Read, host: &Host, at: Timestamp, newest: bool) -> String {
    let hosted = match host {
        Host::Other(host) => format!(", hosted by {host}"),
        Host::Own | Host::Unknown => String::new(),
    };
    let agent = format!(
        "{} in {}{hosted}",
        read.names.agent(view.run, view.agent),
        read.names.run_path(view.run)
    );
    let when = format!(
        "{}{} ago, at {}",
        match (view.decided.level, newest) {
            (Level::Shadow, true) => "newest, for its start ",
            (Level::Shadow, false) => "decided for its start ",
            (Level::Advise | Level::Enforce, true) => "newest decision, ",
            (Level::Advise | Level::Enforce, false) => "decided ",
        },
        figure::since(view.at, at),
        level(view.decided.level, host)
    );
    format!(
        "{}\nsession {}\n{}\n",
        cut(&agent, WIDTH),
        view.session,
        cut(&when, WIDTH)
    )
}

/// The text of a page of decisions, within 80 columns: a block for each, an empty line between
/// two. Its last line says how to ask for the page after it, the token whole. `first` says that no
/// page stands before it, so its first decision is the newest.
pub fn render(page: &PlacementPage, read: &Read, first: bool) -> String {
    let several = page.items.len() > 1 || page.next.is_some();
    let blocks: Vec<String> = page
        .items
        .iter()
        .enumerate()
        .map(|(index, view)| {
            let host = read.host(view);
            let mut table = Table::new(&COLUMNS);
            for row in rows(view, read, &host) {
                table.row(row.to_vec());
            }
            let head = head(view, read, &host, page.at, first && several && index == 0);
            format!("{head}{}", table.render(WIDTH))
        })
        .collect();
    let mut text = blocks.join("\n");
    if let (Some(next), Some(view)) = (&page.next, page.items.last()) {
        text.push_str(&format!(
            "\nhive why {} --next {} shows the next page.\n",
            view.session,
            next.as_str()
        ));
    }
    text
}

/// The words where no decision is there to show: of the session that was asked for, or of any, and
/// in the projects that `--project` named, since the log may hold others outside them.
fn no_decision(look: &Look<'_>, session: Option<SessionId>) -> String {
    let of = session.map_or_else(String::new, |id| format!(" for the session {id}"));
    let within = if look.projects.is_some() {
        " in these projects"
    } else {
        ""
    };
    format!("No decision of the router is recorded{of}{within}.\n")
}

fn run(call: &mut Call<'_, '_>) -> Code {
    let (Some(look), parsed) = (call.look, call.parsed) else {
        return Code::Failed;
    };
    let session = if let Some(word) = parsed.one("<session>") {
        match named::session(look, word) {
            Ok(named) => Some(named),
            Err(not) => return not.said(call),
        }
    } else {
        let newest = look.get::<PlacementPage>(
            "placements.list",
            "/v1/placements",
            &[("limit", "1".to_owned())],
        );
        match newest {
            Ok(page) => {
                let Some(view) = page.typed.items.first() else {
                    return call.show(&page.raw, |_| no_decision(look, None));
                };
                Some(view.session)
            }
            Err(fault) => return call.fault(&fault),
        }
    };
    let mut params: Vec<(&str, String)> = Vec::new();
    if let Some(session) = session {
        params.push(("session", session.to_string()));
    }
    for (word, param) in [("--limit", "limit"), ("--next", "next")] {
        if let Some(value) = parsed.one(word) {
            params.push((param, value.to_owned()));
        }
    }
    let page = match look.get::<PlacementPage>("placements.list", "/v1/placements", &params) {
        Ok(page) => page,
        Err(fault) => return call.fault(&fault),
    };
    // The list answers an id that the daemon does not have as one with no decision.
    if page.typed.items.is_empty()
        && let Some(session) = session
        && let Err(fault) =
            look.get::<One<SessionView>>("sessions.get", &format!("/v1/sessions/{session}"), &[])
    {
        return call.fault(&fault);
    }
    if parsed.json() {
        return super::out::shown(call.out.json(&page.raw));
    }
    if page.typed.items.is_empty() {
        return super::out::shown(call.out.text(&no_decision(look, session)));
    }
    let read = match Read::of(look, &page.typed.items) {
        Ok(read) => read,
        Err(fault) => return call.fault(&fault),
    };
    let first = parsed.one("--next").is_none();
    super::out::shown(call.out.text(&render(&page.typed, &read, first)))
}

#[cfg(test)]
mod tests {
    use hive_core::event::EventId;
    use hive_core::id::{AccountId, AgentId, WorkspaceId};
    use serde_json::{Value, json};

    use super::*;
    use crate::cli::look::fake::{self, Fake, ran};
    use crate::cli::out::text::width_of;

    /// The agent of the session of the tests, and a worker that the session hosts.
    const COORDINATOR: u16 = 5;
    const WORKER: u16 = 6;

    /// The session of the tests.
    fn session() -> SessionId {
        fake::id(1)
    }

    /// A listed account.
    fn listed(n: u16) -> Value {
        json!({"kind": "listed", "account": fake::id::<AccountId>(n)})
    }

    /// The reason of a tier that the rule `reviewers` of the project 901 gave, with everything
    /// else by default.
    fn by_rule() -> Value {
        json!({
            "harness": {"kind": "default"},
            "tier": {"kind": "rule", "rule": "reviewers", "project": fake::id::<ProjectId>(901)},
            "downgraded_from": null,
            "account": {"kind": "priority"},
            "node": {"kind": "fit"},
            "workspace": {"kind": "made"},
        })
    }

    /// The reason of a shadow decision, which takes everything but the tier as it was found.
    fn as_found() -> Value {
        json!({
            "harness": null,
            "tier": {"kind": "default"},
            "downgraded_from": null,
            "account": null,
            "node": null,
            "workspace": null,
        })
    }

    /// A decision at `level` for the agent `agent`, at the tier `tier` for `reason`, beside a
    /// session that runs with `runs_with`.
    fn decision(agent: u16, level: &str, tier: &str, reason: &Value, runs_with: &Value) -> Value {
        let account = if reason["account"].is_null() {
            Value::Null
        } else {
            listed(910)
        };
        json!({
            "event": fake::id::<EventId>(700 + agent),
            "at": "2030-01-07T07:13:00.000Z",
            "session": session(),
            "agent": fake::id::<AgentId>(agent),
            "run": fake::id::<RunId>(1),
            "project": fake::id::<ProjectId>(901),
            "decided": {
                "placement": {
                    "harness": "claude-code",
                    "node": fake::id::<NodeId>(902),
                    "workspace": fake::id::<WorkspaceId>(903),
                    "tier": tier,
                    "model": "sonnet-5.5",
                    "effort": "high",
                    "account": account,
                    "reason": reason,
                },
                "level": level,
            },
            "runs_with": runs_with,
        })
    }

    /// What a session that the person started by hand runs with: the harness, the node, the
    /// model, the effort and the account.
    fn by_hand(
        (harness, node): (&str, u16),
        (model, effort): (Option<&str>, Option<&str>),
        account: &Value,
    ) -> Value {
        json!({
            "kind": "observed",
            "harness": harness,
            "node": fake::id::<NodeId>(node),
            "workspace": fake::id::<WorkspaceId>(903),
            "model": model,
            "effort": effort,
            "account": account,
        })
    }

    /// The record of a session that a decision at the level `enforce` set: every part as
    /// [`decision`] decides it at `tier` for `reason`.
    fn set(tier: &str, reason: &Value) -> Value {
        let decision = decision(COORDINATOR, "enforce", tier, reason, &Value::Null);
        let mut record = decision["decided"]["placement"].clone();
        record["kind"] = json!("chosen");
        record
    }

    /// What a session runs with that has every part as [`decision`] decides it, by its reports.
    fn alike() -> Value {
        by_hand(
            ("claude-code", 902),
            (Some("sonnet-5.5"), Some("high")),
            &listed(910),
        )
    }

    /// The account `n` of the list, named `name`, with this fingerprint.
    fn account(n: u16, name: &str, fingerprint: Option<&str>) -> Value {
        let mut account = fake::account(n, Some(name), Some(1), json!([]));
        account["account"]["fingerprint"] = json!(fingerprint);
        account
    }

    /// The project `n` at `path`, whose name is `name`.
    fn project(n: u16, name: &str, path: &str) -> Value {
        json!({
            "project": {"id": fake::id::<ProjectId>(n), "name": name, "parent": null, "sealed": false},
            "path": path,
        })
    }

    /// A daemon with these decisions, and the names of what they hold: the run `hive/ep-7`, whose
    /// session is the coordinator's and hosts a reviewer.
    fn daemon(decisions: Value) -> Fake {
        let tree = json!({
            "run": fake::run_view(1, "ep-7", "hive", 47, (0, 0), 2, 0, None),
            "agents": [
                fake::agent_view(COORDINATOR, 1, "coordinator"),
                fake::agent_view(WORKER, 1, "reviewer"),
            ],
            "sessions": [fake::session(1, (1, COORDINATOR), "working", None, None)],
        });
        Fake::new()
            .with("/v1/placements", fake::page(decisions))
            .with(
                &format!("/v1/sessions/{}", session()),
                fake::one(fake::session(1, (1, COORDINATOR), "working", None, None)),
            )
            .with(
                "/v1/projects",
                fake::page(json!([
                    project(901, "web", "clients/web"),
                    project(904, "shop", "clients/web/shop")
                ])),
            )
            .with(
                "/v1/nodes",
                fake::page(json!([
                    fake::node(902, Some("laptop")),
                    fake::node(905, Some("server"))
                ])),
            )
            .with(
                "/v1/accounts",
                fake::page(json!([
                    account(910, "personal", Some("3f9a0c12b7e4d561")),
                    account(911, "work", Some("aaaa0c12b7e4d561")),
                    account(912, "spare", None),
                ])),
            )
            .with("/v1/runs/", fake::one(tree))
    }

    /// What `hive why` of the session of the tests prints.
    fn why(daemon: &Fake) -> String {
        let (code, output, errors) = ran(daemon, &["why", &session().to_string()]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""), "{output}");
        assert!(
            output.lines().all(|line| width_of(line) <= WIDTH),
            "{output}"
        );
        output
    }

    /// The row of the part `part`, its columns split where two blanks part them.
    fn row<'a>(output: &'a str, part: &str) -> Vec<&'a str> {
        output
            .lines()
            .skip(3)
            .find(|line| line.trim_start().starts_with(part))
            .unwrap_or_else(|| panic!("no row {part}: {output}"))
            .split("  ")
            .map(str::trim)
            .filter(|cell| !cell.is_empty())
            .collect()
    }

    /// The rows of what runs, from the one that names the model.
    fn running<'a>(output: &'a str, part: &str) -> Vec<Vec<&'a str>> {
        let from = output
            .lines()
            .position(|line| line.trim_start().starts_with(part))
            .unwrap_or_else(|| panic!("no row {part}: {output}"));
        output
            .lines()
            .skip(from)
            .take_while(|line| !line.is_empty())
            .map(|line| {
                line.split("  ")
                    .map(str::trim)
                    .filter(|cell| !cell.is_empty())
                    .collect()
            })
            .collect()
    }

    fn read<T: serde::de::DeserializeOwned>(value: Value) -> T {
        serde_json::from_value(value).unwrap_or_else(|why| panic!("it reads: {why}"))
    }

    #[test]
    fn a_decision_of_the_session_shows_each_part_and_what_chose_it() {
        let output = why(&daemon(json!([decision(
            COORDINATOR,
            "enforce",
            "deep",
            &by_rule(),
            &alike(),
        )])));
        let head: Vec<&str> = output.lines().take(3).collect();
        assert_eq!(
            head,
            [
                "coordinator in hive/ep-7",
                &format!("session {}", session()),
                "decided 47m ago, at enforce: set at the launch",
            ]
        );
        let cells = [
            ["harness", "claude-code", "the default of the routes"],
            ["tier", "deep", "rule reviewers of clients/web"],
            ["model", "sonnet-5.5, high", "the model set for this tier"],
            ["account", "personal", "the person's order"],
            ["node", "laptop", "the node that fits"],
            ["workspace", "019af463", "made for the agent"],
        ];
        for cell in cells {
            assert_eq!(row(&output, cell[0]), cell);
        }
        assert!(!output.contains("budget"), "nothing was lowered: {output}");
        assert_eq!(
            row(&output, "an account"),
            ["an account passed over is not recorded"],
            "{output}"
        );
    }

    #[test]
    fn a_record_that_a_decision_set_is_held_against_no_decision() {
        let mut placed = by_rule();
        placed["account"] = json!({"kind": "parent"});
        let mut filled = set("deep", &placed);
        filled["account"] = listed(911);
        filled["workspace"] = json!(fake::id::<WorkspaceId>(906));
        let mut no_effort = set("deep", &by_rule());
        no_effort["effort"] = Value::Null;
        let mut other_model = set("deep", &by_rule());
        other_model["model"] = json!("opus-5.5");
        let mut other_account = set("deep", &by_rule());
        other_account["account"] = listed(911);
        let mut other_node = set("deep", &by_rule());
        other_node["node"] = json!(fake::id::<NodeId>(905));
        let by_this = "set by the decision, held against no report";
        let by_another = "set by another decision or a resume";
        let cases = [
            // The decision itself, and one whose account and place the record fills.
            (
                "enforce",
                by_rule(),
                set("deep", &by_rule()),
                "sonnet-5.5, high",
                by_this,
            ),
            ("enforce", placed, filled, "sonnet-5.5, high", by_this),
            // A decision after it set the record, whichever part it chose otherwise.
            ("enforce", by_rule(), no_effort, "sonnet-5.5", by_another),
            (
                "enforce",
                by_rule(),
                other_model,
                "opus-5.5, high",
                by_another,
            ),
            (
                "enforce",
                by_rule(),
                other_node,
                "sonnet-5.5, high",
                by_another,
            ),
            (
                "enforce",
                by_rule(),
                other_account,
                "sonnet-5.5, high",
                by_another,
            ),
            (
                "enforce",
                by_rule(),
                set("fast", &by_rule()),
                "sonnet-5.5, high",
                by_another,
            ),
            (
                "enforce",
                by_rule(),
                set("deep", &as_found()),
                "sonnet-5.5, high",
                by_another,
            ),
            // A decision that was only reported or shown sets no record.
            (
                "shadow",
                by_rule(),
                set("deep", &by_rule()),
                "sonnet-5.5, high",
                by_another,
            ),
            (
                "advise",
                by_rule(),
                set("deep", &by_rule()),
                "sonnet-5.5, high",
                by_another,
            ),
        ];
        for (level, reason, record, model, says) in cases {
            let mut item = decision(COORDINATOR, level, "deep", &reason, &record);
            if reason["account"]["kind"] == "parent" {
                item["decided"]["placement"]["account"] = Value::Null;
            }
            let output = why(&daemon(json!([item])));
            let rows = running(&output, "runs with");
            assert_eq!(rows[0], ["runs with", model, says], "{output}");
            let parts: Vec<&str> = rows[1..].iter().map(|row| row[0]).collect();
            assert_eq!(parts, ["harness", "account", "node"], "{output}");
            // Neither word stands in a row of a record that no report made.
            assert!(rows[1..].iter().all(|row| row.len() == 2), "{output}");
        }
    }

    #[test]
    fn an_account_that_was_passed_over_is_named_where_an_order_gave_the_account_alone() {
        for (source, said) in [
            (json!({"kind": "priority"}), true),
            (json!({"kind": "most_headroom"}), true),
            (json!({"kind": "kept"}), false),
            (json!({"kind": "parent"}), false),
            (json!({"kind": "person", "person": fake::PERSON}), false),
            (Value::Null, false),
        ] {
            let mut reason = by_rule();
            reason["account"] = source;
            let page = json!([decision(COORDINATOR, "enforce", "deep", &reason, &alike())]);
            let output = why(&daemon(page));
            assert_eq!(output.contains("passed over"), said, "{output}");
        }
    }

    #[test]
    fn a_shared_or_kept_account_that_no_one_reported_is_said_to_be_not_known() {
        for (source, known, unknown) in [
            (
                "parent",
                "the session that hosts the agent",
                "not known: that of the hosting session",
            ),
            (
                "kept",
                "kept at the rotation",
                "not known: kept at the rotation",
            ),
        ] {
            let mut reason = by_rule();
            reason["account"] = json!({"kind": source});
            let mut item = decision(COORDINATOR, "enforce", "deep", &reason, &alike());
            let output = why(&daemon(json!([item.clone()])));
            assert_eq!(row(&output, "account"), ["account", "personal", known]);
            item["decided"]["placement"]["account"] = Value::Null;
            let output = why(&daemon(json!([item])));
            assert_eq!(row(&output, "account"), ["account", "-", unknown]);
        }
    }

    #[test]
    fn a_tier_that_the_budget_lowered_shows_what_its_source_gave_and_what_was_left() {
        let mut reason = by_rule();
        reason["downgraded_from"] = json!("deep");
        reason["tier"]["project"] = Value::Null;
        let output = why(&daemon(json!([decision(
            COORDINATOR,
            "enforce",
            "standard",
            &reason,
            &Value::Null,
        )])));
        assert_eq!(
            row(&output, "tier"),
            ["tier", "deep", "rule reviewers of the installation"]
        );
        assert_eq!(
            row(&output, "budget"),
            ["budget", "standard", "lowered the tier from deep"]
        );
        assert_eq!(
            running(&output, "runs with"),
            [["runs with", "-", "the session has not started"]]
        );
    }

    /// A budget at `place` that bound work, with this spend and hold in micro-dollars.
    fn bound(place: &Value, spent: u64, unpriced: u64, held: u64) -> Value {
        let day = json!({"from": "2030-01-07T00:00:00.000Z", "until": "2030-01-08T00:00:00.000Z"});
        json!({
            "place": place,
            "day": if place["kind"] == "run" { Value::Null } else { day },
            "cap": 100_000_000,
            "unit": "money",
            "spent": spent,
            "unpriced": unpriced,
            "held": held,
            "pin": null,
            "cure": "cap",
        })
    }

    /// The limits of a decision that nothing held.
    fn free() -> Value {
        json!({
            "lowered": [],
            "left_out": [],
            "lost": null,
            "accounts": "asked",
            "unweighed": [],
        })
    }

    /// What `hive why` prints from the row `from` to the one before `until`, each line as its cells, of
    /// a decision at the tier `standard` that was held to `limits`.
    fn within(limits: &Value, from: &str, until: &str) -> Vec<Vec<String>> {
        let mut reason = by_rule();
        if limits["lowered"] != json!([]) {
            reason["downgraded_from"] = json!("deep");
        }
        let mut decision = decision(COORDINATOR, "enforce", "standard", &reason, &Value::Null);
        decision["decided"]["limits"] = limits.clone();
        let output = why(&daemon(json!([decision])));
        output
            .lines()
            .skip_while(|line| line.split_whitespace().next() != Some(from))
            .take_while(|line| line.split_whitespace().next() != Some(until))
            .map(|line| {
                let cells = line.trim().split("  ").map(str::trim);
                cells
                    .filter(|cell| !cell.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .collect()
    }

    #[test]
    fn each_budget_that_lowered_the_tier_has_its_place_its_spend_and_what_it_held() {
        let project = json!({"kind": "project", "project": fake::id::<ProjectId>(901)});
        let run = json!({"kind": "run", "run": fake::id::<RunId>(1)});
        let mut limits = free();
        limits["lowered"] = json!([
            bound(&project, 92_100_000, 0, 0),
            bound(&run, 60_000_000, 2, 5_000_000),
        ]);
        assert_eq!(
            within(&limits, "budget", "model"),
            [
                vec!["budget", "standard", "lowered the tier from deep"],
                vec!["by the day of clients/web"],
                vec!["$92.10 of $100.00 spent"],
                vec!["by the run hive/ep-7"],
                vec!["$60.00 +2 unpriced of $100.00 spent, $5.00 held"],
            ]
        );
        // A decision that no budget lowered has no row of one.
        assert_eq!(
            within(&free(), "budget", "never"),
            Vec::<Vec<String>>::new()
        );
    }

    #[test]
    fn a_budget_that_nobody_could_weigh_has_a_row_of_its_own() {
        let mut limits = free();
        limits["unweighed"] = json!(["account", "runs"]);
        assert_eq!(
            within(&limits, "budget", "model"),
            [
                [
                    "budget",
                    "not weighed",
                    "one of the account, which is not known"
                ],
                [
                    "budget",
                    "not weighed",
                    "one of a run above, which is not known"
                ],
            ]
        );
    }

    #[test]
    fn the_budget_that_lost_the_warm_cache_stands_below_the_model() {
        let mut limits = free();
        let account = json!({"kind": "account", "account": listed(910)});
        limits["lost"] = bound(&account, 99_000_000, 0, 0);
        assert_eq!(
            within(&limits, "model", "account"),
            [
                vec!["model", "sonnet-5.5, high", "the model set for this tier"],
                vec!["without the cache of the session before"],
                vec!["by the day of personal"],
                vec!["$99.00 of $100.00 spent"],
            ]
        );
    }

    #[test]
    fn each_account_that_was_passed_over_stands_below_the_chosen_one_with_why() {
        let project = json!({"kind": "project", "project": fake::id::<ProjectId>(901)});
        let own = json!({"kind": "account", "account": listed(911)});
        let mut limits = free();
        limits["left_out"] = json!([
            {"account": listed(911), "why": {"kind": "not_allowed"}},
            {"account": listed(911), "why": {"kind": "used_up", "resets": "2030-01-07T09:23:00.000Z"}},
            {"account": listed(911), "why": {"kind": "used_up", "resets": null}},
            {"account": listed(911), "why": {"kind": "budget", "bound": bound(&own, 100_000_000, 0, 0)}},
            {"account": null, "why": {"kind": "budget", "bound": bound(&project, 98_000_000, 0, 0)}},
        ]);
        let head = vec!["account", "personal", "the person's order"];
        assert_eq!(
            within(&limits, "account", "node"),
            [
                head.iter().map(|cell| (*cell).to_owned()).collect(),
                vec!["passed over work: not allowed here".to_owned()],
                vec!["passed over work: used up for 2h10m more".to_owned()],
                vec!["passed over work: used up".to_owned()],
                vec!["passed over work".to_owned()],
                vec!["by its budget".to_owned()],
                vec!["$100.00 of $100.00 spent".to_owned()],
                vec!["passed over the former account".to_owned()],
                vec!["by the day of clients/web".to_owned()],
                vec!["$98.00 of $100.00 spent".to_owned()],
            ]
        );
        // The record names every account that was passed over, so where it names none there was none.
        assert_eq!(within(&free(), "account", "node"), vec![head.clone()]);
        for (asked, words) in [
            ("unknown", "not known whether the project allows it"),
            ("unread", "a project file did not read: no list asked"),
        ] {
            let mut limits = free();
            limits["accounts"] = json!(asked);
            assert_eq!(
                within(&limits, "account", "node"),
                [head.clone(), vec![words]]
            );
        }
    }

    #[test]
    fn a_shadow_decision_never_says_that_the_person_has_no_order_of_accounts() {
        let output = why(&daemon(json!([decision(
            COORDINATOR,
            "shadow",
            "fast",
            &as_found(),
            &by_hand(("claude-code", 902), (Some("opus-5.5"), None), &listed(910)),
        )])));
        assert_eq!(
            row(&output, "account"),
            ["account", "-", "the router did not choose the account"]
        );
        assert_eq!(
            row(&output, "harness")[2],
            "as the session was found",
            "{output}"
        );
        // Only the model was decided, so only it is held against what runs.
        assert_eq!(
            running(&output, "runs with"),
            [
                vec!["runs with", "opus-5.5", "differs"],
                vec!["harness", "claude-code"],
                vec!["account", "personal"],
                vec!["node", "laptop"],
            ]
        );
    }

    #[test]
    fn a_warm_rotation_says_that_the_model_was_kept_with_the_account() {
        let mut reason = by_rule();
        reason["harness"] = json!({"kind": "kept"});
        reason["account"] = json!({"kind": "kept"});
        let page = json!([decision(COORDINATOR, "enforce", "deep", &reason, &alike())]);
        assert_eq!(
            row(&why(&daemon(page)), "model"),
            ["model", "sonnet-5.5, high", "kept at the rotation"]
        );
        // A cold one chooses the account again, and the dial of the tier with it.
        reason["account"] = json!({"kind": "priority"});
        let page = json!([decision(COORDINATOR, "enforce", "deep", &reason, &alike())]);
        assert_eq!(
            row(&why(&daemon(page)), "model")[2],
            "the model set for this tier"
        );
    }

    #[test]
    fn a_worker_names_the_session_that_hosts_it_and_not_its_model_as_its_own() {
        let host = by_hand(
            ("claude-code", 902),
            (Some("opus-5.5"), Some("max")),
            &listed(910),
        );
        let output = why(&daemon(json!([decision(
            WORKER,
            "enforce",
            "fast",
            &by_rule(),
            &host,
        )])));
        let head: Vec<&str> = output.lines().take(3).collect();
        assert_eq!(head[0], "reviewer in hive/ep-7, hosted by coordinator");
        assert_eq!(
            head[2],
            "decided 47m ago, at enforce: set as the worker started"
        );
        assert_eq!(
            running(&output, "host runs"),
            [
                [
                    "host runs",
                    "opus-5.5, max",
                    "the model of coordinator, which hosts the worker"
                ],
                ["harness", "claude-code", "as decided"],
                ["account", "personal", "as decided"],
                ["node", "laptop", "as decided"],
            ]
        );
        assert!(!output.contains("runs with"), "{output}");
    }

    #[test]
    fn a_worker_names_no_model_of_a_host_whose_record_a_decision_set() {
        let page = json!([decision(
            WORKER,
            "enforce",
            "fast",
            &by_rule(),
            &set("fast", &by_rule()),
        )]);
        let output = why(&daemon(page));
        assert_eq!(
            running(&output, "host runs"),
            [["host runs", "-", "a decision set the record of coordinator"]]
        );
    }

    #[test]
    fn a_worker_of_one_session_of_a_run_names_the_agent_of_that_session() {
        // The first session of the tree is of another agent, and the one of the decision comes
        // after it.
        let tree = json!({
            "run": fake::run_view(1, "ep-7", "hive", 47, (0, 0), 3, 0, None),
            "agents": [
                fake::agent_view(7, 1, "tester"),
                fake::agent_view(COORDINATOR, 1, "coordinator"),
                fake::agent_view(WORKER, 1, "reviewer"),
            ],
            "sessions": [
                fake::session(2, (1, 7), "working", None, None),
                fake::session(1, (1, COORDINATOR), "working", None, None),
            ],
        });
        let page = json!([decision(WORKER, "shadow", "fast", &as_found(), &alike())]);
        let output = why(&daemon(page).with("/v1/runs/", fake::one(tree)));
        assert_eq!(
            output.lines().next(),
            Some("reviewer in hive/ep-7, hosted by coordinator")
        );
    }

    #[test]
    fn a_tree_that_the_daemon_could_not_give_ends_the_look() {
        let page = json!([decision(
            COORDINATOR,
            "enforce",
            "deep",
            &by_rule(),
            &alike()
        )]);
        let daemon = daemon(page).refusing("/v1/runs/", 500, "internal");
        let (code, output, errors) = ran(&daemon, &["why", &session().to_string()]);
        assert_eq!((code, output.as_str()), (Code::Failed, ""), "{errors}");
        assert!(errors.starts_with("hive why: "), "{errors}");
    }

    #[test]
    fn a_session_that_no_tree_holds_is_held_against_no_model() {
        let page = json!([decision(
            COORDINATOR,
            "enforce",
            "deep",
            &by_rule(),
            &alike()
        )]);
        let daemon = daemon(page).refusing("/v1/runs/", 404, "not_found");
        let output = why(&daemon);
        assert_eq!(output.lines().next(), Some("019af463 in 019af463"));
        assert!(output.contains(", at enforce: set by Hive\n"), "{output}");
        assert_eq!(row(&output, "runs with")[2], "the record of the session");
    }

    #[test]
    fn each_part_of_what_runs_ends_with_as_decided_or_differs() {
        // The harness, the node, the model with its effort, the account, and the ends of the rows
        // of the model, the harness, the account and the node.
        let fingerprint = |of: &str| json!({"kind": "fingerprint", "fingerprint": of});
        let (same, other) = ("as decided", "differs");
        let cases = [
            (alike(), [same, same, same, same]),
            (
                by_hand(
                    ("codex", 905),
                    (Some("opus-5.5"), Some("high")),
                    &listed(911),
                ),
                [other, other, other, other],
            ),
            // Another effort is another dial, and one that is not reported is no other.
            (
                by_hand(
                    ("claude-code", 902),
                    (Some("sonnet-5.5"), Some("low")),
                    &fingerprint("3f9a0c12b7e4d561"),
                ),
                [other, same, same, same],
            ),
            (
                by_hand(
                    ("claude-code", 902),
                    (Some("sonnet-5.5"), None),
                    &fingerprint("aaaa0c12b7e4d561"),
                ),
                ["as decided, and no effort is reported", same, other, same],
            ),
            // The list does not know the fingerprint of the account `spare`, so nothing is said.
            (
                by_hand(("claude-code", 902), (None, None), &Value::Null),
                ["no model is reported yet", same, "", same],
            ),
        ];
        for (runs, ends) in cases {
            let page = json!([decision(COORDINATOR, "enforce", "deep", &by_rule(), &runs)]);
            let output = why(&daemon(page));
            let rows = running(&output, "runs with");
            let said: Vec<&str> = rows
                .iter()
                .map(|row| row.get(2).copied().unwrap_or(""))
                .collect();
            assert_eq!(said, ends, "{output}");
        }
    }

    #[test]
    fn an_account_is_the_same_under_its_id_and_under_its_fingerprint() {
        let known = Read {
            accounts: vec![
                read(account(910, "personal", Some("3f9a0c12b7e4d561"))),
                read(account(912, "spare", None)),
            ],
            ..Read::default()
        };
        let fingerprint =
            |of: &str| read::<AccountRef>(json!({"kind": "fingerprint", "fingerprint": of}));
        let listed = |n: u16| read::<AccountRef>(listed(n));
        let (here, there) = (
            fingerprint("3f9a0c12b7e4d561"),
            fingerprint("aaaa0c12b7e4d561"),
        );
        for (one, other, same) in [
            (listed(910), here.clone(), Some(true)),
            (listed(910), there.clone(), Some(false)),
            (listed(910), listed(912), Some(false)),
            (listed(912), listed(912), Some(true)),
            (here.clone(), here.clone(), Some(true)),
            (here.clone(), there.clone(), Some(false)),
            (listed(912), here.clone(), None),
        ] {
            assert_eq!(known.same_account(&one, &other), same);
            assert_eq!(known.same_account(&other, &one), same);
        }
        // An account of the list is named under its fingerprint too, and one of none is not.
        assert_eq!(known.account(Some(&here)), "personal");
        assert_eq!(known.account(Some(&there)), "aaaa0c12");
        assert_eq!(known.account(Some(&listed(910))), "personal");
        assert_eq!(known.account(Some(&listed(913))), "019af463");
    }

    /// Asserts that `given`, the places of the values of a table, are every place up to `count`:
    /// a kind that the core adds has no arm in the match that gives the places, and one with an
    /// arm and no value fails here.
    fn covers(mut given: Vec<usize>, count: usize) {
        given.sort_unstable();
        assert_eq!(given, (0..count).collect::<Vec<_>>());
    }

    #[test]
    fn each_source_of_the_harness_has_its_words() {
        let place = |source: Option<&HarnessSource>| match source {
            None => (0, "as the session was found"),
            Some(HarnessSource::Rule { .. }) => (1, "rule reviewers of the installation"),
            Some(HarnessSource::Template { .. }) => (2, "template second-opinion"),
            Some(HarnessSource::Workflow { .. }) => (3, "step verify of workflow release"),
            Some(HarnessSource::Swarm { .. }) => (4, "swarm review"),
            Some(HarnessSource::Default {}) => (5, "the default of the routes"),
            Some(HarnessSource::Fit {}) => (6, "the first harness that fits the role"),
            Some(HarnessSource::Parent {}) => (7, "the session that hosts the agent"),
            Some(HarnessSource::Kept {}) => (8, "kept at the rotation"),
        };
        let table = [
            Value::Null,
            json!({"kind": "rule", "rule": "reviewers", "project": null}),
            json!({"kind": "template", "template": "second-opinion"}),
            json!({"kind": "workflow", "workflow": "release", "step": "verify"}),
            json!({"kind": "swarm", "swarm": "review"}),
            json!({"kind": "default"}),
            json!({"kind": "fit"}),
            json!({"kind": "parent"}),
            json!({"kind": "kept"}),
        ];
        let mut given = Vec::new();
        for value in table {
            let source: Option<HarnessSource> = read(value);
            let (at, words) = place(source.as_ref());
            assert_eq!(by_harness(source.as_ref(), &Read::default()), words);
            given.push(at);
        }
        covers(given, 9);
    }

    #[test]
    fn each_source_of_the_tier_has_its_words() {
        let place = |source: &TierSource| match source {
            TierSource::Rule { .. } => (0, "rule reviewers of the installation"),
            TierSource::Role { .. } => (1, "role tester"),
            TierSource::Template { .. } => (2, "template second-opinion"),
            TierSource::Workflow { .. } => (3, "step verify of workflow release"),
            TierSource::Default {} => (4, "the default of the routes"),
            TierSource::Escalation { .. } => {
                (5, "the ladder of rule reviewers of the installation")
            }
            TierSource::Person { .. } => (6, "the person"),
        };
        let table = [
            json!({"kind": "rule", "rule": "reviewers", "project": null}),
            json!({"kind": "role", "role": "tester"}),
            json!({"kind": "template", "template": "second-opinion"}),
            json!({"kind": "workflow", "workflow": "release", "step": "verify"}),
            json!({"kind": "default"}),
            json!({"kind": "escalation", "rule": "reviewers", "project": null}),
            json!({"kind": "person", "person": fake::PERSON}),
        ];
        let mut given = Vec::new();
        for value in table {
            let source: TierSource = read(value);
            let (at, words) = place(&source);
            assert_eq!(by_tier(&source, &Read::default()), words);
            given.push(at);
        }
        covers(given, 7);
    }

    #[test]
    fn each_source_of_the_account_has_its_words() {
        let place = |source: Option<&AccountSource>| match source {
            None => (0, "no order of accounts was known"),
            Some(AccountSource::Priority {}) => (1, "the person's order"),
            Some(AccountSource::MostHeadroom {}) => (2, "the account with the most left"),
            Some(AccountSource::Kept {}) => (3, "kept at the rotation"),
            Some(AccountSource::Parent {}) => (4, "the session that hosts the agent"),
            Some(AccountSource::Person { .. }) => (5, "the person"),
        };
        let table = [
            Value::Null,
            json!({"kind": "priority"}),
            json!({"kind": "most_headroom"}),
            json!({"kind": "kept"}),
            json!({"kind": "parent"}),
            json!({"kind": "person", "person": fake::PERSON}),
        ];
        let mut given = Vec::new();
        for value in table {
            let mut reason = by_rule();
            reason["account"] = value;
            let reason: Reason = read(reason);
            let (at, words) = place(reason.account.as_ref());
            assert_eq!(by_account(&reason, true), words);
            // Only a rotation that kept the account kept the model with it.
            let kept = matches!(reason.account, Some(AccountSource::Kept {}));
            assert_eq!(by_model(&reason) == KEPT, kept, "{reason:?}");
            given.push(at);
        }
        covers(given, 6);
    }

    #[test]
    fn each_source_of_the_node_has_its_words() {
        let place = |source: Option<&NodeSource>| match source {
            None => (0, "as the session was found"),
            Some(NodeSource::Workflow { .. }) => (1, "step verify of workflow release"),
            Some(NodeSource::Fit {}) => (2, "the node that fits"),
            Some(NodeSource::Parent {}) => (3, "the session that hosts the agent"),
            Some(NodeSource::Kept {}) => (4, "kept at the rotation"),
            Some(NodeSource::Person { .. }) => (5, "the person"),
        };
        let table = [
            Value::Null,
            json!({"kind": "workflow", "workflow": "release", "step": "verify"}),
            json!({"kind": "fit"}),
            json!({"kind": "parent"}),
            json!({"kind": "kept"}),
            json!({"kind": "person", "person": fake::PERSON}),
        ];
        let mut given = Vec::new();
        for value in table {
            let source: Option<NodeSource> = read(value);
            let (at, words) = place(source.as_ref());
            assert_eq!(by_node(source.as_ref()), words);
            given.push(at);
        }
        covers(given, 6);
    }

    #[test]
    fn each_source_of_the_workspace_has_its_words() {
        let place = |source: Option<&WorkspaceSource>| match source {
            None => (0, "as the session was found"),
            Some(WorkspaceSource::Project {}) => (1, "the checkout of the project"),
            Some(WorkspaceSource::Made {}) => (2, "made for the agent"),
            Some(WorkspaceSource::Parent {}) => (3, "the session that hosts the agent"),
            Some(WorkspaceSource::Kept {}) => (4, "kept at the rotation"),
        };
        let table = [
            Value::Null,
            json!({"kind": "project"}),
            json!({"kind": "made"}),
            json!({"kind": "parent"}),
            json!({"kind": "kept"}),
        ];
        let mut given = Vec::new();
        for value in table {
            let source: Option<WorkspaceSource> = read(value);
            let (at, words) = place(source.as_ref());
            assert_eq!(by_workspace(source.as_ref()), words);
            given.push(at);
        }
        covers(given, 5);
    }

    #[test]
    fn each_level_and_each_tier_has_its_words() {
        let hosts = [
            Host::Own,
            Host::Other("coordinator".to_owned()),
            Host::Unknown,
        ];
        let place = |of: Level| match of {
            Level::Shadow => (0, ["shadow: reported, and nothing changed"; 3]),
            Level::Advise => (1, ["advise: the person or the coordinator applies it"; 3]),
            Level::Enforce => (
                2,
                [
                    "enforce: set at the launch",
                    "enforce: set as the worker started",
                    "enforce: set by Hive",
                ],
            ),
        };
        let mut given = Vec::new();
        for of in [Level::Shadow, Level::Advise, Level::Enforce] {
            let (at, words) = place(of);
            assert_eq!(hosts.each_ref().map(|host| level(of, host)), words);
            given.push(at);
        }
        covers(given, 3);
        let named = |of: Tier| match of {
            Tier::Deep => (0, "deep"),
            Tier::Standard => (1, "standard"),
            Tier::Fast => (2, "fast"),
            Tier::Bulk => (3, "bulk"),
            Tier::Max => (4, "max"),
        };
        let mut given = Vec::new();
        for of in [
            Tier::Deep,
            Tier::Standard,
            Tier::Fast,
            Tier::Bulk,
            Tier::Max,
        ] {
            let (at, words) = named(of);
            assert_eq!(tier(of), words);
            given.push(at);
        }
        covers(given, 5);
    }

    #[test]
    fn a_rule_of_a_project_that_no_list_names_shows_the_start_of_its_id() {
        let rule: RuleName = "reviewers".parse().expect("a rule");
        let of: ProjectId = fake::id(901);
        assert_eq!(
            Read::default().rule(&rule, Some(of)),
            "rule reviewers of 019af463"
        );
        // A path from a file of another node may hold what a terminal obeys.
        let read = Read {
            projects: vec![read(project(901, "web", "clients/\u{1b}[2Jweb"))],
            ..Read::default()
        };
        let named = read.rule(&rule, Some(of));
        assert!(named.starts_with("rule reviewers of clients/"), "{named}");
        assert!(!named.contains('\u{1b}'), "{named:?}");
    }

    #[test]
    fn a_rule_of_a_project_above_those_asked_for_has_its_name() {
        let page = json!([decision(
            COORDINATOR,
            "enforce",
            "deep",
            &by_rule(),
            &alike()
        )]);
        // The daemon narrows its list to the project asked for, whose rule stands in its parent.
        let shop = fake::id::<ProjectId>(904);
        let daemon = daemon(page).with(
            &format!("/v1/projects?project={shop}"),
            fake::page(json!([project(904, "shop", "clients/web/shop")])),
        );
        let id = session().to_string();
        let words = ["why", id.as_str(), "--project", "clients/web/shop"];
        let (code, output, errors) = ran(&daemon, &words);
        assert_eq!((code, errors.as_str()), (Code::Done, ""), "{output}");
        assert_eq!(row(&output, "tier")[2], "rule reviewers of clients/web");
    }

    #[test]
    fn a_daemon_that_serves_no_accounts_and_no_nodes_names_them_by_their_ids() {
        let page = json!([decision(
            COORDINATOR,
            "enforce",
            "deep",
            &by_rule(),
            &alike()
        )]);
        let mut installation = fake::installation("UTC");
        let serves = installation["serves"].as_array_mut().expect("a list");
        serves.retain(|resource| *resource != "accounts" && *resource != "nodes");
        let daemon = daemon(page)
            .with("/v1/installation", installation)
            .refusing("/v1/accounts", 501, "not_built")
            .refusing("/v1/nodes", 501, "not_built");
        let output = why(&daemon);
        assert_eq!(
            row(&output, "account"),
            ["account", "019af463", "the person's order"]
        );
        assert_eq!(
            row(&output, "node"),
            ["node", "019af463", "the node that fits"]
        );
    }

    #[test]
    fn the_session_and_each_worker_that_it_hosts_have_a_block_newest_first() {
        let page = json!([
            decision(WORKER, "shadow", "fast", &as_found(), &alike()),
            decision(COORDINATOR, "advise", "deep", &by_rule(), &alike()),
        ]);
        let output = why(&daemon(page.clone()));
        let tiers: Vec<&str> = output
            .lines()
            .filter(|line| line.trim_start().starts_with("tier "))
            .filter_map(|line| line.split_whitespace().nth(1))
            .collect();
        assert_eq!(tiers, ["fast", "deep"], "{output}");
        let when: Vec<&str> = output
            .lines()
            .filter(|line| line.contains(" ago, at "))
            .collect();
        assert_eq!(
            when,
            [
                "newest, for its start 47m ago, at shadow: reported, and nothing changed",
                "decided 47m ago, at advise: the person or the coordinator applies it",
            ]
        );
        let named = format!("session {}", session());
        let blocks: Vec<&str> = output.split("\n\n").collect();
        assert_eq!(blocks.len(), 2, "a blank line stands between two: {output}");
        for block in blocks {
            assert_eq!(block.lines().nth(1), Some(named.as_str()), "{output}");
        }
        // A page that others stand before holds no newest one.
        let (_, output, _) = ran(
            &daemon(page),
            &["why", &session().to_string(), "--next", "token.1"],
        );
        assert!(!output.contains("newest"), "{output}");
        assert!(
            output.contains("\ndecided for its start 47m ago, at shadow: "),
            "{output}"
        );
    }

    #[test]
    fn a_long_name_cuts_neither_the_session_nor_the_time() {
        let long = "a-very-long-name-of-an-agent-that-goes-on-and-on-to-the-end";
        let tree = json!({
            "run": fake::run_view(1, "ep-7", "clients/a-long-path/of-projects", 47, (0, 0), 1, 0, None),
            "agents": [fake::agent_view(COORDINATOR, 1, long)],
            "sessions": [fake::session(1, (1, COORDINATOR), "working", None, None)],
        });
        let page = json!([decision(
            COORDINATOR,
            "advise",
            "deep",
            &by_rule(),
            &alike()
        )]);
        let output = why(&daemon(page).with("/v1/runs/", fake::one(tree)));
        let lines: Vec<&str> = output.lines().collect();
        assert!(lines[0].starts_with(long), "{output}");
        assert_eq!(lines[1], format!("session {}", session()));
        assert_eq!(
            lines[2],
            "decided 47m ago, at advise: the person or the coordinator applies it"
        );
    }

    /// The targets of the decisions that were asked for.
    fn asked(daemon: &Fake) -> Vec<String> {
        daemon
            .asked()
            .into_iter()
            .filter(|target| target.starts_with("/v1/placements"))
            .collect()
    }

    #[test]
    fn without_a_session_it_shows_that_of_the_newest_decision() {
        let daemon = daemon(json!([decision(
            COORDINATOR,
            "enforce",
            "deep",
            &by_rule(),
            &Value::Null,
        )]));
        let (code, output, _) = ran(&daemon, &["why"]);
        assert_eq!(code, Code::Done, "{output}");
        assert_eq!(
            asked(&daemon),
            [
                "/v1/placements?limit=1".to_owned(),
                format!("/v1/placements?session={}", session()),
            ]
        );
    }

    /// The word names the session that it names for every command (`look::named`), and no decision is
    /// asked for where it names none.
    #[test]
    fn a_session_is_named_as_for_every_command() {
        let id = "5d20f6a1-8f9b-7000-8203-04059c41be07";
        let mut view = fake::session(1, (12, 701), "running", None, None);
        view["session"]["id"] = json!(id);
        let daemon = daemon(json!([]))
            .with("/v1/runs?name=", fake::page(json!([])))
            .with(&format!("/v1/sessions/{id}"), fake::one(view.clone()))
            .with("/v1/sessions?", fake::page(json!([view])));
        let (code, output, errors) = ran(&daemon, &["why", "9c41be07"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        assert_eq!(
            output,
            format!("No decision of the router is recorded for the session {id}.\n")
        );
        let decisions = [format!("/v1/placements?session={id}")];
        assert_eq!(asked(&daemon), decisions);
        let (code, output, errors) = ran(&daemon, &["why", "9c41be08"]);
        assert_eq!((code, output.as_str()), (Code::NotThere, ""));
        assert!(
            errors.starts_with("hive why: No session is \"9c41be08\"."),
            "{errors}"
        );
        assert_eq!(asked(&daemon), decisions);
    }

    #[test]
    fn a_session_with_no_decision_is_said_and_asks_for_no_name() {
        let daemon = daemon(json!([]));
        let id = session().to_string();
        let (code, output, errors) = ran(&daemon, &["why", &id]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        assert_eq!(
            output,
            format!("No decision of the router is recorded for the session {id}.\n")
        );
        let (code, output, _) = ran(&daemon, &["why"]);
        let none = "No decision of the router is recorded.\n";
        assert_eq!((code, output.as_str()), (Code::Done, none));
        for words in [&["why", id.as_str(), "--json"][..], &["why", "--json"][..]] {
            let (code, output, _) = ran(&daemon, words);
            assert_eq!(code, Code::Done, "{output}");
            assert_eq!(
                serde_json::from_str::<Value>(&output).expect("the page as JSON"),
                fake::page(json!([])),
                "an empty page is the page as the daemon gave it: {words:?}"
            );
        }
        for target in daemon.asked() {
            assert!(
                ["/v1/placements", "/v1/installation", "/v1/sessions/"]
                    .iter()
                    .any(|start| target.starts_with(start)),
                "{target}"
            );
        }
        // The session may have decisions that the projects asked for do not hold.
        let (_, output, _) = ran(&daemon, &["why", &id, "--project", "clients/web"]);
        assert_eq!(
            output,
            format!(
                "No decision of the router is recorded for the session {id} in these projects.\n"
            )
        );
        let (_, output, _) = ran(&daemon, &["why", "--project", "clients/web"]);
        assert_eq!(
            output,
            "No decision of the router is recorded in these projects.\n"
        );
    }

    #[test]
    fn a_session_that_the_daemon_does_not_have_ends_with_the_code_for_it() {
        let daemon = daemon(json!([])).refusing("/v1/sessions/", 404, "not_found");
        let other = fake::id::<SessionId>(77).to_string();
        for words in [
            &["why", other.as_str()][..],
            &["why", other.as_str(), "--json"][..],
        ] {
            let (code, output, errors) = ran(&daemon, words);
            assert_eq!((code, output.as_str()), (Code::NotThere, ""), "{words:?}");
            assert!(errors.starts_with("hive why: "), "{errors}");
        }
    }

    #[test]
    fn a_page_asks_as_it_was_told_and_names_the_page_after_it() {
        let mut page = fake::page(json!([decision(
            COORDINATOR,
            "enforce",
            "deep",
            &by_rule(),
            &Value::Null,
        )]));
        page["next"] = json!("token.2");
        let daemon = daemon(json!([])).with("/v1/placements", page.clone());
        let id = session().to_string();
        let words = ["why", id.as_str(), "--limit", "1", "--next", "token.1"];
        let (_, output, _) = ran(&daemon, &words);
        assert_eq!(
            asked(&daemon),
            [format!("/v1/placements?session={id}&limit=1&next=token.1")]
        );
        assert!(
            output.ends_with(&format!(
                "\n\nhive why {id} --next token.2 shows the next page.\n"
            )),
            "{output}"
        );
        // One decision of several is the newest where no page stands before it.
        let (_, output, _) = ran(&daemon, &["why", &id, "--limit", "1"]);
        assert!(output.contains("\nnewest decision, 47m ago"), "{output}");
        let (_, json, _) = ran(&daemon, &["why", &id, "--json"]);
        assert_eq!(
            serde_json::from_str::<Value>(&json).expect("the page as JSON"),
            page,
            "the page as the daemon gave it"
        );
    }
}
