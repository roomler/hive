//! The analysis family: a finding was recorded, a proposal was made, a proposal was decided
//! (`docs/concepts/analyser.md`, `docs/concepts/optimizer.md`).
//!
//! A finding is recorded by a detector, which is a rule and the actor, or by the diagnosis, which
//! is the envelope's agent and names no actor. With no actor, the envelope's agent found it, so an
//! envelope that names no agent, as for a finding over many runs, names the rule that found it, and
//! a detector's envelope names no agent: the envelope says who found it, and the data whom it
//! concerns. A proposal is made the same way. A proposal is
//! decided by a person only, read through [`PersonDecider`]: neither an agent nor a standing rule
//! can make a change. That a proposal names findings on record, that a decision names a proposal
//! on record, and that a revert names an accepted proposal span two events, and are the findings
//! of a projection. Only Hive writes these kinds, and none of them has a key.

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::kind::{read_kind, sealed};
use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::actor::Actor;
use crate::body::BodyRef;
use crate::cost::{Count, Money};
use crate::decider::PersonDecider;
use crate::finding::{
    FailureClass, Finder, Finding, FindingId, ProposalDecision, ProposalDecisionFields, ProposalId,
    ProposalVerdict, ProposedChange, ProposedChangeFields, StepRef, Target, Topic,
};
use crate::id::{AgentId, ExternalId, ProjectId, RunId, WorkspaceId};
use crate::spine::AgentRole;

/// Who may record a finding or make a proposal: a detector, which is a rule, in an envelope that
/// names no agent, or with no actor the envelope's agent that diagnosed it, which an envelope with
/// no agent does not have. A rule in an envelope with an agent is too deep, since the envelope says
/// who found it and the data whom it concerns. It says who it was: the detector with the project
/// that declares it, or the diagnosis.
fn by_rule_or_agent(event: &EventFields) -> Result<Finder, EventError> {
    match (&event.actor, event.agent) {
        (Some(Actor::Rule { .. }), Some(_)) => Err(EventError::TooDeep),
        (Some(Actor::Rule { project, .. }), None) => Ok(Finder::Detector { project: *project }),
        (None, Some(_)) => Ok(Finder::Diagnosis),
        (None, None) => Err(EventError::NoActor),
        (Some(_), _) => Err(EventError::Actor),
    }
}

/// `analysis.finding_recorded`: a fact from one run or from several, with its evidence.
///
/// The data is the finding, a leaf type of the finding module. It belongs to the run it is about,
/// or, for a finding over several runs, names them in its data, two or more, ascending and each
/// once. Only the diagnosis over many runs, in a run of its own, names one run in its data, which
/// is not the envelope's: a detector's finding about one run sits in it and names none, and a
/// finding in an envelope with no run names two or more, or none. The actor is none or a rule: the
/// detector that found it, a rule, whose envelope names no agent, and none for a finding of the
/// diagnosis, the envelope's agent. The agent that a finding concerns is in its data.
///
/// In its second version a finding holds the numbers and the events it rests on, how many events
/// it rests on in all and what it is about by the name a harness gave it, and its two bodies are
/// optional, so that a detector records a finding that the store keeps no body of. The first
/// version, with its two bodies and nothing of the rest, is read through the upcast as a finding
/// that holds no number and no event and a count of 0, since it counted none. Serialised as
/// `{"id":"<id>","about":"cost","class":null,"step":null,"role":null,"agent":null,"runs":[],"numbers":[{"name":"share","value":{"kind":"share","share":420000}}],"events":["<id>"],"rests_on":1,"subject":null,"statement":null,"evidence":null}`.
impl Kind for Finding {
    const NAME: &'static str = "analysis.finding_recorded";
    const VERSION: Version = match Version::new(2) {
        Some(version) => version,
        None => Version::FIRST,
    };
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    /// A detector or the diagnosis found it, its runs keep [`Finding::rules`], and what it rests
    /// on keeps [`Finding::evidence`].
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let by = by_rule_or_agent(event)?;
        self.rules(event.run, by).map_err(EventError::Finding)?;
        self.evidence().map_err(EventError::Finding)
    }

    /// The first version: the finding with its two bodies, no number, no event, a count of 0
    /// events, since it counted none, and about no outside name.
    fn upcast(version: Version, data: &RawValue) -> Result<Self, EventError> {
        let old: FindingV1 = read_kind(version, data)?;
        Ok(Self {
            id: old.id,
            about: old.about,
            class: old.class,
            step: old.step,
            role: old.role,
            agent: old.agent,
            runs: old.runs,
            numbers: Vec::new(),
            events: Vec::new(),
            rests_on: Count::ZERO,
            subject: None,
            statement: Some(old.statement),
            evidence: Some(old.evidence),
        })
    }
}

/// The first version of `analysis.finding_recorded`, which the reader brings up to the second
/// through its upcast and which this build never writes: the finding with the fact in words and the
/// numbers in words as bodies, both of them always there. Serialised as
/// `{"id":"<id>","about":"cost","class":null,"step":null,"role":null,"agent":null,"runs":[],"statement":"sha256:...","evidence":"sha256:..."}`.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct FindingV1 {
    id: FindingId,
    about: Topic,
    class: Option<FailureClass>,
    step: Option<StepRef>,
    role: Option<AgentRole>,
    agent: Option<AgentId>,
    #[schemars(extend("uniqueItems" = true))]
    runs: Vec<RunId>,
    statement: BodyRef,
    evidence: BodyRef,
}

// The list names the second version alone, so the first says by hand that it is of the list.
impl sealed::Listed for FindingV1 {}

impl Kind for FindingV1 {
    const NAME: &'static str = "analysis.finding_recorded";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;
}

/// `analysis.proposal_made`: a change to a definition was proposed, as a diff.
///
/// The data is the change as proposed, a leaf type of the finding module, with the findings behind
/// it, the effect expected, and the saving per day it names. The actor is none or a rule: the
/// detector that made it, a rule, whose envelope names no agent, and none for a proposal of the
/// diagnosis, the envelope's agent.
///
/// A proposal can name two projects, and they are two facts. The project of the actor says whose
/// detector made it, and the proposal's project says where it is listed. They can differ, since a
/// detector is inherited down the tree and a proposal can move a fact to a parent. A proposal that
/// names no project, for the person's own file, is made by a detector of the installation's own
/// ([`made_by`](crate::finding::ProposedChangeFields::made_by)).
///
/// The second version adds the repository of the file, since a project can span several and the diff
/// names the path below the root of one. A proposal is written in the lowest version that holds it: one
/// that names no repository in the first, byte for byte as before the second, and one that names it in
/// the second. Serialised as its fields.
impl Kind for ProposedChange {
    const NAME: &'static str = "analysis.proposal_made";
    const VERSION: Version = SECOND;
    const OLDEST: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    /// A detector or the diagnosis made it, and one for the person's own file a detector of the
    /// installation's own.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let by = by_rule_or_agent(event)?;
        self.made_by(by).map_err(EventError::Finding)
    }

    /// The first version for a proposal that names no repository, and the second for one that does.
    fn version(&self) -> Version {
        if self.repository.is_none() {
            Version::FIRST
        } else {
            SECOND
        }
    }

    /// The second version has the repository, as this build writes it for a proposal that names one
    /// alone.
    fn schema(generator: &mut SchemaGenerator) -> Schema {
        let mut schema = Self::json_schema(generator);
        let required = schema.get_mut("required");
        if let Some(required) = required.and_then(serde_json::Value::as_array_mut) {
            required.push("repository".into());
        }
        schema
    }

    /// The first version, which this build writes for every proposal that names no repository.
    fn older_schemas(generator: &mut SchemaGenerator) -> Vec<(Version, Schema)> {
        vec![(Version::FIRST, ProposedChangeV1::json_schema(generator))]
    }

    /// The first version: nobody said in which repository the file lies.
    fn upcast(version: Version, data: &RawValue) -> Result<Self, EventError> {
        let old: ProposedChangeV1 = read_kind(version, data)?;
        let fields = ProposedChangeFields {
            id: old.id,
            project: old.project,
            target: old.target,
            findings: old.findings,
            diff: old.diff,
            effect: old.effect,
            saving_per_day: old.saving_per_day,
            reverts: old.reverts,
            repository: None,
        };
        Self::new(fields).map_err(|error| EventError::Data {
            kind: Self::NAME,
            reason: error.to_string(),
        })
    }
}

/// The second version of `analysis.proposal_made`, which names the repository of the file.
const SECOND: Version = match Version::new(2) {
    Some(version) => version,
    None => Version::FIRST,
};

/// The first version of `analysis.proposal_made`, which this build writes for a proposal that names no
/// repository and reads through the upcast of the second. Serialised as the second is, without its
/// repository.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ProposedChangeV1 {
    /// The proposal's id.
    id: ProposalId,
    /// The project it is listed in, or `None` for a proposal for the person's own instruction file.
    project: Option<ProjectId>,
    /// What it changes.
    target: Target,
    /// The findings behind it, by id, in ascending order.
    #[schemars(length(min = 1), extend("uniqueItems" = true))]
    findings: Vec<FindingId>,
    /// The change, as a diff, as a body.
    diff: BodyRef,
    /// The effect expected and the number that will show whether it worked, as a body.
    effect: BodyRef,
    /// The saving it expects per day, or `None` where it names none.
    saving_per_day: Option<Money>,
    /// The accepted proposal it undoes.
    reverts: Option<ProposalId>,
}

// The list names the second version alone, so the first says by hand that it is of the list.
impl sealed::Listed for ProposedChangeV1 {}

impl Kind for ProposedChangeV1 {
    const NAME: &'static str = ProposedChange::NAME;
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = ProposedChange::DEPTH;
    const WHO: Who = ProposedChange::WHO;
    const KEYING: Keying = ProposedChange::KEYING;
}

/// `analysis.proposal_decided`: a person accepted, edited and accepted, or rejected a proposal.
///
/// Who decided and when are the envelope's actor and time. The actor is a person: only a person
/// decides. An accepted proposal names the commit to the definition file once there is one, with
/// the workspace in whose repository it lies where that is known, and a rejected one names neither.
/// Serialised as `{"proposal":"<id>","verdict":"accepted","commit":"3f9a0c1","workspace":"<id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProposalDecided {
    /// The proposal.
    pub proposal: ProposalId,
    /// What the person decided.
    pub verdict: ProposalVerdict,
    /// The commit that made the change, or `None`.
    pub commit: Option<ExternalId>,
    /// The workspace in whose repository the commit lies, or `None` where it is not known. Only a
    /// commit names one.
    pub workspace: Option<WorkspaceId>,
}

impl ProposalDecided {
    /// The decision that this event fills into the proposal's record.
    pub fn decision(&self, event: &EventFields) -> Result<ProposalDecision, EventError> {
        let actor = event.actor.clone().ok_or(EventError::NoActor)?;
        let by = PersonDecider::try_from(actor).map_err(|_| EventError::Actor)?;
        ProposalDecision::new(ProposalDecisionFields {
            by,
            at: event.at,
            verdict: self.verdict,
            commit: self.commit.clone(),
            workspace: self.workspace,
        })
        .map_err(EventError::Finding)
    }
}

impl Kind for ProposalDecided {
    const NAME: &'static str = "analysis.proposal_decided";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// The event is checked by making the decision it fills in.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        self.decision(event).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{AGENT, EVENT, OTHER, PERSON, RUN, read, round_trip};
    use crate::event::{Data, ReadEvent};
    use crate::finding::FindingError;

    const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    const RULE: &str = r#"{"kind":"rule","rule":"retry-detector","project":null}"#;

    /// The text of an event in the version of its kind that this build writes: the second for a
    /// finding, and the first for the other kinds of the family.
    fn text(id: &str, kind: &str, data: &str, actor: &str, depth: Depth) -> String {
        let text = crate::event::tests::text(id, kind, data, actor, depth);
        if kind == Finding::NAME {
            text.replace(r#""version":1,"#, r#""version":2,"#)
        } else {
            text
        }
    }

    /// The text of a finding of the first version.
    fn first(data: &str, actor: &str, depth: Depth) -> String {
        crate::event::tests::text(EVENT, Finding::NAME, data, actor, depth)
    }

    #[test]
    fn a_finding_and_a_proposal_come_from_a_detector_or_the_diagnosis() {
        let finding = format!(
            r#"{{"id":"{OTHER}","about":"cost","class":null,"step":null,"role":null,"agent":null,"runs":[],"numbers":[],"events":[],"rests_on":0,"subject":null,"statement":"{BODY}","evidence":"{BODY}"}}"#
        );
        let change = |findings: &str| {
            format!(
                r#"{{"id":"{EVENT}","project":"{OTHER}","target":{{"kind":"carried"}},"findings":[{findings}],"diff":"{BODY}","effect":"{BODY}","saving_per_day":250000,"reverts":null}}"#
            )
        };
        let one = format!(r#""{OTHER}""#);
        round_trip(&text(
            EVENT,
            "analysis.finding_recorded",
            &finding,
            "null",
            Depth::Agent,
        ));
        round_trip(&text(
            EVENT,
            "analysis.proposal_made",
            &change(&one),
            "null",
            Depth::Session,
        ));
        for depth in [Depth::Agent, Depth::Session, Depth::Turn] {
            for (kind, data) in [
                ("analysis.finding_recorded", finding.clone()),
                ("analysis.proposal_made", change(&one)),
            ] {
                assert_eq!(
                    read(&text(EVENT, kind, &data, RULE, depth)).err(),
                    Some(EventError::TooDeep),
                    "{kind} by a rule in an envelope with an agent ({depth:?}) is read. The envelope says who found it and the data whom it concerns, so a detector's envelope names no agent: hold that in by_rule_or_agent in src/event/analysis.rs and refuse a breach with EventError::TooDeep"
                );
            }
        }
        for depth in [Depth::Installation, Depth::Run] {
            round_trip(&text(
                EVENT,
                "analysis.finding_recorded",
                &finding,
                RULE,
                depth,
            ));
            let by_nobody = read(&text(
                EVENT,
                "analysis.proposal_made",
                &change(&one),
                "null",
                depth,
            ));
            assert_eq!(by_nobody.unwrap_err(), EventError::NoActor, "{depth:?}");
        }
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        for actor in [PERSON, agent.as_str()] {
            let by = read(&text(
                EVENT,
                "analysis.finding_recorded",
                &finding,
                actor,
                Depth::Run,
            ));
            assert_eq!(by.unwrap_err(), EventError::Actor);
        }
        let none = read(&text(
            EVENT,
            "analysis.proposal_made",
            &change(""),
            RULE,
            Depth::Installation,
        ));
        assert!(matches!(none.unwrap_err(), EventError::Data { .. }));
    }

    /// A proposal for the person's own file names no project, and only a detector of the
    /// installation's own makes one. A proposal listed in a project may come from a detector of
    /// another project, since the project of the actor and the project of the proposal are two
    /// facts.
    #[test]
    fn a_proposal_for_the_own_file_comes_from_a_detector_of_the_installation() {
        let change = |project: &str| {
            format!(
                r#"{{"id":"{EVENT}","project":{project},"target":{{"kind":"carried"}},"findings":["{OTHER}"],"diff":"{BODY}","effect":"{BODY}","saving_per_day":null,"reverts":null}}"#
            )
        };
        let own = change("null");
        let listed = change(&format!(r#""{OTHER}""#));
        let of_project = format!(r#"{{"kind":"rule","rule":"retry-detector","project":"{RUN}"}}"#);
        for depth in [Depth::Installation, Depth::Run] {
            round_trip(&text(EVENT, "analysis.proposal_made", &own, RULE, depth));
            round_trip(&text(
                EVENT,
                "analysis.proposal_made",
                &listed,
                &of_project,
                depth,
            ));
            assert_eq!(
                read(&text(
                    EVENT,
                    "analysis.proposal_made",
                    &own,
                    &of_project,
                    depth
                ))
                .err(),
                Some(EventError::Finding(FindingError::OwnFile)),
                "a proposal for the person's own file by a detector of a project ({depth:?}) is read. Such proposals never come from a detector that a project added: hold that in ProposedChangeFields::made_by in src/finding/mod.rs, which the check of analysis.proposal_made calls, and refuse a breach with FindingError::OwnFile"
            );
        }
        for depth in [Depth::Agent, Depth::Session, Depth::Turn] {
            round_trip(&text(
                EVENT,
                "analysis.proposal_made",
                &listed,
                "null",
                depth,
            ));
            assert_eq!(
                read(&text(EVENT, "analysis.proposal_made", &own, "null", depth)).err(),
                Some(EventError::Finding(FindingError::OwnFile)),
                "a proposal for the person's own file by the diagnosis ({depth:?}) is read. Such proposals never come from a project's agents, and every agent sits in a run of a project: hold that in ProposedChangeFields::made_by in src/finding/mod.rs and refuse a breach with FindingError::OwnFile"
            );
        }
    }

    /// A proposal has one stored form: with a repository the second version, and without one the first,
    /// byte for byte as it always was.
    #[test]
    fn a_proposal_names_its_repository_in_the_second_version_alone() {
        const COMMIT: &str = "3f9a0c1d5e7b2a4860c1d3e5f7092b4d6f8a0c1e";
        let change = |repository: &str| {
            format!(
                r#"{{"id":"{EVENT}","project":"{OTHER}","target":{{"kind":"carried"}},"findings":["{OTHER}"],"diff":"{BODY}","effect":"{BODY}","saving_per_day":null,"reverts":null{repository}}}"#
            )
        };
        let first = |data: &str| {
            let depth = Depth::Installation;
            text(EVENT, "analysis.proposal_made", data, RULE, depth)
        };
        let second = |data: &str| first(data).replace(r#""version":1,"#, r#""version":2,"#);
        let named = change(&format!(r#","repository":"{COMMIT}""#));
        for (event, version, repository) in [
            (first(&change("")), Version::FIRST, None),
            (second(&named), SECOND, Some(COMMIT)),
        ] {
            let read = round_trip(&event);
            assert_eq!(read.data.version(), version, "{event}");
            let Data::AnalysisProposalMade(made) = &read.data else {
                panic!("{read:?} is no proposal");
            };
            let said = made.repository.as_ref().map(ExternalId::as_str);
            assert_eq!(said, repository);
        }
        for refused in [
            first(&named),
            second(&change("")),
            second(&change(r#","repository":null"#)),
            first(&change(r#","repository":null"#)),
            second(&change(r#","repository":"""#)),
            second(&named.replace(&format!(r#""findings":["{OTHER}"]"#), r#""findings":[]"#)),
            first(&change("").replace(&format!(r#""findings":["{OTHER}"]"#), r#""findings":[]"#)),
        ] {
            assert!(
                read(&refused).is_err(),
                "{refused} is read. A proposal is written in the lowest version that holds it, and read only there: ProposedChange::version and read_kind in src/event/kind.rs"
            );
        }
    }

    #[test]
    fn a_finding_names_whom_it_concerns_and_the_runs_it_spans() {
        let finding = |agent: &str, runs: &str| {
            format!(
                r#"{{"id":"{OTHER}","about":"reliability","class":"work","step":null,"role":null,"agent":{agent},"runs":[{runs}],"numbers":[],"events":[],"rests_on":0,"subject":null,"statement":"{BODY}","evidence":"{BODY}"}}"#
            )
        };
        let concerned = format!(r#""{AGENT}""#);
        let two = format!(r#""{RUN_A}","{RUN_B}""#);
        let over_runs = finding(&concerned, &two);
        round_trip(&text(
            EVENT,
            "analysis.finding_recorded",
            &over_runs,
            RULE,
            Depth::Installation,
        ));
        round_trip(&text(
            EVENT,
            "analysis.finding_recorded",
            &over_runs,
            "null",
            Depth::Session,
        ));
        // A diagnosis over many runs, in a run of its own, found something about one other run.
        let one = finding("null", &format!(r#""{RUN_A}""#));
        round_trip(&text(
            EVENT,
            "analysis.finding_recorded",
            &one,
            "null",
            Depth::Agent,
        ));
        // A detector's finding about one run sits in that run and names none, and a finding in
        // an envelope with no run names two or more, or none.
        let of_project =
            format!(r#"{{"kind":"rule","rule":"retry-detector","project":"{OTHER}"}}"#);
        for detector in [RULE, of_project.as_str()] {
            for depth in [Depth::Installation, Depth::Run] {
                assert_eq!(
                    read(&text(
                        EVENT,
                        "analysis.finding_recorded",
                        &one,
                        detector,
                        depth
                    ))
                    .err(),
                    Some(EventError::Finding(FindingError::Runs)),
                    "analysis.finding_recorded by the detector {detector} at {depth:?} with the one run {RUN_A} is read. Only the diagnosis over many runs names one run, and a detector's finding about one run sits in that run: hold that in Finding::rules in src/finding/mod.rs, which the kind's check calls with who found it"
                );
            }
        }
        for runs in [
            format!(r#""{RUN}""#),
            format!(r#""{RUN_B}","{RUN_A}""#),
            format!(r#""{RUN_A}","{RUN_A}""#),
        ] {
            // The envelope names the run RUN, by a detector in the run or by a diagnosis in it.
            for (actor, depth) in [(RULE, Depth::Run), ("null", Depth::Agent)] {
                assert_eq!(
                    read(&text(
                        EVENT,
                        "analysis.finding_recorded",
                        &finding("null", &runs),
                        actor,
                        depth
                    ))
                    .err(),
                    Some(EventError::Finding(FindingError::Runs)),
                    "analysis.finding_recorded with the runs [{runs}] is read. A finding about the run it sits in names it in the envelope alone, and one over several names two or more, ascending and each once: hold that in Finding::rules in src/finding/mod.rs, which the kind's check calls with the envelope's run"
                );
            }
        }
    }

    const RUN_A: &str = "019af463-8f9b-7001-8203-0405060708a1";
    const RUN_B: &str = "019af463-8f9b-7001-8203-0405060708b2";

    /// A finding of the second version, with what it rests on and its statement.
    fn resting(numbers: &str, events: &str, rests_on: u64, statement: &str) -> String {
        format!(
            r#"{{"id":"{OTHER}","about":"cost","class":null,"step":null,"role":null,"agent":"{AGENT}","runs":[],"numbers":[{numbers}],"events":[{events}],"rests_on":{rests_on},"subject":"claude-opus-4-5","statement":{statement},"evidence":null}}"#
        )
    }

    const SHARE: &str = r#"{"name":"share","value":{"kind":"share","share":420000}}"#;

    const EVIDENCE: &str =
        "sha256:60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752";

    /// A detector records a finding that holds its numbers and its events and no body, which the
    /// store could not have kept, and the check holds what it rests on as the finding's rules say:
    /// it names every event it rests on up to 32, never fewer and never more.
    #[test]
    fn a_finding_rests_on_its_numbers_and_its_events_without_a_body() {
        let events = format!(r#""{RUN_A}","{RUN_B}""#);
        let found = resting(SHARE, &events, 2, "null");
        for (actor, depth) in [(RULE, Depth::Run), ("null", Depth::Agent)] {
            let event = round_trip(&text(EVENT, Finding::NAME, &found, actor, depth));
            let Data::AnalysisFindingRecorded(finding) = &event.data else {
                panic!("a finding: {event:?}");
            };
            assert_eq!(finding.events.len(), 2);
            assert_eq!(finding.statement, None);
        }
        let cases = [
            (resting("", &events, 2, "null"), FindingError::Unsaid),
            (
                resting(&format!("{SHARE},{SHARE}"), "", 0, "null"),
                FindingError::Numbers,
            ),
            (
                resting(SHARE, &format!(r#""{RUN_B}","{RUN_A}""#), 2, "null"),
                FindingError::Events,
            ),
            (
                resting(SHARE, &format!(r#""{RUN_A}","{RUN_A}""#), 2, "null"),
                FindingError::Events,
            ),
            (resting(SHARE, &events, 1, "null"), FindingError::Events),
            (resting(SHARE, &events, 3, "null"), FindingError::Events),
            (resting(SHARE, "", 17, "null"), FindingError::Events),
        ];
        for (data, error) in cases {
            assert_eq!(
                read(&text(EVENT, Finding::NAME, &data, RULE, Depth::Run)).err(),
                Some(EventError::Finding(error)),
                "analysis.finding_recorded {data} is read. A finding rests on a number or a statement, names each measure once, and names its events ascending and each once, every one it rests on up to 32: hold that in Finding::evidence in src/finding/mod.rs, which the kind's check calls"
            );
        }
        let said = resting("", &events, 2, &format!(r#""{BODY}""#));
        round_trip(&text(EVENT, Finding::NAME, &said, RULE, Depth::Run));
    }

    /// A finding of the first version is read through the upcast as one that holds its two bodies
    /// and rests on nothing in the record, and it is written in the second. A text of the first
    /// version that holds a field of the second, or lacks a body, keeps the event unread.
    #[test]
    fn a_finding_of_the_first_version_is_read_as_one_of_the_second() {
        let old = format!(
            r#"{{"id":"{OTHER}","about":"reliability","class":"work","step":null,"role":null,"agent":"{AGENT}","runs":["{RUN_A}","{RUN_B}"],"statement":"{BODY}","evidence":"{EVIDENCE}"}}"#
        );
        let text_v1 = first(&old, RULE, Depth::Installation);
        let event = read(&text_v1).unwrap();
        let Data::AnalysisFindingRecorded(finding) = &event.data else {
            panic!("a finding: {event:?}");
        };
        assert!(finding.numbers.is_empty() && finding.events.is_empty());
        assert_eq!(finding.rests_on, crate::cost::Count::ZERO);
        assert_eq!(finding.subject, None);
        let body = |text: &str| Some(BodyRef::try_from(text.to_owned()).unwrap());
        assert_eq!(finding.statement, body(BODY));
        assert_eq!(finding.evidence, body(EVIDENCE));
        assert_eq!(event.data.version(), Finding::VERSION);
        let written = serde_json::to_string(&event).unwrap();
        let new = old.replace(
            r#""statement""#,
            r#""numbers":[],"events":[],"rests_on":0,"subject":null,"statement""#,
        );
        assert_eq!(
            written,
            text(EVENT, Finding::NAME, &new, RULE, Depth::Installation)
        );
        let raw = serde_json::value::RawValue::from_string(text_v1).unwrap();
        let (read_back, stated) = ReadEvent::from_text_stated(raw).unwrap();
        assert!(matches!(read_back, ReadEvent::Read(_)));
        assert_eq!(stated.version, Some(Version::FIRST));
        for broken in [
            old.replace(r#""statement""#, r#""numbers":[],"statement""#),
            old.replace(&format!(r#""statement":"{BODY}""#), r#""statement":null"#),
            old.replace(&format!(r#","evidence":"{EVIDENCE}""#), ""),
        ] {
            assert!(
                matches!(
                    read(&first(&broken, RULE, Depth::Installation)),
                    Err(EventError::Data { .. })
                ),
                "a finding of the first version {broken} is read. The first version holds its two bodies and no field of the second: read it through FindingV1 in src/event/analysis.rs"
            );
        }
        assert!(read(&first(&new, RULE, Depth::Installation)).is_err());
        let later = text(EVENT, Finding::NAME, &new, RULE, Depth::Installation)
            .replace(r#""version":2,"#, r#""version":3,"#);
        assert!(matches!(
            later.parse::<ReadEvent>(),
            Ok(ReadEvent::Unread(_))
        ));
    }

    #[test]
    fn only_a_person_decides_a_proposal_and_a_rejection_has_no_commit() {
        let in_workspace = |verdict: &str, commit: &str, workspace: &str| {
            let data = format!(
                r#"{{"proposal":"{OTHER}","verdict":"{verdict}","commit":{commit},"workspace":{workspace}}}"#
            );
            read(&text(
                EVENT,
                "analysis.proposal_decided",
                &data,
                PERSON,
                Depth::Installation,
            ))
        };
        let workspace = format!(r#""{AGENT}""#);
        round_trip(
            &serde_json::to_string(&in_workspace("edited", r#""3f9a0c1""#, &workspace).unwrap())
                .unwrap(),
        );
        for verdict in ["accepted", "edited", "rejected"] {
            assert_eq!(
                in_workspace(verdict, "null", &workspace).err(),
                Some(EventError::Finding(FindingError::Commit)),
                "analysis.proposal_decided {verdict} with a workspace and no commit is read. Only a commit names the workspace of its repository: hold that in ProposalDecisionFields::check in src/finding/mod.rs and refuse a breach with FindingError::Commit"
            );
        }
        let decided = |verdict: &str, commit: &str, actor: &str| {
            let data = format!(
                r#"{{"proposal":"{OTHER}","verdict":"{verdict}","commit":{commit},"workspace":null}}"#
            );
            read(&text(
                EVENT,
                "analysis.proposal_decided",
                &data,
                actor,
                Depth::Installation,
            ))
        };
        let commit = r#""3f9a0c1""#;
        round_trip(&serde_json::to_string(&decided("accepted", commit, PERSON).unwrap()).unwrap());
        assert!(decided("rejected", "null", PERSON).is_ok());
        let rejected = decided("rejected", commit, PERSON).unwrap_err();
        assert_eq!(rejected, EventError::Finding(FindingError::Commit));
        assert_eq!(
            decided("accepted", commit, RULE).unwrap_err(),
            EventError::Actor
        );
    }
}
