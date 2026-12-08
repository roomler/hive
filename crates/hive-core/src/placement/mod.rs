//! The placement of a session and the tier it runs at.
//!
//! The router chooses a placement for each session before it starts, and records why
//! (`docs/concepts/router.md`). A session the person started by hand has a placement as well:
//! what Hive observed of it, recorded as observed. The two are the two kinds of [`Placement`], so
//! that what only a choice has (a tier and its reason) cannot appear on an observation.

use core::fmt;
use std::borrow::Cow;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::id::{
    AccountFingerprint, AccountId, NodeId, PersonId, ProjectId, WorkspaceId, decode_reported,
    encode_reported, is_plain,
};
use crate::name::{
    HarnessName, RoleName, RuleName, SwarmName, TemplateName, WorkflowName, WorkflowStepName,
};
use crate::spine::{SpineError, checked};

/// A named class of capability and price that resolves to a concrete model and effort on each
/// harness. The five names are decided (decision D13). Which model and effort each one is on a
/// harness is configuration, and it changes when a vendor ships a model.
///
/// The tiers have no order here. Which of two tiers costs less is decided by that mapping, so the
/// router owns the rule that a downgrade goes to a cheaper tier. One rule holds by the meaning of
/// the names and is kept here: nothing is downgraded to `max`.
///
/// Serialised as its name: `"deep"`, `"standard"`, `"fast"`, `"bulk"` or `"max"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// Planning, architecture, hard debugging, review of risky changes.
    Deep,
    /// Most implementation and scoped research.
    Standard,
    /// Mechanical edits, formatting, file moves, summaries.
    Fast,
    /// Reading many files or clips, extraction over large inputs.
    Bulk,
    /// The rare task where correctness matters more than cost.
    Max,
}

/// The setting of one of the two dials, the model or the effort, in the harness's own spelling,
/// such as `claude-opus-4-5` or `high`.
///
/// It is 1 to 128 characters of printable ASCII, `!` (U+0021) to `~` (U+007E), as every model and
/// effort name is: no space, no control character and nothing outside ASCII. An adapter makes a
/// setting from what the harness reported with [`DialSetting::from_reported`] and with nothing
/// else, so that two adapters cannot store one setting in two ways. `TryFrom` and serde read text
/// that is stored already. Serialised as the stored text.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "dial_schema")]
pub struct DialSetting(String);

impl DialSetting {
    /// The longest setting, in characters.
    pub const MAX_LEN: usize = 128;

    /// Makes a setting from the text that a harness reported. Of the text's UTF-8 bytes, a byte
    /// from `!` to `~` other than `%` stays, and every other byte and `%` itself become `%` and
    /// two uppercase hexadecimal digits, as for an external id: `élevé` is stored as
    /// `%C3%A9lev%C3%A9`. It fails only where the text is empty or the result is longer than 128
    /// characters.
    pub fn from_reported(text: &str) -> Result<Self, DialError> {
        encode_reported(text, Self::MAX_LEN)
            .map(Self)
            .ok_or(DialError)
    }

    /// The setting as it is stored, which is the harness's spelling where that is printable ASCII
    /// without `%`.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The text as the harness reported it, to show it. A stored setting that
    /// [`DialSetting::from_reported`] did not make, such as a lone `%`, comes back as it stands.
    pub fn reported(&self) -> Cow<'_, str> {
        decode_reported(&self.0)
    }
}

impl TryFrom<String> for DialSetting {
    type Error = DialError;

    fn try_from(text: String) -> Result<Self, DialError> {
        if is_plain(&text, Self::MAX_LEN) {
            Ok(Self(text))
        } else {
            Err(DialError)
        }
    }
}

impl From<DialSetting> for String {
    fn from(setting: DialSetting) -> Self {
        setting.0
    }
}

/// The schema of a setting of a dial: 1 to 128 characters of printable ASCII.
fn dial_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    crate::id::plain_schema(DialSetting::MAX_LEN)
}

/// Why a text is not the setting of a dial.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DialError;

impl fmt::Display for DialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a model or an effort is 1 to 128 printable ASCII characters, ! to ~")
    }
}

impl std::error::Error for DialError {}

checked! {
    /// The harness, tier, model, effort, account, node and workspace of a session, and why.
    ///
    /// A chosen placement whose account comes from the strategy `priority` or `most-headroom` or
    /// from the person holds an account the person listed, and one whose reason names no source of
    /// the account names no account. Its tier is not lowered to itself, and no tier is lowered to
    /// `max`. Serialised with its kind, `{"kind":"chosen",...}` or `{"kind":"observed",...}`.
    Placement(PlacementFields) = "PlacementFields"
}

/// The fields of a placement, as they are written, in one of two kinds. [`Placement::new`]
/// checks them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlacementFields {
    /// Hive chose the placement before the session started, by its rules or as the person said.
    ///
    /// `{"kind":"chosen","harness":"claude-code","node":"<id>","workspace":"<id>","tier":"deep","model":"claude-opus-4-5","effort":"high","account":{...},"reason":{...}}`
    Chosen {
        /// The harness the session runs in.
        harness: HarnessName,
        /// The node the session runs on.
        node: NodeId,
        /// The workspace the session runs in. An agent always runs in exactly one.
        workspace: WorkspaceId,
        /// The tier. It binds when the session starts.
        tier: Tier,
        /// The model the tier resolved to on the harness when the placement was made.
        model: DialSetting,
        /// The effort the tier resolved to, or `null` where the model has no effort to set.
        effort: Option<DialSetting>,
        /// The account: one the person listed, or for a worker that shares its parent's account or
        /// a session that keeps the account before it, that account as it is known; or `null`
        /// where the account is not known, because no order of accounts is known or because no
        /// source has reported the account that the session runs on.
        account: Option<AccountRef>,
        /// What decided each part: the harness, the tier, the account, the node and the workspace.
        reason: Reason,
    },
    /// Hive did not choose the placement. It recorded what the session was started with, as for a
    /// session the person started by hand, or for every session in shadow mode. The model, the
    /// effort and the account are `null` until the harness has reported them.
    ///
    /// `{"kind":"observed","harness":"claude-code","node":"<id>","workspace":"<id>","model":"claude-opus-4-5","effort":null,"account":{...}}`
    Observed {
        /// The harness the session runs in.
        harness: HarnessName,
        /// The node the session runs on.
        node: NodeId,
        /// The workspace the session runs in.
        workspace: WorkspaceId,
        /// The model the session was started with.
        model: Option<DialSetting>,
        /// The effort the session was started with.
        effort: Option<DialSetting>,
        /// The account the session runs on.
        account: Option<AccountRef>,
    },
}

impl PlacementFields {
    /// The rules of a chosen placement: a source that chooses among the person's accounts gives
    /// one of them, a reason without a source of the account names no account, a tier is not
    /// lowered to itself, and no tier is lowered to `max`.
    fn check(&self) -> Result<(), SpineError> {
        let Self::Chosen {
            tier,
            account,
            reason,
            ..
        } = self
        else {
            return Ok(());
        };
        if reason.downgraded_from == Some(*tier) {
            return Err(SpineError::DowngradedToSame);
        }
        if *tier == Tier::Max && reason.downgraded_from.is_some() {
            return Err(SpineError::DowngradedToMax);
        }
        let listed = matches!(account, Some(AccountRef::Listed { .. }));
        match &reason.account {
            Some(source) if source.chooses_listed() && !listed => Err(SpineError::AccountNotListed),
            None if account.is_some() => Err(SpineError::AccountWithoutSource),
            _ => Ok(()),
        }
    }

    /// The reason of a chosen placement, or `None` for an observed one, which has none.
    pub fn reason(&self) -> Option<&Reason> {
        match self {
            Self::Chosen { reason, .. } => Some(reason),
            Self::Observed { .. } => None,
        }
    }

    /// The harness the session runs in.
    pub fn harness(&self) -> &HarnessName {
        match self {
            Self::Chosen { harness, .. } | Self::Observed { harness, .. } => harness,
        }
    }

    /// The node the session runs on.
    pub fn node(&self) -> NodeId {
        match self {
            Self::Chosen { node, .. } | Self::Observed { node, .. } => *node,
        }
    }

    /// The workspace the session runs in.
    pub fn workspace(&self) -> WorkspaceId {
        match self {
            Self::Chosen { workspace, .. } | Self::Observed { workspace, .. } => *workspace,
        }
    }
}

/// What decided a chosen placement, part by part: the harness, the tier and a downgrade by the
/// budget, the account, the node and the workspace (`docs/concepts/router.md`, what it is).
///
/// The tier always has a source. Each other source is `null` where the router did not choose that
/// part and took it as the session was found, and the account's is `null` as well where no order
/// of accounts is known, as in shadow mode before the person has listed accounts. A reason that
/// names no source of the account names no account. Serialised as
/// `{"harness":{"kind":"default"},"tier":{"kind":"rule","rule":"reviewers","project":"<id>"},
/// "downgraded_from":null,"account":{"kind":"priority"},"node":{"kind":"fit"},
/// "workspace":{"kind":"project"}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reason {
    /// What chose the harness, or `null` where the router took it as the session was found.
    pub harness: Option<HarnessSource>,
    /// What gave the tier.
    pub tier: TierSource,
    /// The tier that the source gave, where the run's budget lowered it to the placement's tier.
    /// That the placement's tier costs less is the router's rule, because the tiers have no order
    /// here.
    pub downgraded_from: Option<Tier>,
    /// What chose the account, or `null` where nothing did, as where no order of accounts is
    /// known. Beside no account, a source says how the account was determined where the account
    /// is not known, because no source has reported the account that the session runs on.
    pub account: Option<AccountSource>,
    /// What chose the node, or `null` where the router took it as the session was found.
    pub node: Option<NodeSource>,
    /// What chose the workspace, or `null` where the router took it as the session was found.
    pub workspace: Option<WorkspaceSource>,
}

impl Reason {
    /// Whether any part was kept from the generation before: the harness, the account, the node
    /// or the workspace. A first session has no generation before it, and keeps none.
    pub fn keeps_any(&self) -> bool {
        self.harness == Some(HarnessSource::Kept {})
            || self.account == Some(AccountSource::Kept {})
            || self.node == Some(NodeSource::Kept {})
            || self.workspace == Some(WorkspaceSource::Kept {})
    }
}

/// What chose the harness of a chosen placement.
///
/// A rule is named with the project whose routes declare it, or none for one of the
/// installation's own, as an actor that is a rule is ([`Actor`](crate::actor::Actor)): a pin of a
/// parent holds in its children beside the child's own rules, and a rule's name is unique only
/// within the project that declares it.
///
/// Serialised with its kind: `{"kind":"rule","rule":"<name>","project":"<id>"}`,
/// `{"kind":"template","template":"<name>"}`,
/// `{"kind":"workflow","workflow":"<name>","step":"<name>"}`, `{"kind":"swarm","swarm":"<name>"}`,
/// `{"kind":"default"}`, `{"kind":"fit"}`, `{"kind":"parent"}` or `{"kind":"kept"}`. A person
/// names no harness on any page, so no value says so. A kind without fields is an empty struct
/// variant, so that it refuses an unknown field as the others do.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum HarnessSource {
    /// A rule of the routes file that names a harness (`router.md`, rules).
    Rule {
        /// The rule.
        rule: RuleName,
        /// The project whose routes declare the rule, or `None` for a rule of the installation's
        /// own. It scopes the rule's name.
        project: Option<ProjectId>,
    },
    /// The agent rung of a template named the harness (`template.md`, the ladder).
    Template {
        /// The template.
        template: TemplateName,
    },
    /// A step of a workflow named the harness, as steps on different harnesses do (`workflow.md`,
    /// what is reused).
    Workflow {
        /// The workflow.
        workflow: WorkflowName,
        /// The step of the workflow.
        step: WorkflowStepName,
    },
    /// The member of a swarm named the harness, as a reviewer on another family does (`swarm.md`,
    /// the sketch).
    Swarm {
        /// The swarm.
        swarm: SwarmName,
    },
    /// The default harness of the routes file, where no rule named one (`router.md`, rules), as
    /// the default tier is [`TierSource::Default`].
    Default {},
    /// Only this harness has what the role needs, such as a blocking hook (`router.md`, the
    /// constraint capabilities).
    Fit {},
    /// An in-session worker shares its parent's harness (`agent.md`, two ways to host a worker).
    Parent {},
    /// The harness of the generation before was kept at a rotation (`rotation.md`, the decision).
    Kept {},
}

/// What chose the node of a chosen placement.
///
/// Serialised with its kind: `{"kind":"workflow","workflow":"<name>","step":"<name>"}`,
/// `{"kind":"fit"}`, `{"kind":"parent"}`, `{"kind":"kept"}` or
/// `{"kind":"person","person":"<id>"}`. The routes file names no node, so no rule chooses one. A
/// kind without fields is an empty struct variant, so that it refuses an unknown field as the
/// others do.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NodeSource {
    /// A step of a workflow named the node, as steps on different nodes do (`workflow.md`, what is
    /// reused).
    Workflow {
        /// The workflow.
        workflow: WorkflowName,
        /// The step of the workflow.
        step: WorkflowStepName,
    },
    /// The router chose among the nodes that hold the workspace, the harness, the profile and the
    /// routes the work needs (`router.md`, the constraint node).
    Fit {},
    /// An in-session worker shares its parent's node (`agent.md`, two ways to host a worker).
    Parent {},
    /// The node of the generation before was kept at a rotation (`rotation.md`, the decision).
    Kept {},
    /// The person named the node, as on a rotation by hand (`rotation.md`, when it fires).
    Person {
        /// The person.
        person: PersonId,
    },
}

/// What chose the workspace of a chosen placement.
///
/// Serialised with its kind: `{"kind":"project"}`, `{"kind":"made"}`, `{"kind":"parent"}` or
/// `{"kind":"kept"}`. A person names no workspace on any page, so no value says so. Each kind is an
/// empty struct variant, so that it refuses an unknown field, and a kind can gain a field in a
/// later version.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkspaceSource {
    /// The workspace that the project declares on the node, its checkout there (`project.md`, what
    /// it is).
    Project {},
    /// Hive made the workspace for this agent: a worktree where the work asks for one of its own,
    /// as for workers that edit in parallel, or a checkout where the work moved (`project.md`, how
    /// it fits).
    Made {},
    /// An in-session worker shares its parent's workspace (`agent.md`, two ways to host a worker).
    Parent {},
    /// The workspace of the generation before was kept at a rotation (`rotation.md`, the
    /// decision).
    Kept {},
}

/// What gave the tier of a chosen placement.
///
/// A rule, and the rule whose ladder escalated, is named with the project whose files declare it,
/// or none for one of the installation's own, as an actor that is a rule is
/// ([`Actor`](crate::actor::Actor)): a pin of a parent and a rule of the same name in the run's own
/// project both apply, and the placement says which of the two placed it.
///
/// Serialised with its kind: `{"kind":"rule","rule":"<name>","project":"<id>"}`,
/// `{"kind":"role","role":"<name>"}`, `{"kind":"template","template":"<name>"}`,
/// `{"kind":"workflow","workflow":"<name>","step":"<name>"}`, `{"kind":"default"}`,
/// `{"kind":"escalation","rule":"<name>","project":null}` or `{"kind":"person","person":"<id>"}`.
/// A kind without fields is an empty struct variant, so that it refuses an unknown field as the
/// others do.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TierSource {
    /// The first rule of the router that matched, a pin among them. The rule is named, so that
    /// each rule shows on every placement it caused.
    Rule {
        /// The rule.
        rule: RuleName,
        /// The project whose files declare the rule, or `None` for a rule of the installation's
        /// own. It scopes the rule's name.
        project: Option<ProjectId>,
    },
    /// The default tier of the agent's role, from the role's definition.
    Role {
        /// The role.
        role: RoleName,
    },
    /// A rung of a template named the tier, as the agent of a second opinion names `deep`.
    Template {
        /// The template.
        template: TemplateName,
    },
    /// A step of a workflow named the tier.
    Workflow {
        /// The workflow.
        workflow: WorkflowName,
        /// The step of the workflow.
        step: WorkflowStepName,
    },
    /// The project's default tier applied, the nearest one in the project tree. A project's tier
    /// for a role is such a default.
    Default {},
    /// The ladder of a rule: a check failed at the tier before, and the work is tried again one
    /// tier up. The rule is named, so that the escalation rate is measured per rule. A loop that
    /// escalates once before it gives up is such a rule.
    Escalation {
        /// The rule whose ladder it is.
        rule: RuleName,
        /// The project whose files declare the rule, or `None` for a rule of the installation's
        /// own. It scopes the rule's name.
        project: Option<ProjectId>,
    },
    /// The person named the tier, as on a rotation by hand.
    Person {
        /// The person.
        person: PersonId,
    },
}

/// What chose the account of a chosen placement.
///
/// Serialised with its kind: `{"kind":"priority"}`, `{"kind":"most_headroom"}`,
/// `{"kind":"kept"}`, `{"kind":"parent"}` or `{"kind":"person","person":"<id>"}`. The first two
/// are the two strategies of `docs/concepts/account.md`, `priority` and `most-headroom`, with the
/// hyphen written as an underscore as in every stored name. The answer to the question whether to
/// move between two subscriptions is a needs-you item of its own, and no source here. A kind
/// without fields is an empty struct variant, so that it refuses an unknown field as the others
/// do.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AccountSource {
    /// The strategy `priority`, the person's account order: the first account with headroom and a
    /// profile on the node.
    Priority {},
    /// The strategy `most-headroom`: the emptiest of the person's accounts, whatever the order.
    MostHeadroom {},
    /// The account of the generation before was kept, as cache affinity does at a rotation.
    Kept {},
    /// The parent's session: an in-session worker shares its parent's account.
    Parent {},
    /// The person named the account, as on a rotation by hand.
    Person {
        /// The person.
        person: PersonId,
    },
}

impl AccountSource {
    /// Whether the source chooses among the person's listed accounts, so that its account is one
    /// of them. A worker's parent and the generation before may run on an account known only by
    /// its fingerprint, or on one that is not known, because no source has reported the account
    /// that the session runs on.
    pub fn chooses_listed(&self) -> bool {
        matches!(
            self,
            Self::Priority {} | Self::MostHeadroom {} | Self::Person { .. }
        )
    }
}

/// The account of a placement: one the person listed, or only its fingerprint.
///
/// Serialised with its kind: `{"kind":"listed","account":"<id>"}` or
/// `{"kind":"fingerprint","fingerprint":"3f9a0c12b7e4d561"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AccountRef {
    /// An account of the person's own list, as when the session ran under one of its profiles.
    Listed {
        /// The account.
        account: AccountId,
    },
    /// An account known only by its fingerprint, such as one the person has not listed. The
    /// record of accounts says which listed account has this fingerprint.
    Fingerprint {
        /// The fingerprint.
        fingerprint: AccountFingerprint,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{
        account_ref, account_source, any_placement_fields, assert_covers, config, harness_source,
        kinds_without_fields, node_source, tier_source, workspace_source,
    };
    use proptest::prelude::*;

    const NODE: &str = "019af463-8f9b-7003-8203-040506070809";
    const WORKSPACE: &str = "019af463-8f9b-7001-8203-040506070809";
    const ACCOUNT: &str = "019af463-8f9b-7002-8203-040506070809";
    const LISTED: &str = r#"{"kind":"listed","account":"019af463-8f9b-7002-8203-040506070809"}"#;
    const PRINT: &str = r#"{"kind":"fingerprint","fingerprint":"3f9a0c12b7e4d561"}"#;
    const PROJECT: &str = "019af463-8f9b-7004-8203-040506070809";
    const BY_RULE: &str = r#"{"harness":null,"tier":{"kind":"rule","rule":"reviewers","project":null},"downgraded_from":null,"account":{"kind":"priority"},"node":null,"workspace":null}"#;

    fn chosen(account: &str, reason: &str) -> String {
        format!(
            r#"{{"kind":"chosen","harness":"claude-code","node":"{NODE}","workspace":"{WORKSPACE}","tier":"deep","model":"claude-opus-4-5","effort":"high","account":{account},"reason":{reason}}}"#
        )
    }

    fn observed(account: &str) -> String {
        format!(
            r#"{{"kind":"observed","harness":"claude-code","node":"{NODE}","workspace":"{WORKSPACE}","model":"claude-sonnet-4-5","effort":null,"account":{account}}}"#
        )
    }

    fn read(json: &str) -> Result<Placement, serde_json::Error> {
        serde_json::from_str(json)
    }

    fn reads_back(json: &str) -> Placement {
        let placement = read(json).unwrap();
        assert_eq!(serde_json::to_string(&placement).unwrap(), json);
        placement
    }

    fn reason(tier: &str, account: &str) -> String {
        format!(
            r#"{{"harness":null,"tier":{tier},"downgraded_from":null,"account":{account},"node":null,"workspace":null}}"#
        )
    }

    #[test]
    fn a_tier_is_written_as_its_name() {
        let tiers = [
            Tier::Deep,
            Tier::Standard,
            Tier::Fast,
            Tier::Bulk,
            Tier::Max,
        ];
        let json = serde_json::to_string(&tiers).unwrap();
        assert_eq!(json, r#"["deep","standard","fast","bulk","max"]"#);
        assert!(serde_json::from_str::<Tier>(r#""opus""#).is_err());
    }

    #[test]
    fn a_chosen_placement_is_written_with_its_reason() {
        let person = format!(r#"{{"kind":"person","person":"{ACCOUNT}"}}"#);
        let of_project = format!(r#"{{"kind":"rule","rule":"reviewers","project":"{PROJECT}"}}"#);
        let escalated =
            format!(r#"{{"kind":"escalation","rule":"mechanical","project":"{PROJECT}"}}"#);
        for tier in [
            r#"{"kind":"rule","rule":"reviewers","project":null}"#,
            &of_project,
            r#"{"kind":"role","role":"reviewer"}"#,
            r#"{"kind":"template","template":"second-opinion"}"#,
            r#"{"kind":"workflow","workflow":"phase","step":"review"}"#,
            r#"{"kind":"default"}"#,
            r#"{"kind":"escalation","rule":"mechanical","project":null}"#,
            &escalated,
            &person,
        ] {
            for account in [
                r#"{"kind":"priority"}"#,
                r#"{"kind":"most_headroom"}"#,
                &person,
            ] {
                let placement = reads_back(&chosen(LISTED, &reason(tier, account)));
                assert_eq!(placement.harness().as_str(), "claude-code");
                assert_eq!(placement.node(), NODE.parse().unwrap());
            }
        }
        let lowered = r#"{"harness":{"kind":"fit"},"tier":{"kind":"default"},"downgraded_from":"max","account":{"kind":"priority"},"node":{"kind":"fit"},"workspace":{"kind":"made"}}"#;
        reads_back(&chosen(LISTED, lowered));
    }

    #[test]
    fn a_reason_names_what_chose_each_part() {
        let person = format!(r#"{{"kind":"person","person":"{ACCOUNT}"}}"#);
        let workflow = r#"{"kind":"workflow","workflow":"phase","step":"review"}"#;
        let of_project = format!(r#"{{"kind":"rule","rule":"reviewers","project":"{PROJECT}"}}"#);
        let harnesses = [
            "null",
            r#"{"kind":"rule","rule":"reviewers","project":null}"#,
            &of_project,
            r#"{"kind":"template","template":"second-opinion"}"#,
            workflow,
            r#"{"kind":"swarm","swarm":"feature-delivery"}"#,
            r#"{"kind":"default"}"#,
            r#"{"kind":"fit"}"#,
            r#"{"kind":"parent"}"#,
            r#"{"kind":"kept"}"#,
        ];
        let nodes = [
            "null",
            workflow,
            r#"{"kind":"fit"}"#,
            r#"{"kind":"parent"}"#,
            r#"{"kind":"kept"}"#,
            &person,
        ];
        let workspaces = [
            "null",
            r#"{"kind":"project"}"#,
            r#"{"kind":"made"}"#,
            r#"{"kind":"parent"}"#,
            r#"{"kind":"kept"}"#,
        ];
        let reason = |harness: &str, node: &str, workspace: &str| {
            format!(
                r#"{{"harness":{harness},"tier":{{"kind":"default"}},"downgraded_from":null,"account":{{"kind":"parent"}},"node":{node},"workspace":{workspace}}}"#
            )
        };
        for harness in harnesses {
            reads_back(&chosen(PRINT, &reason(harness, "null", "null")));
        }
        for node in nodes {
            reads_back(&chosen(PRINT, &reason("null", node, "null")));
        }
        for workspace in workspaces {
            reads_back(&chosen(PRINT, &reason("null", "null", workspace)));
        }
        // No person chooses a harness or a workspace, and no rule chooses a node.
        for (harness, node, workspace) in [
            (person.as_str(), "null", "null"),
            (
                "null",
                r#"{"kind":"rule","rule":"reviewers","project":null}"#,
                "null",
            ),
            ("null", "null", person.as_str()),
        ] {
            let text = chosen(PRINT, &reason(harness, node, workspace));
            assert!(
                read(&text).is_err(),
                "a reason with the harness {harness}, the node {node} and the workspace {workspace} is read. No person chooses a harness or a workspace, and no rule chooses a node: keep the variants of HarnessSource, NodeSource and WorkspaceSource in src/placement/mod.rs as the router's page names them"
            );
        }
        // A reason without a source of the account names no account, as in shadow mode before
        // the person has listed accounts.
        let unordered = r#"{"harness":null,"tier":{"kind":"default"},"downgraded_from":null,"account":null,"node":null,"workspace":null}"#;
        reads_back(&chosen("null", unordered));
        for account in [LISTED, PRINT] {
            let fields = serde_json::from_str(&chosen(account, unordered)).unwrap();
            assert_eq!(
                Placement::new(fields),
                Err(SpineError::AccountWithoutSource),
                "a placement with the account {account} and no source of it is made. An account that the router chose says what chose it: hold that in Placement::check in src/placement/mod.rs and refuse a breach with SpineError::AccountWithoutSource"
            );
        }
        let keeps = |reason: &str| {
            let read = read(&chosen(PRINT, reason)).unwrap();
            read.reason().unwrap().keeps_any()
        };
        assert!(!keeps(&reason("null", "null", "null")));
        for kept in [
            reason(r#"{"kind":"kept"}"#, "null", "null"),
            reason("null", r#"{"kind":"kept"}"#, "null"),
            reason("null", "null", r#"{"kind":"kept"}"#),
            reason("null", "null", "null").replace(r#"{"kind":"parent"}"#, r#"{"kind":"kept"}"#),
        ] {
            assert!(keeps(&kept), "{kept}");
        }
        assert_eq!(read(&observed(PRINT)).unwrap().reason(), None);
    }

    #[test]
    fn a_chosen_placement_keeps_its_rules() {
        let place = |source: &str, account: &str, lowered_from: &str| {
            let reason = format!(
                r#"{{"harness":null,"tier":{{"kind":"default"}},"downgraded_from":{lowered_from},"account":{source},"node":null,"workspace":null}}"#
            );
            Placement::new(serde_json::from_str(&chosen(account, &reason)).unwrap())
        };
        for source in [r#"{"kind":"kept"}"#, r#"{"kind":"parent"}"#] {
            for account in [LISTED, PRINT, "null"] {
                assert!(place(source, account, "null").is_ok(), "{source} {account}");
            }
        }
        let person = format!(r#"{{"kind":"person","person":"{ACCOUNT}"}}"#);
        for source in [
            r#"{"kind":"priority"}"#,
            r#"{"kind":"most_headroom"}"#,
            &person,
        ] {
            for account in [PRINT, "null"] {
                let refused = Err(SpineError::AccountNotListed);
                assert_eq!(
                    place(source, account, "null"),
                    refused,
                    "{source} {account}"
                );
            }
        }
        let lowered_to_itself = place(r#"{"kind":"priority"}"#, LISTED, r#""deep""#);
        assert_eq!(lowered_to_itself, Err(SpineError::DowngradedToSame));
    }

    #[test]
    fn a_tier_is_lowered_to_another_and_never_to_max() {
        let tiers = ["deep", "standard", "fast", "bulk", "max"];
        let reason = |from: &str| {
            format!(
                r#"{{"harness":null,"tier":{{"kind":"default"}},"downgraded_from":{from},"account":{{"kind":"kept"}},"node":null,"workspace":null}}"#
            )
        };
        for tier in tiers {
            let at = |from: &str| {
                let json = chosen("null", &reason(from))
                    .replace(r#""tier":"deep""#, &format!(r#""tier":"{tier}""#));
                Placement::new(serde_json::from_str(&json).unwrap())
            };
            assert!(at("null").is_ok(), "{tier}");
            for from in tiers {
                let expected = if from == tier {
                    Err(SpineError::DowngradedToSame)
                } else if tier == "max" {
                    Err(SpineError::DowngradedToMax)
                } else {
                    Ok(())
                };
                let lowered = at(&format!(r#""{from}""#)).map(|_| ());
                assert_eq!(lowered, expected, "{tier} from {from}");
            }
        }
    }

    #[test]
    fn an_observed_placement_has_no_tier_and_may_lack_the_rest() {
        for account in [PRINT, LISTED, "null"] {
            reads_back(&observed(account));
        }
        let with_tier = observed(PRINT).replace(r#""model""#, r#""tier":"deep","model""#);
        assert!(read(&with_tier).is_err());
        let without_node = observed(PRINT).replace(&format!(r#""node":"{NODE}","#), "");
        assert!(read(&without_node).is_err());
    }

    #[test]
    fn a_chosen_placement_states_all_it_chose() {
        let json = chosen(LISTED, BY_RULE);
        for (part, without) in [
            ("node", &format!(r#""node":"{NODE}","#)),
            ("tier", &r#""tier":"deep","#.to_owned()),
            ("model", &r#""model":"claude-opus-4-5","#.to_owned()),
            ("reason", &format!(r#","reason":{BY_RULE}"#)),
        ] {
            assert!(read(&json.replace(without, "")).is_err(), "{part}");
        }
        let unnamed = json.replace(r#""kind":"rule","rule":"reviewers","#, r#""kind":"rule","#);
        assert!(read(&unnamed).is_err());
    }

    #[test]
    fn a_source_without_fields_refuses_an_unknown_field() {
        assert_eq!(kinds_without_fields::<TierSource>(), ["default"].into());
        assert_eq!(
            kinds_without_fields::<AccountSource>(),
            ["kept", "most_headroom", "parent", "priority"].into()
        );
        assert_eq!(
            kinds_without_fields::<HarnessSource>(),
            ["default", "fit", "kept", "parent"].into()
        );
        assert_eq!(
            kinds_without_fields::<NodeSource>(),
            ["fit", "kept", "parent"].into()
        );
        assert_eq!(
            kinds_without_fields::<WorkspaceSource>(),
            ["kept", "made", "parent", "project"].into()
        );
        assert_covers(tier_source());
        assert_covers(account_source());
        assert_covers(harness_source());
        assert_covers(node_source());
        assert_covers(workspace_source());
        assert_covers(account_ref());
        assert_covers(any_placement_fields());
    }

    #[test]
    fn a_dial_is_the_harness_spelling() {
        for text in [
            "claude-opus-4-5",
            "high",
            "gpt-5.1-codex",
            "us.anthropic.model-v1:0",
            "!~",
            &"x".repeat(128),
        ] {
            let setting = DialSetting::try_from(text.to_owned()).unwrap();
            assert_eq!(setting.as_str(), text);
        }
        for text in [
            "",
            "deep seek",
            &"x".repeat(129),
            "opus\u{202e}5",
            "\u{200b}high",
            "hoch\u{ad}",
            "élevé",
            "high\u{7f}",
            "high\u{e0041}",
        ] {
            assert_eq!(
                DialSetting::try_from(text.to_owned()),
                Err(DialError),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_dial_is_made_from_what_the_harness_reported() {
        for (text, stored) in [
            ("claude-opus-4-5", "claude-opus-4-5"),
            ("deep seek", "deep%20seek"),
            ("élevé", "%C3%A9lev%C3%A9"),
            ("50%", "50%25"),
        ] {
            let setting = DialSetting::from_reported(text).unwrap();
            assert_eq!(setting.as_str(), stored, "{text:?}");
            assert_eq!(setting.reported(), text, "{text:?}");
        }
        assert_eq!(DialSetting::from_reported(""), Err(DialError));
        assert!(DialSetting::from_reported(&"x".repeat(128)).is_ok());
        assert!(DialSetting::from_reported(&"%".repeat(43)).is_err());
        let lone = DialSetting::try_from("%".to_owned()).unwrap();
        assert_eq!(lone.reported(), "%");
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn a_dial_from_any_text_reads_back_and_shows_the_text(text in crate::strategy::reported_text()) {
            if let Ok(setting) = DialSetting::from_reported(&text) {
                let json = serde_json::to_string(&setting).unwrap();
                prop_assert_eq!(&serde_json::from_str::<DialSetting>(&json).unwrap(), &setting);
                prop_assert_eq!(setting.reported(), text.as_str());
            }
        }

        #[test]
        fn reading_a_placement_keeps_its_rules(fields in any_placement_fields()) {
            let read = read(&serde_json::to_string(&fields).unwrap());
            match Placement::new(fields) {
                Ok(placement) => prop_assert_eq!(read.unwrap(), placement),
                Err(_) => prop_assert!(read.is_err()),
            }
        }
    }
}
