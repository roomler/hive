//! The proposals of the analyser and the optimizer, and the person's decision on one
//! (`docs/concepts/optimizer.md`).
//!
//! A proposal is a change of one file that a person keeps, as a diff, with the findings behind it and
//! the effect that it is to have. The log holds it as `analysis.proposal_made` and what the person
//! decided as `analysis.proposal_decided`. Nothing is changed before the person says so.
//!
//! - `GET /v1/proposals`: `proposals.list`, those that wait first, by the saving that each expects. One that
//!   waits and is known to be past accepting is left out and counted ([`ProposalPage::left_out`]).
//! - `GET /v1/proposals/{proposal}`: `proposals.get`, one with its diff, its findings in words, and
//!   what accepting it would do now.
//! - `POST /v1/proposals/{proposal}/decide`: `proposals.decide`, a command of
//!   [`crate::contract::command`] by which the person accepts or rejects it.
//! - `GET /v1/proposals/sets`: `proposals.sets`, what the sessions of each role were given and never used.
//!
//! **What a role never used is told and not proposed.** Which tools, servers and skills a role is given is
//! the person's to set. It is counted from the log, which takes a while, so the server counts beside its
//! answers: [`UnusedSets`] says when the count that it shows was made and whether a new one is being made, and
//! no request waits for one. A thing that may have been used is not told as unused, and [`HeldBack`] says how
//! many there are and why.
//!
//! **What is accepted is what was shown.** The command names the reference of the diff
//! ([`ProposalView::diff`]). Accepting makes one commit that holds that diff and nothing else, or
//! writes the file where it lies in no repository, and the event that the answer names holds the
//! commit. Where that cannot be done, as where the file has changed since, it is
//! `422 command_refused` with the reason in words: nothing is decided and nothing has changed, and
//! the proposal waits on. A proposal that is decided already, the reference of another diff, and a decision
//! that comes while another one on the same proposal is under way are `409 command_conflict`: whoever sent
//! it reads the proposal again. So is the rejection of a proposal whose change stands already, as where the
//! server ended between the commit and its record: the message says what stands, and accepting the proposal
//! again records it.
//!
//! **The decision is the person's alone**, as the confirmation of the standing rules is: a command
//! that a process of a session sends, or of which the server cannot tell yet whether one sent it, is
//! `422 command_refused` (`docs/concepts/needs-you.md`, Whose an answer is). It is judged by the
//! process that sends it, whatever credential it shows, since a process of a session runs as the
//! person and may read theirs.
//!
//! **No client goes by the sentence of a refusal.** One code says that the sender is not the person and that
//! the change cannot be made, so after `422 command_refused` a client reads `proposals.get`.
//! `403 origin_refused` there says that a process of a session is taken to be the sender, and
//! [`ProposalWhole::blocked`] says why the change cannot be made, after an acceptance alone: a rejection changes
//! nothing, so of a refused one it says nothing. Where the read says neither, the client shows
//! the sentence as it came. So it is where the server knows no process of a session that runs: any program may
//! then be of that session, so nothing is decided, and the reads go on, since else one such session would keep
//! the person from all of them.
//!
//! **What came after an accepted change is told beside it.** The sessions that started with the new text are
//! compared with those that started with the old one ([`AfterChange`]). A rise is a reason to look and no
//! proof: something else may have changed in the same days, and two changes that were accepted in the same
//! days cannot be told apart.
//!
//! **The three reads are the person's as well.** A diff shows lines of a file that the person keeps, and
//! one for their own file names no project. A server refuses with `403 origin_refused` a request of
//! which it can tell that a process of a session sent it, whatever its credential, as it does for a
//! conversation ([`super::transcripts`], Who may read).
//!
//! The resource is of phase 2. A server that does not serve it answers the four routes
//! `501 not_built`, and `GET /v1/installation` does not name it under `serves`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use hive_core::body::BodyRef;
use hive_core::cost::{Count, Money};
use hive_core::finding::{FindingId, ProposalId, ProposalVerdict};
use hive_core::id::{ExternalId, PersonId, ProjectId, WorkspaceId};
use hive_core::name::RuleName;
use hive_core::spine::AgentRole;
use hive_core::time::Timestamp;

use super::cursor::{Cursor, PageToken};
use super::inbox::Words;

/// A proposal as a list shows it. The list holds those that wait first: by the saving, the greatest
/// first and one without a saving last, then by the time and the id, the older first. Behind them
/// stand those that are decided, the latest decision first.
///
/// One that waits and is known to be past accepting is not listed, as where its file is another one by now in
/// each checkout that the server can look into. It is still read by its id, says there what stands in the way,
/// and can still be rejected.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ProposalView {
    /// The proposal.
    pub proposal: ProposalId,
    /// When it was made.
    pub made_at: Timestamp,
    /// The project in which it is listed, or `null` for one for the person's own file.
    pub project: Option<ProjectId>,
    /// The path of the file that it changes, below the root of its repository or, where it lies in
    /// none, below the folder of its owner. `null` where the diff was removed after its time.
    pub file: Option<String>,
    /// Who made it.
    pub maker: Maker,
    /// The rule that made it, or `null` where `maker` is no rule.
    pub rule: Option<RuleName>,
    /// The saving that it expects a day, an estimate, or `null` where it names none.
    pub saving_per_day: Option<Money>,
    /// The accepted proposal that it takes back, or `null`.
    pub reverts: Option<ProposalId>,
    /// The reference of its diff, which `proposals.decide` takes.
    pub diff: BodyRef,
    /// What the person decided, or `null` while it waits.
    pub decision: Option<DecisionView>,
    /// What rose in the sessions that started with the text after it, each measure once. It is empty only where
    /// each measure was judged and none rose. It is `null` where none is known to have risen and nobody can say
    /// it of each: the proposal was not accepted, no session is known to have started with the new text yet, a
    /// measure has too few draws on a side, or the server has not read its log since its start. The answer tells
    /// the first by `decision` and none of the others apart.
    #[serde(default)]
    pub rose: Option<Vec<AfterMeasure>>,
}

/// Who made a proposal or a finding. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Maker {
    /// A detector, which is a rule: the field `rule` beside names it.
    Rule,
    /// The diagnosis of the analyser, which is an agent and no rule.
    Diagnosis,
    /// Not known: a proposal names a finding whose event the log of this node does not hold.
    Unknown,
    /// A maker that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// The decision of a person on a proposal.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct DecisionView {
    /// The person.
    pub by: PersonId,
    /// When.
    pub at: Timestamp,
    /// What they decided.
    pub verdict: ProposalVerdict,
    /// The commit that made the change, or `null` for a proposal that was rejected and for a file that
    /// lies in no repository.
    pub commit: Option<ExternalId>,
    /// The workspace in whose repository the commit lies, or `null` where it is not known.
    pub workspace: Option<WorkspaceId>,
}

/// A page of proposals. Serialised as every page of a list is, with the number of those left out beside it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ProposalPage {
    /// The cursor of the last event that the page reflects.
    pub cursor: Cursor,
    /// When the server made the page.
    pub at: Timestamp,
    /// The projects that the page covers, every subtree expanded, or `null` where the request named
    /// none and the page covers them all.
    pub narrowed: Option<Vec<ProjectId>>,
    /// The proposals, in the order of the list.
    pub items: Vec<ProposalView>,
    /// Where the next page starts, or `null` on the last page.
    pub next: Option<PageToken>,
    /// How many proposals the page passed over because they wait and are known to be past accepting
    /// ([`ProposalView`]): those that the rest of the request keeps, from the place where the page starts to
    /// the place where the next one does, or to the end of the list on the last page. So the pages of a walk
    /// add up to all that the list leaves out.
    pub left_out: Count,
}

/// One proposal as a person judges it: `GET /v1/proposals/{proposal}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ProposalWhole {
    /// What the list shows of it.
    pub proposal: ProposalView,
    /// The diff in the form of git, up to 65,536 bytes, or `null` where it was removed after its time.
    /// One that is cut can be rejected and not accepted: nobody was shown the whole of it.
    pub diff: Option<Words>,
    /// The effect that is expected and the number that will show it, up to 65,536 bytes, or `null` where it
    /// was removed after its time.
    pub effect: Option<Words>,
    /// The findings behind it, in the order of their ids: every one that it names, at least one. Their number
    /// has no bound.
    pub findings: Vec<ProposalFinding>,
    /// What accepting it does, or `null` where it is decided, where the diff was removed, does not read or is
    /// too long to be shown whole, and where no checkout of its repository is known on this node. Of one that
    /// waits `blocked` says then which of these it is.
    pub accepting: Option<Accepting>,
    /// Why it cannot be accepted as things stand at the `at` of the answer, or `null` where nothing
    /// stands in the way and where it is decided. It is looked at again when the person accepts.
    pub blocked: Option<Blocked>,
    /// What became of the sessions after it was accepted, or `null` where it was not, where no session is
    /// known to have started with the new text, and while the server has not read its log since its start.
    #[serde(default)]
    pub after: Option<AfterChange>,
}

/// What became of the sessions that started with the text after an accepted change, beside those that started
/// with the text before it.
///
/// After the acceptance each session says itself which text its checkout held, so one in an old checkout counts
/// with the old text however late it ran. The sessions of the 30 days before the acceptance count with the old
/// text too, where they ran in the project and the repository whose sessions had the file since, or in the project
/// alone for the person's own file, which lies in no repository. A session that had neither text, or of which
/// nobody can say it, counts nowhere, and so does a run of which not every session counts on the one side.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AfterChange {
    /// How many sessions started with the old text.
    pub before: Count,
    /// How many sessions started with the new text.
    pub after: Count,
    /// How many sessions of the project in the 30 days before the acceptance count on no side, since the log does
    /// not say in which repository they ran. It is 0 for the person's own file.
    pub unknown: Count,
    /// The measures of which both sides have a part.
    pub measures: Vec<MeasureView>,
}

/// One measure on both sides of a change.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct MeasureView {
    /// What is measured.
    pub measure: AfterMeasure,
    /// Its share with the old text.
    pub before: ShareView,
    /// Its share with the new text.
    pub after: ShareView,
    /// Whether it rose: the share is higher by a quarter at least, and the difference is more than twice its
    /// standard error. `null` where a side has fewer than 20 draws, so that nobody can say.
    pub rose: Option<bool>,
}

/// What is measured of the sessions before and after a change. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AfterMeasure {
    /// The calls of tools that failed, of those that ran. A session is one draw.
    FailedCalls,
    /// The runs that ended failed or given up, of those that ended so or met their goal. A run is one draw.
    FailedRuns,
    /// The runs in which a rule placed a retry at a higher tier, of those that the router placed itself, at the
    /// level `enforce`. A run is one draw.
    EscalatedRuns,
    /// A measure that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// A share, as the numbers of which it is made.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ShareView {
    /// The sessions or runs that have a part of it.
    pub draws: Count,
    /// The calls or runs that count.
    pub hits: Count,
    /// The calls or runs of which they are.
    pub of: Count,
}

/// A finding behind a proposal.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ProposalFinding {
    /// The finding.
    pub finding: FindingId,
    /// Who found it.
    pub maker: Maker,
    /// The rule that found it, or `null` where `maker` is no rule.
    pub rule: Option<RuleName>,
    /// What it says, up to 65,536 bytes, or `null` where the words were removed after their time.
    pub statement: Option<Words>,
}

/// What accepting a proposal does. Serialised with its `kind`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Accepting {
    /// It makes one commit.
    Commit {
        /// The workspace in whose repository, or `null` where it is not known.
        workspace: Option<WorkspaceId>,
        /// The folder of the working copy.
        repository: String,
        /// The branch on which it is made, by its name, as `main`.
        branch: String,
        /// The files that it changes, by their paths below the root of the repository.
        files: Vec<String>,
    },
    /// It writes a file that lies in no repository.
    File {
        /// The file.
        file: String,
    },
    /// Something that this build does not know, from a later revision. A client accepts nothing then.
    #[serde(other)]
    Other,
}

/// Why a proposal cannot be accepted now.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Blocked {
    /// The reason.
    pub reason: BlockedBy,
    /// The reason in words, with the branch, the hook or the attribute that it is about.
    pub why: String,
}

/// What stands in the way of accepting a proposal. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BlockedBy {
    /// The file has changed since the diff was shown.
    ChangedSince,
    /// The working copy holds a change of the file that is not committed.
    Edited,
    /// The index holds a change of the file that is not committed.
    Staged,
    /// Another branch is checked out than the one of the diff, or none.
    OtherBranch,
    /// A command of git is not finished, as a merge.
    Unfinished,
    /// A hook of the repository judges its commits, and Hive runs no hook.
    Hook,
    /// The repository signs its commits, and Hive does not sign.
    Signs,
    /// Git knows no name for the author of the commit.
    NoAuthor,
    /// A filter changes the file on its way into git.
    Filtered,
    /// The file is not there, is a link or no text, or its repository does not hold it.
    NoFile,
    /// No checkout of its repository is known on this node. The file may be as it was: the person clones the
    /// repository here, or opens a session in the checkout that they have.
    NoCheckout,
    /// Git is told not to look at the file: the flag skip-worktree or assume-unchanged of its entry.
    Flagged,
    /// The change touches what the person pinned since, or another guard rail refuses it now.
    Rail,
    /// Another command of git holds the index of the repository. It mostly ends by itself, so the person
    /// tries again.
    Busy,
    /// The diff was removed after its time, or is too long to be shown whole.
    NotShown,
    /// The diff does not read, the repository or the file cannot be read or written, or nobody can say in
    /// which of two repositories the change is meant.
    Unread,
    /// A reason that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// The most roles that an answer of `GET /v1/proposals/sets` holds.
pub const ROLES_MOST: usize = 200;

/// The most things that it holds of one role.
pub const THINGS_MOST: usize = 200;

/// The most uses that it names of one role as those that held something back.
pub const DOUBTS_MOST: usize = 20;

/// What the sessions of each role were given and never used: `GET /v1/proposals/sets`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct UnusedSets {
    /// The cursor of the last event that the server had taken when it made the answer. The count may be of an
    /// earlier one.
    pub cursor: Cursor,
    /// When the server made the answer.
    pub at: Timestamp,
    /// The projects that the answer covers, every subtree expanded, or `null` where the request named
    /// none and the answer covers them all.
    pub narrowed: Option<Vec<ProjectId>>,
    /// The count that the answer shows, or `null` where none was made since the server started: `roles` is
    /// empty then, and that says nothing of what was used.
    pub count: Option<SetsCount>,
    /// Whether a new count is being made now. A request has one made where the last one is some minutes old or
    /// there is none, and a later request gives it. One that failed is made again with the next request, so
    /// `true` beside a `count` of `null` may stand for long: the log of the server says why.
    pub counting: bool,
    /// The roles of which something is told, by their projects and their names, at most [`ROLES_MOST`]. One is
    /// missing where nothing is told of it: each server, each skill and each tool of the harness that at least 20
    /// of its sessions were given is taken for used, or nothing was given to so many.
    pub roles: Vec<RoleSetView>,
    /// How many more roles there are.
    pub left_out: Count,
}

/// A count of what was used.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetsCount {
    /// When it was begun.
    pub at: Timestamp,
    /// The time from which on the sessions are counted, by their starts.
    pub since: Timestamp,
}

/// What the sessions of a role in a project were given and none of them used.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RoleSetView {
    /// The project.
    pub project: ProjectId,
    /// The role, or `null` for the sessions of the project that nothing gave one.
    pub role: Option<AgentRole>,
    /// How many sessions were counted: those that say what they were given and made a request.
    pub sessions: Count,
    /// What none of them used, the servers before the skills before the tools, at most [`THINGS_MOST`]. A tool
    /// of a server that a list names is never here by itself, also where the server is used and the tool is not.
    /// Only what at least 20 sessions of the role were given is looked at: a thing that fewer were given is
    /// neither here nor in `held`, whether it was used or not.
    pub unused: Vec<UnusedThing>,
    /// How many more things there are.
    pub left_out: Count,
    /// What is not among them since it may have been used.
    pub held: HeldBack,
}

/// One thing that the sessions of a role were given and never used.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct UnusedThing {
    /// What it is.
    pub sort: ThingSort,
    /// Its name, as the harness gave it.
    pub name: String,
    /// The most tools that a session was given of it, where it is a server, and else 0.
    pub tools: Count,
    /// How many sessions of the role were given it and made a request.
    pub sessions: Count,
    /// How many requests those sessions made, each of which carried it.
    pub requests: Count,
    /// Whether a session of another role of the project used it, or may have.
    pub elsewhere: bool,
}

/// What a session is given. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ThingSort {
    /// A tool of the harness, or one of a server.
    Tool,
    /// A server of tools.
    Server,
    /// A skill.
    Skill,
    /// Something that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// What no session of a role was seen to use and is not told, since a use that names none of what was given may
/// have been one of it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct HeldBack {
    /// How many things.
    pub things: Count,
    /// The uses that held them back, each once, at most [`DOUBTS_MOST`].
    pub by: Vec<Doubt>,
    /// How many more such uses there are.
    pub left_out: Count,
}

/// A use of which nobody can say what it used.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Doubt {
    /// What it was.
    pub use_of: DoubtfulUse,
    /// The name that it gave, or `null` where it gave none.
    pub name: Option<String>,
}

/// What a use was of which nobody can say what it used. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DoubtfulUse {
    /// An event of a use that the server's build cannot read.
    Unread,
    /// A call for a skill that no load followed, as one that was refused.
    SkillCall,
    /// A call that reads what the servers hold, and names none of them.
    Resources,
    /// The load of a skill whose name no list gives.
    Skill,
    /// A call of a tool whose name no list gives, or whose server no list gives.
    Tool,
    /// A use that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// The body of `POST /v1/proposals/{proposal}/decide`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DecideRequest {
    /// What the person decides.
    pub verdict: Decides,
    /// The reference of the diff that the person was shown, [`ProposalView::diff`].
    pub diff: BodyRef,
}

/// What a person decides on a proposal. Serialised as its name. The log knows a third verdict, a
/// proposal that was edited and then accepted, which no route takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Decides {
    /// The change is made as it was shown.
    Accepted,
    /// Nothing is changed, and the same change is not proposed again.
    Rejected,
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const ID: &str = "019af463-8f9b-7003-8203-040506070809";

    fn whole() -> Value {
        let diff = format!("sha256:{}", "3".repeat(64));
        let words = |text: &str| json!({ "text": text, "cut": false });
        json!({
            "proposal": {
                "proposal": ID, "made_at": "2026-12-06T10:00:00.000Z", "project": ID,
                "file": "AGENTS.md", "maker": "rule", "rule": "stale-reference", "saving_per_day": 2_100_000,
                "reverts": null, "diff": diff,
                "decision": {
                    "by": ID, "at": "2026-12-06T11:00:00.000Z", "verdict": "accepted",
                    "commit": "3f9a0c1", "workspace": null
                },
                "rose": ["failed_calls"]
            },
            "diff": words("--- a/AGENTS.md\n"),
            "effect": null,
            "findings": [
                {
                    "finding": ID, "maker": "rule", "rule": "stale-reference",
                    "statement": words("It is gone.")
                },
                { "finding": ID, "maker": "diagnosis", "rule": null, "statement": null },
                { "finding": ID, "maker": "unknown", "rule": null, "statement": null }
            ],
            "accepting": {
                "kind": "commit", "workspace": ID, "repository": "/srv/work/shop",
                "branch": "main", "files": ["AGENTS.md"]
            },
            "blocked": { "reason": "hook", "why": "The hook pre-commit judges the commits." },
            "after": {
                "before": 41, "after": 32, "unknown": 3,
                "measures": [
                    {
                        "measure": "failed_calls", "before": { "draws": 38, "hits": 12, "of": 600 },
                        "after": { "draws": 30, "hits": 31, "of": 480 }, "rose": true
                    },
                    {
                        "measure": "escalated_runs", "before": { "draws": 20, "hits": 1, "of": 20 },
                        "after": { "draws": 19, "hits": 1, "of": 19 }, "rose": null
                    }
                ]
            }
        })
    }

    #[test]
    fn a_proposal_is_written_as_it_was_read_and_drops_a_later_name() {
        let mut value = whole();
        value["later"] = json!(1);
        value["proposal"]["later"] = json!(1);
        let read: ProposalWhole = serde_json::from_value(value).expect("a proposal");
        assert_eq!(serde_json::to_value(&read).expect("it is written"), whole());
    }

    /// An answer of a daemon of an earlier revision says nothing of the sessions after a change.
    #[test]
    fn an_answer_without_what_came_after_a_change_is_read() {
        let mut value = whole();
        value["proposal"]
            .as_object_mut()
            .expect("an object")
            .remove("rose");
        value.as_object_mut().expect("an object").remove("after");
        let read: ProposalWhole = serde_json::from_value(value).expect("a proposal");
        assert_eq!((read.proposal.rose, read.after), (None, None));
    }

    #[test]
    fn a_page_says_how_many_it_left_out() {
        let page = json!({
            "cursor": "a.2", "at": "2026-12-06T12:00:00.000Z", "narrowed": null, "items": [], "next": null,
            "left_out": 2
        });
        let read: ProposalPage = serde_json::from_value(page.clone()).expect("a page");
        assert_eq!(read.left_out.get(), 2);
        assert_eq!(serde_json::to_value(&read).expect("it is written"), page);
    }

    #[test]
    fn a_node_without_a_checkout_is_told_from_a_file_that_is_gone() {
        let read = |name: &str| serde_json::from_value::<BlockedBy>(json!(name)).expect("a reason");
        assert_eq!(read("no_checkout"), BlockedBy::NoCheckout);
        assert_eq!(read("no_file"), BlockedBy::NoFile);
    }

    #[test]
    fn a_later_way_a_later_reason_and_a_later_maker_read_as_other() {
        let mut value = whole();
        value["accepting"] = json!({ "kind": "request", "number": 7 });
        value["blocked"]["reason"] = json!("frozen");
        value["proposal"]["maker"] = json!("person");
        value["proposal"]["rose"] = json!(["compactions"]);
        value["after"]["measures"][0]["measure"] = json!("compactions");
        let read: ProposalWhole = serde_json::from_value(value).expect("a proposal");
        assert_eq!(read.accepting, Some(Accepting::Other));
        assert_eq!(read.proposal.maker, Maker::Other);
        assert_eq!(read.proposal.rose, Some(vec![AfterMeasure::Other]));
        let measures = read.after.expect("what came after").measures;
        assert_eq!(measures[0].measure, AfterMeasure::Other);
        assert_eq!(read.blocked.map(|one| one.reason), Some(BlockedBy::Other));
    }

    #[test]
    fn what_a_role_never_used_is_written_as_it_was_read_and_a_later_word_reads_as_other() {
        let whole = json!({
            "cursor": "m1-0123456789abcdef.99", "at": "2026-12-06T12:00:00.000Z", "narrowed": [ID],
            "count": { "at": "2026-12-06T11:58:00.000Z", "since": "2026-11-06T11:58:00.000Z" },
            "counting": false,
            "roles": [{
                "project": ID, "role": { "kind": "role", "role": "reviewer" }, "sessions": 30,
                "unused": [{
                    "sort": "server", "name": "press", "tools": 12, "sessions": 24, "requests": 480,
                    "elsewhere": true
                }],
                "left_out": 0,
                "held": {
                    "things": 3,
                    "by": [
                        { "use_of": "skill_call", "name": null },
                        { "use_of": "tool", "name": "Paint" }
                    ],
                    "left_out": 0
                }
            }],
            "left_out": 0
        });
        let mut later = whole.clone();
        later["count"]["later"] = json!(1);
        let read: UnusedSets = serde_json::from_value(later).expect("an answer");
        assert_eq!(serde_json::to_value(&read).expect("it is written"), whole);
        let mut later = whole;
        later["roles"][0]["unused"][0]["sort"] = json!("prompt");
        later["roles"][0]["held"]["by"][0]["use_of"] = json!("prompt");
        let read: UnusedSets = serde_json::from_value(later).expect("an answer");
        assert_eq!(read.roles[0].unused[0].sort, ThingSort::Other);
        assert_eq!(read.roles[0].held.by[0].use_of, DoubtfulUse::Other);
    }

    #[test]
    fn a_decision_is_one_of_two_words_and_names_the_diff_and_nothing_else() {
        let diff = format!("sha256:{}", "3".repeat(64));
        let read = |body: Value| serde_json::from_value::<DecideRequest>(body);
        for (word, verdict) in [
            ("accepted", Decides::Accepted),
            ("rejected", Decides::Rejected),
        ] {
            let body = read(json!({ "verdict": word, "diff": diff })).expect("a body");
            assert_eq!((body.verdict, body.diff.as_str()), (verdict, diff.as_str()));
        }
        let edited = read(json!({ "verdict": "edited", "diff": diff }));
        assert!(edited.is_err(), "the word of an edited proposal is taken");
        assert!(read(json!({ "verdict": "accepted" })).is_err(), "no diff");
        let more = read(json!({ "verdict": "accepted", "diff": diff, "commit": "1" }));
        assert!(more.is_err(), "a field of the caller's own is taken");
    }
}
