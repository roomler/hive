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
//!
//! **What is accepted is what was shown.** The command names the reference of the diff
//! ([`ProposalView::diff`]). Accepting makes one commit that holds that diff and nothing else, or
//! writes the file where it lies in no repository, and the event that the answer names holds the
//! commit. Where that cannot be done, as where the file has changed since, it is
//! `422 command_refused` with the reason in words: nothing is decided and nothing has changed, and
//! the proposal waits on. A proposal that is decided already, the reference of another diff, and a decision
//! that comes while another one on the same proposal is under way are `409 command_conflict`: whoever sent
//! it reads the proposal again.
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
//! [`ProposalWhole::blocked`] says why the change cannot be made. Where the read says neither, the client shows
//! the sentence as it came. So it is where the server knows no process of a session that runs: any program may
//! then be of that session, so nothing is decided, and the reads go on, since else one such session would keep
//! the person from all of them.
//!
//! **The two reads are the person's as well.** A diff shows lines of a file that the person keeps, and
//! one for their own file names no project. A server refuses with `403 origin_refused` a request of
//! which it can tell that a process of a session sent it, whatever its credential, as it does for a
//! conversation ([`super::transcripts`], Who may read).
//!
//! The resource is of phase 2. A server that does not serve it answers the three routes
//! `501 not_built`, and `GET /v1/installation` does not name it under `serves`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use hive_core::body::BodyRef;
use hive_core::cost::{Count, Money};
use hive_core::finding::{FindingId, ProposalId, ProposalVerdict};
use hive_core::id::{ExternalId, PersonId, ProjectId, WorkspaceId};
use hive_core::name::RuleName;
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
                }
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
            "blocked": { "reason": "hook", "why": "The hook pre-commit judges the commits." }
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
        let read: ProposalWhole = serde_json::from_value(value).expect("a proposal");
        assert_eq!(read.accepting, Some(Accepting::Other));
        assert_eq!(read.proposal.maker, Maker::Other);
        assert_eq!(read.blocked.map(|one| one.reason), Some(BlockedBy::Other));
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
