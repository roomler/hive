//! The plan of a run, which the agents of the work start from (`docs/concepts/planner.md`).
//!
//! The planner prepares a plan between the trigger and the first placement, before the first agent
//! of the work starts: the brief, the shape, the inputs, what the run will need and an estimate. Who approves
//! it follows from what happened on the way: nobody when nothing was asked, assumed or drafted, a
//! person or a standing rule when a line of the brief or an input was asked or assumed, and always
//! a person when a shape was drafted or the estimate is over the budget or over a threshold the
//! person set. A run has one plan; an edit before approval replaces it.
//!
//! The leaf types, which the events of the family plan carry as facts: the plan as proposed,
//! without its decision ([`ProposedPlan`]), with its [`BriefLine`]s, [`ShapeSource`] and
//! [`DefinitionVersion`], [`Input`]s, [`Need`]s and [`Estimate`]; and the [`Verdict`] of a
//! decision.
//!
//! The record: [`Plan`] is the plan as the events so far leave it, built from the proposed plan and
//! the [`PlanDecision`], the part that the decision fills in. In an event of a decision, who
//! decided and when are the envelope's actor and time, and the actor is read through
//! [`Decider`]. The record refuses only what no single event may say. A decision that does not
//! fit the plan, such as an approval while a need is not ready, is listed by
//! [`Plan::contradictions`], and checked before the decision is written by
//! [`ProposedPlan::admits`].

use core::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::body::BodyRef;
use crate::check::checked_by;
use crate::decider::Decider;
use crate::id::{ExternalId, RunId};
use crate::name::define_name;
use crate::spine::Shape;
use crate::time::Timestamp;

mod estimate;
mod need;

pub use estimate::{Estimate, EstimateRange, RangeError};
pub use need::{ConnectorName, Need, NeedKind};

define_name! {
    /// The name of an input of a run, such as `episode` or `publish_at`.
    InputName
}

checked_by! {
    /// The plan of a run as the planner proposed it, without its decision. A leaf type: the facts
    /// that the events of the family plan carry.
    ///
    /// A matched swarm or workflow names the version of its definition, one agent names none, and
    /// a drafted shape refers to its draft. The inputs are sorted by name, each name once.
    /// Serialised as its fields,
    /// `{"brief":[...],"shape":{"kind":"workflow","workflow":"episode"},"source":{"kind":"matched","version":"14"},"inputs":[{"name":"episode","origin":"request","value":"sha256:..."}],"needs":[...],"estimate":{"kind":"no_history"},"over_budget":false,"over_threshold":false}`.
    ProposedPlan(ProposedPlanFields) = "ProposedPlanFields", PlanError
}

/// The fields of a proposed plan, as they are written. [`ProposedPlan::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProposedPlanFields {
    /// The brief, line by line. The open points of the plan are its lines assumed instead of asked.
    /// These lines are the source of the brief: the body that `agent.started` names is composed
    /// from them and never read back.
    pub brief: Vec<BriefLine>,
    /// One agent, a swarm or a workflow.
    pub shape: Shape,
    /// Whether the shape was matched to a definition or drafted.
    pub source: ShapeSource,
    /// What the run starts with, by name, such as `episode = 8`, each with where it came from. The
    /// values are bodies until the definitions give inputs types of their own.
    pub inputs: Vec<Input>,
    /// What the run will use, each checked by preflight.
    pub needs: Vec<Need>,
    /// Cost and time, from earlier runs of the same definition.
    pub estimate: Estimate,
    /// Whether preflight found the estimate over the budget. It is a fact of its own beside a
    /// needs-you item of the kind `budget`: this is an estimate over the budget before the run,
    /// and that item a budget reached during the run, so neither stands for the other.
    pub over_budget: bool,
    /// Whether preflight found the estimate over a threshold the person set, below the budget, at
    /// which the person approves.
    pub over_threshold: bool,
}

impl ProposedPlanFields {
    /// The rules of a proposed plan: the version of a definition, and the inputs once each.
    fn check(&self) -> Result<(), PlanError> {
        let one_agent = matches!(self.shape, Shape::OneAgent {});
        if matches!(&self.source, ShapeSource::Matched { version } if version.is_some() == one_agent)
        {
            return Err(PlanError::Version);
        }
        if !self
            .inputs
            .windows(2)
            .all(|pair| pair[0].name < pair[1].name)
        {
            return Err(PlanError::Inputs);
        }
        Ok(())
    }
}

impl ProposedPlan {
    /// Who approves the plan, by what happened on the way (`planner.md`, Approval): the person
    /// where the shape was drafted or the estimate is over the budget or a threshold, the person or
    /// a standing rule where a line of the brief or an input was asked or assumed, and nobody
    /// otherwise.
    pub fn approver(&self) -> Approver {
        let drafted = matches!(self.source, ShapeSource::Drafted { .. });
        let asked = self
            .brief
            .iter()
            .map(|line| line.origin)
            .chain(self.inputs.iter().map(|input| input.origin))
            .any(Origin::asked_or_assumed);
        if drafted || self.over_budget || self.over_threshold {
            Approver::Person
        } else if asked {
            Approver::PersonOrRule
        } else {
            Approver::Nobody
        }
    }

    /// The check before the decision: whether a decision may be taken on this plan. A plan is
    /// approved, as it is or as edited, only when every need is ready, and a standing rule does
    /// not decide what only the person approves. The daemon calls it before it writes the event of
    /// a decision, and refuses the decision where it fails.
    pub fn admits(&self, decision: &PlanDecision) -> Result<(), PlanError> {
        if decision.verdict != Verdict::Rejected && self.needs.iter().any(|need| !need.ready) {
            return Err(PlanError::NotReady);
        }
        if decision.by.is_rule() && self.approver() == Approver::Person {
            return Err(PlanError::PersonOnly);
        }
        Ok(())
    }
}

/// The plan of a run. The record, as the module says: the plan as proposed, and the decision on
/// it.
///
/// Serialised as `{"run":"<id>","proposed":{...},"decision":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// The run the plan is for.
    pub run: RunId,
    /// The plan as proposed.
    pub proposed: ProposedPlan,
    /// The decision on the plan, or `None` while there is none or none is needed.
    pub decision: Option<PlanDecision>,
}

impl Plan {
    /// What the decision says against the plan it decides: an approval while a need is not ready,
    /// and a standing rule's decision on a plan that only the person approves. Empty where they
    /// agree, and while there is no decision.
    pub fn contradictions(&self) -> Vec<PlanContradiction> {
        let Some(decision) = &self.decision else {
            return Vec::new();
        };
        let mut found = Vec::new();
        let ready = self.proposed.needs.iter().all(|need| need.ready);
        if decision.verdict != Verdict::Rejected && !ready {
            found.push(PlanContradiction::NotReady);
        }
        if decision.by.is_rule() && self.proposed.approver() == Approver::Person {
            found.push(PlanContradiction::PersonOnly);
        }
        found
    }
}

/// What a decision says against the plan it decides. [`Plan::contradictions`] lists them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlanContradiction {
    /// The plan was approved while a need was not ready.
    NotReady,
    /// A standing rule decided a plan that only the person approves.
    PersonOnly,
}

/// Who approves a plan.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Approver {
    /// Nobody: the plan is recorded and the first agent of the work starts.
    Nobody,
    /// The person, or a standing rule for this kind of run.
    PersonOrRule,
    /// The person, always.
    Person,
}

/// One line of a brief: under which heading, where it came from, and its text as a body. A leaf
/// type.
///
/// The lines of the plan are the source of the brief. The body that `agent.started` names for the
/// root agent is composed from them, and is never read back to learn the brief. Serialised as
/// `{"part":"goal","origin":"request","text":"sha256:..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BriefLine {
    /// The heading.
    pub part: BriefPart,
    /// Where the line came from.
    pub origin: Origin,
    /// The line.
    pub text: BodyRef,
}

/// The five headings of a brief. Serialised as `"goal"`, `"scope"`, `"constraint"`, `"done"` (the
/// definition of done) or `"reference"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BriefPart {
    /// The goal.
    Goal,
    /// The scope.
    Scope,
    /// A constraint.
    Constraint,
    /// The definition of done.
    Done,
    /// A reference.
    Reference,
}

/// Where a line of a brief or an input came from. Serialised as `"request"`, `"file"`,
/// `"knowledge_base"`, `"answer"` or `"assumption"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// The request, or the trigger's own inputs, such as those a schedule or a ticket label
    /// states.
    Request,
    /// A file.
    File,
    /// The knowledge base, including an answer given before and on record.
    KnowledgeBase,
    /// An answer of this plan's interview.
    Answer,
    /// An assumption made instead of a question.
    Assumption,
}

impl Origin {
    /// Whether the line or the input was asked or assumed in this plan.
    fn asked_or_assumed(self) -> bool {
        matches!(self, Self::Answer | Self::Assumption)
    }
}

/// Whether a shape was matched to a definition or drafted. A leaf type.
///
/// Serialised as `{"kind":"matched","version":"14"}` or `{"kind":"drafted","draft":"sha256:..."}`.
/// One agent has no definition, and is matched with `"version":null`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ShapeSource {
    /// Code matched a definition, as the request or the trigger named it.
    Matched {
        /// The version of the definition, or `None` for one agent.
        version: Option<DefinitionVersion>,
    },
    /// The planner's agent drafted the shape and its steps.
    Drafted {
        /// The draft, as a body.
        draft: BodyRef,
    },
}

/// The version of a definition, such as a workflow, a swarm or a template, as the place that keeps
/// the definition names it. A leaf type, which the event of a template that ran uses as well.
///
/// It is opaque: `14` and a content hash are both versions, and the block that builds the
/// definitions decides what is written in it. It is no counter, which two homes or two branches
/// could both give out. It is as strict as an [`ExternalId`]: 1 to 256 characters of printable
/// text without spaces. Serialised as the text, `"14"`.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct DefinitionVersion(ExternalId);

impl DefinitionVersion {
    /// The version, from the text the place of the definition gives.
    pub fn new(text: ExternalId) -> Self {
        Self(text)
    }

    /// The version as text.
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// One input a run starts with: its name, where its value came from, and the value, as a body. A
/// leaf type.
///
/// An input asked in the interview or assumed instead counts for who approves the plan as a line
/// of the brief does. Serialised as `{"name":"episode","origin":"request","value":"sha256:..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Input {
    /// The name.
    pub name: InputName,
    /// Where the value came from.
    pub origin: Origin,
    /// The value, as a body.
    pub value: BodyRef,
}

checked_by! {
    /// A decision on a plan: who, when, and what. The part of the record [`Plan`] that the
    /// decision fills in.
    ///
    /// A plan is edited by a person only, because a rule edits nothing. Serialised as
    /// `{"by":{"kind":"person","person":"<id>"},"at":"...","verdict":"approved"}`.
    PlanDecision(PlanDecisionFields) = "PlanDecisionFields", PlanError
}

/// The fields of a decision on a plan, as they are written. [`PlanDecision::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanDecisionFields {
    /// A person, or a standing rule.
    pub by: Decider,
    /// When.
    pub at: Timestamp,
    /// What.
    pub verdict: Verdict,
}

impl PlanDecisionFields {
    /// The rule of a decision: a rule does not edit.
    fn check(&self) -> Result<(), PlanError> {
        if self.by.is_rule() && self.verdict == Verdict::Edited {
            Err(PlanError::RuleEdits)
        } else {
            Ok(())
        }
    }
}

/// What a decision on a plan was. A leaf type. Serialised as `"approved"`, `"edited"` (approved
/// after an edit) or `"rejected"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Approved as it is.
    Approved,
    /// Edited, and approved as edited.
    Edited,
    /// Rejected: no agent of the work starts, and the run ends as `not_started`.
    Rejected,
}

/// A rule of a plan that a value breaks, or a decision that the check before it refuses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlanError {
    /// A matched swarm or workflow with no version, or one agent with one.
    Version,
    /// Inputs out of the order of their names, or one name twice.
    Inputs,
    /// A standing rule's decision that edits the plan.
    RuleEdits,
    /// A plan approved while a need is not ready.
    NotReady,
    /// A standing rule's decision on a plan that only the person approves: drafted, or over the
    /// budget or a threshold.
    PersonOnly,
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Version => "a matched swarm or workflow names its version, one agent none",
            Self::Inputs => "inputs are sorted by name, each name once",
            Self::RuleEdits => "a plan is edited by a person, never by a rule",
            Self::NotReady => "a plan is approved when every need is ready",
            Self::PersonOnly => {
                "a drafted plan, or one over the budget or a threshold, is approved by the person"
            }
        })
    }
}

impl std::error::Error for PlanError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{
        any_plan_decision_fields, any_proposed_plan_fields, assert_covers, config,
        kinds_without_fields, shape_source,
    };
    use proptest::prelude::*;

    const RUN: &str = "019af463-8f9b-7001-8203-040506070809";
    const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a0";

    fn proposed(origin: &str, source: &str, ready: bool) -> String {
        format!(
            r#"{{"brief":[{{"part":"goal","origin":"request","text":"{BODY}1"}},{{"part":"scope","origin":"{origin}","text":"{BODY}2"}}],"shape":{{"kind":"workflow","workflow":"episode"}},"source":{source},"inputs":[{{"name":"episode","origin":"request","value":"{BODY}4"}},{{"name":"publish_at","origin":"knowledge_base","value":"{BODY}5"}}],"needs":[{{"need":{{"kind":"connector","connector":"gpu-rental"}},"ready":true}},{{"need":{{"kind":"route","from":"{RUN}","connector":"video-platform"}},"ready":{ready}}}],"estimate":{{"kind":"history","runs":6,"cost":[150000000,230000000],"time":[36000000,46800000]}},"over_budget":false,"over_threshold":false}}"#
        )
    }

    fn plan(origin: &str, source: &str, ready: bool, decision: &str) -> String {
        format!(
            r#"{{"run":"{RUN}","proposed":{},"decision":{decision}}}"#,
            proposed(origin, source, ready)
        )
    }

    const MATCHED: &str = r#"{"kind":"matched","version":"14"}"#;
    const PERSON: &str = r#"{"by":{"kind":"person","person":"019af463-8f9b-7001-8203-040506070809"},"at":"2026-12-06T15:25:00.000Z","verdict":"approved"}"#;
    const RULE: &str = r#"{"by":{"kind":"rule","rule":"episode-as-planned","project":null},"at":"2026-12-06T15:25:00.000Z","verdict":"approved"}"#;

    fn fields(json: &str) -> ProposedPlanFields {
        serde_json::from_str(json).unwrap()
    }

    fn read(json: &str) -> Plan {
        serde_json::from_str(json).unwrap()
    }

    fn decision(json: &str) -> PlanDecision {
        serde_json::from_str(json).unwrap()
    }

    fn drafted() -> String {
        format!(r#"{{"kind":"drafted","draft":"{BODY}3"}}"#)
    }

    #[test]
    fn a_plan_is_written_as_proposed_and_decided() {
        let json = plan("assumption", MATCHED, true, PERSON);
        let read = read(&json);
        assert_eq!(serde_json::to_string(&read).unwrap(), json);
        assert_eq!(read.contradictions(), []);
        // The proposed plan holds no decision, so an event that proposes a plan cannot decide it.
        let mut with_decision = proposed("request", MATCHED, true);
        with_decision.pop();
        with_decision.push_str(r#","decision":null}"#);
        assert!(serde_json::from_str::<ProposedPlan>(&with_decision).is_err());
        let words = r#"["goal","scope","constraint","done","reference"]"#;
        let parts: Vec<BriefPart> = serde_json::from_str(words).unwrap();
        assert_eq!(serde_json::to_string(&parts).unwrap(), words);
        let words = r#"["request","file","knowledge_base","answer","assumption"]"#;
        let origins: Vec<Origin> = serde_json::from_str(words).unwrap();
        assert_eq!(serde_json::to_string(&origins).unwrap(), words);
        assert_eq!(kinds_without_fields::<ShapeSource>(), ["matched"].into());
        assert_covers(shape_source());
    }

    #[test]
    fn who_approves_follows_what_happened() {
        let approver = |origin, source: &str| {
            ProposedPlan::new(fields(&proposed(origin, source, true)))
                .unwrap()
                .approver()
        };
        assert_eq!(approver("request", MATCHED), Approver::Nobody);
        assert_eq!(approver("knowledge_base", MATCHED), Approver::Nobody);
        assert_eq!(approver("answer", MATCHED), Approver::PersonOrRule);
        assert_eq!(approver("assumption", MATCHED), Approver::PersonOrRule);
        assert_eq!(approver("request", &drafted()), Approver::Person);
        for (over_budget, over_threshold) in [(true, false), (false, true), (true, true)] {
            let over = ProposedPlanFields {
                over_budget,
                over_threshold,
                ..fields(&proposed("request", MATCHED, true))
            };
            assert_eq!(
                ProposedPlan::new(over).unwrap().approver(),
                Approver::Person,
                "a plan over the budget ({over_budget}) or a threshold ({over_threshold}) is approved by nobody or a rule. The person approves both: hold that in ProposedPlan::approver in src/plan/mod.rs"
            );
        }
    }

    #[test]
    fn an_input_asked_or_assumed_counts_as_a_line_of_the_brief_does() {
        let with_input = |origin: &str| {
            let json = proposed("request", MATCHED, true).replace(
                r#""origin":"knowledge_base""#,
                &format!(r#""origin":"{origin}""#),
            );
            ProposedPlan::new(fields(&json)).unwrap()
        };
        for origin in ["request", "file", "knowledge_base"] {
            assert_eq!(with_input(origin).approver(), Approver::Nobody, "{origin}");
        }
        for origin in ["answer", "assumption"] {
            assert_eq!(
                with_input(origin).approver(),
                Approver::PersonOrRule,
                "a plan whose input came from an {origin} is approved by nobody. An input asked or assumed counts for who approves as a line of the brief does: hold that in ProposedPlan::approver in src/plan/mod.rs"
            );
        }
        let json = with_input("assumption");
        let written = serde_json::to_string(&json).unwrap();
        assert!(written.contains(r#"{"name":"publish_at","origin":"assumption","value":"#));
        let no_origin = proposed("request", MATCHED, true)
            .replace(r#""origin":"request","value""#, r#""value""#);
        assert!(serde_json::from_str::<ProposedPlan>(&no_origin).is_err());
    }

    #[test]
    fn a_rule_decides_only_where_a_rule_may() {
        let check = |origin, source: &str, over_budget, by: &str| {
            let plan = ProposedPlanFields {
                over_budget,
                ..fields(&proposed(origin, source, true))
            };
            ProposedPlan::new(plan).unwrap().admits(&decision(by))
        };
        assert_eq!(check("assumption", MATCHED, false, RULE), Ok(()));
        let person_only = Err(PlanError::PersonOnly);
        assert_eq!(check("assumption", &drafted(), false, RULE), person_only);
        assert_eq!(check("request", MATCHED, true, RULE), person_only);
        assert_eq!(check("request", &drafted(), true, PERSON), Ok(()));
        let over_threshold = ProposedPlanFields {
            over_threshold: true,
            ..fields(&proposed("assumption", MATCHED, true))
        };
        let over_threshold = ProposedPlan::new(over_threshold).unwrap();
        assert_eq!(
            over_threshold.admits(&decision(RULE)),
            person_only,
            "a standing rule's approval of a plan over a threshold is admitted. The person approves it: hold that in ProposedPlan::approver in src/plan/mod.rs, which ProposedPlan::admits reads"
        );
        assert_eq!(over_threshold.admits(&decision(PERSON)), Ok(()));
        // A decision that a rule took where only the person approves is held and listed.
        let held = read(&plan("assumption", &drafted(), true, RULE));
        assert_eq!(held.contradictions(), [PlanContradiction::PersonOnly]);
        let by_person = read(&plan("assumption", &drafted(), true, PERSON));
        assert_eq!(by_person.contradictions(), []);
    }

    #[test]
    fn a_plan_is_approved_only_when_every_need_is_ready() {
        let not_ready = ProposedPlan::new(fields(&proposed("request", MATCHED, false))).unwrap();
        assert_eq!(
            not_ready.admits(&decision(PERSON)),
            Err(PlanError::NotReady)
        );
        let edited = PERSON.replace("approved", "edited");
        assert_eq!(
            not_ready.admits(&decision(&edited)),
            Err(PlanError::NotReady)
        );
        let rejected = PERSON.replace("approved", "rejected");
        assert_eq!(not_ready.admits(&decision(&rejected)), Ok(()));
        // A late preflight result: the approval came before the need was found not ready.
        let held = read(&plan("request", MATCHED, false, PERSON));
        assert_eq!(held.contradictions(), [PlanContradiction::NotReady]);
        assert_eq!(
            read(&plan("request", MATCHED, false, &rejected)).contradictions(),
            []
        );
        assert_eq!(
            read(&plan("request", MATCHED, false, "null")).contradictions(),
            []
        );
        let both = read(&plan("assumption", &drafted(), false, RULE));
        assert_eq!(
            both.contradictions(),
            [PlanContradiction::NotReady, PlanContradiction::PersonOnly]
        );
    }

    #[test]
    fn a_plan_is_edited_by_a_person_and_never_by_a_rule() {
        let edits = RULE.replace("approved", "edited");
        assert!(serde_json::from_str::<PlanDecision>(&edits).is_err());
        let fields = decision(RULE).into_fields();
        let edited = PlanDecisionFields {
            verdict: Verdict::Edited,
            ..fields.clone()
        };
        assert_eq!(PlanDecision::new(edited), Err(PlanError::RuleEdits));
        for verdict in ["approved", "rejected"] {
            assert!(
                serde_json::from_str::<PlanDecision>(&RULE.replace("approved", verdict)).is_ok()
            );
        }
        assert!(
            serde_json::from_str::<PlanDecision>(&PERSON.replace("approved", "edited")).is_ok()
        );
        let schedule = RULE.replace(
            r#"{"kind":"rule","rule""#,
            r#"{"kind":"schedule","schedule""#,
        );
        assert!(serde_json::from_str::<PlanDecision>(&schedule).is_err());
    }

    #[test]
    fn a_matched_definition_names_its_version_as_text() {
        let unversioned = r#"{"kind":"matched","version":null}"#;
        let json = proposed("request", unversioned, true);
        assert_eq!(
            ProposedPlan::new(fields(&json)).err(),
            Some(PlanError::Version)
        );
        let one_agent = ProposedPlanFields {
            shape: Shape::OneAgent {},
            ..fields(&json)
        };
        assert!(ProposedPlan::new(one_agent.clone()).is_ok());
        let versioned = ProposedPlanFields {
            source: serde_json::from_str(MATCHED).unwrap(),
            ..one_agent
        };
        assert_eq!(ProposedPlan::new(versioned).err(), Some(PlanError::Version));
        let hash = r#"{"kind":"matched","version":"9f86d081884c7d65"}"#;
        assert!(serde_json::from_str::<ShapeSource>(hash).is_ok());
        for broken in [
            r#"{"kind":"matched","version":14}"#,
            r#"{"kind":"matched","version":""}"#,
            r#"{"kind":"matched","version":"v 14"}"#,
        ] {
            assert!(
                serde_json::from_str::<ShapeSource>(broken).is_err(),
                "{broken}"
            );
        }
        let version: DefinitionVersion = serde_json::from_str(r#""14""#).unwrap();
        assert_eq!(version.as_str(), "14");
    }

    #[test]
    fn a_plan_holds_its_inputs_by_name_once_each() {
        let json = proposed("request", MATCHED, true);
        assert!(serde_json::from_str::<ProposedPlan>(&json).is_ok());
        let swapped = json
            .replace(r#""name":"episode""#, r#""name":"x""#)
            .replace(r#""name":"publish_at""#, r#""name":"episode""#)
            .replace(r#""name":"x""#, r#""name":"publish_at""#);
        let twice = json.replace(r#""name":"publish_at""#, r#""name":"episode""#);
        for broken in [swapped, twice] {
            assert_eq!(
                ProposedPlan::new(fields(&broken)).err(),
                Some(PlanError::Inputs),
                "{broken}"
            );
        }
        let none = ProposedPlanFields {
            inputs: vec![],
            ..fields(&json)
        };
        assert!(ProposedPlan::new(none).is_ok());
        assert!(
            serde_json::from_str::<ProposedPlan>(&json.replace("publish_at", "Publish At"))
                .is_err()
        );
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn reading_a_proposed_plan_keeps_its_rules(fields in any_proposed_plan_fields()) {
            let read = serde_json::from_str::<ProposedPlan>(&serde_json::to_string(&fields).unwrap());
            match ProposedPlan::new(fields) {
                Ok(plan) => prop_assert_eq!(read.unwrap(), plan),
                Err(_) => prop_assert!(read.is_err()),
            }
        }

        #[test]
        fn reading_a_decision_keeps_its_rule(fields in any_plan_decision_fields()) {
            let read = serde_json::from_str::<PlanDecision>(&serde_json::to_string(&fields).unwrap());
            match PlanDecision::new(fields) {
                Ok(decision) => prop_assert_eq!(read.unwrap(), decision),
                Err(_) => prop_assert!(read.is_err()),
            }
        }

        #[test]
        fn a_decision_that_is_admitted_leaves_no_contradiction(
            fields in any_proposed_plan_fields(),
            decision in any_plan_decision_fields(),
        ) {
            let (Ok(proposed), Ok(decision)) =
                (ProposedPlan::new(fields), PlanDecision::new(decision))
            else {
                return Ok(());
            };
            let admitted = proposed.admits(&decision).is_ok();
            let plan = Plan { run: RUN.parse().unwrap(), proposed, decision: Some(decision) };
            let json = serde_json::to_string(&plan).unwrap();
            prop_assert_eq!(serde_json::from_str::<Plan>(&json).unwrap(), plan.clone());
            prop_assert_eq!(plan.contradictions().is_empty(), admitted);
        }
    }
}
