//! The placement family: the router decided a placement.
//!
//! A decision is for the agent of its envelope, in the session of its envelope. Where that agent is
//! the agent of the session, as its `session.started` names it, the decision is the session's own.
//! Where it is another agent, it is the decision of a worker hosted in that session: a worker that a
//! harness started inside the session of another agent, as Claude Code starts its native workers,
//! which has no session of its own and whose own events sit in its host's session under its own
//! agent. A router decides such a worker once, when the worker's start is taken, at any level.
//!
//! The data is the same for both, and no rule of the kind tells them apart, since an event does
//! not say which agent its session belongs to. A reader that takes a decision as the session's
//! holds the agent of its envelope against the session's start, and a reader that keys decisions
//! by the session alone takes a worker's decision for its host's. A decision that names the agent
//! of its session reads as the session's own.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use serde_json::value::RawValue;

use super::budget::{BudgetBound, LeftOut};
use super::kind::{read_kind, sealed};
use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::id::{NodeId, WorkspaceId};
use crate::name::HarnessName;
use crate::placement::{AccountRef, DialSetting, Placement, PlacementFields, Reason, Tier};

/// `placement.decided`: the router chose a placement for a session, with its reason
/// (`docs/concepts/router.md`).
///
/// The envelope's session is the session the placement is for. Hive makes the session's id when it
/// decides, so the decision comes before the session's start. A decision is always a choice, so
/// the event carries the chosen placement as it is, with no kind beside it.
///
/// What the router decided and what the session runs with, which the sources of the session
/// report in `session.reported`, may differ. In shadow mode the session is one that Hive observes
/// and the decision is what the router would have chosen, and at the level advise the person or
/// the coordinator may apply it or not: that difference is the point of both levels. So the record
/// of the session holds the chosen placement only where the level is `enforce`, and otherwise
/// what the session's start and its reports observed.
///
/// The router decides and names no actor. A dial that a person set says so in its source, and who
/// asked for the launch or the rotation is the actor of `session.launched`. Only Hive writes the
/// kind, which has no key and a made id.
///
/// The second version adds what the choice was held to beside the router: the budgets, and the lists
/// and the seals of the projects. A decision is written in the lowest version that holds it. One that
/// was held to nothing beside the router, as each of shadow mode, is written in the first, byte for
/// byte as before the second version, and one with its limits in the second. The reader reads both,
/// the first as a decision of which nobody said what held it, which is not "nothing was left out", and
/// refuses a text of the second version that the first holds. Serialised as
/// `{"placement":{"harness":"claude-code","node":"<id>","workspace":"<id>","tier":"deep","model":"...","effort":"high","account":null,"reason":{...}},"level":"enforce"}`,
/// and in the second version with `"limits":{...}` at its end.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Decided {
    /// The choice and the reason.
    pub placement: Chosen,
    /// What became of the choice: reported, shown, or applied.
    pub level: Level,
    /// What the choice was held to beside the router, or `None` where nothing was asked, as in shadow
    /// mode, or where nobody said, as in the first version. It stands only in the second version,
    /// which this build writes for a decision that has it alone.
    // Boxed, since few events hold it and the data of every event would be as large. This is no part of
    // the words above, which the schema of the event and the document of the API hold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "DecidedLimits")]
    pub limits: Option<Box<DecidedLimits>>,
}

/// The second version of `placement.decided`, which holds the limits of a decision.
const SECOND: Version = match Version::new(2) {
    Some(version) => version,
    None => Version::FIRST,
};

impl Decided {
    /// A decision of the router that was held to nothing beside it.
    ///
    /// Who makes a decision makes it here and not by its fields, so that a later version of the
    /// kind adds a field without a change to them.
    pub fn by_the_router(placement: Chosen, level: Level) -> Self {
        Self {
            placement,
            level,
            limits: None,
        }
    }

    /// The same decision as one that was held to these limits.
    #[must_use]
    pub fn within(self, limits: DecidedLimits) -> Self {
        Self {
            limits: Some(Box::new(limits)),
            ..self
        }
    }
}

/// What a decision was held to beside the router: the budgets, and the lists and the seals of the
/// projects. A leaf type.
///
/// Serialised as `{"lowered":[],"left_out":[{"account":{"kind":"listed","account":"<id>"},"why":
/// {"kind":"not_allowed"}}],"lost":null,"accounts":"asked","unweighed":[]}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DecidedLimits {
    /// The budgets that lowered the tier, none where none did and two at most: the one that lowers it
    /// by what is spent, then the one that lowers it, or lowers it further, by what is held for other
    /// work alone.
    #[schemars(length(max = 2))]
    pub lowered: Vec<BudgetBound>,
    /// Each account that was passed over for the chosen one, in the order in which it was.
    pub left_out: Vec<LeftOut>,
    /// The budget that lost the warm cache of the session before a rotation, so that the work starts
    /// anew, or `None` where none did. It is told also where one of the two above names the same budget.
    pub lost: Option<BudgetBound>,
    /// Whether the account of the work could be held to the lists and the seals of its project and of
    /// those above it.
    pub accounts: ListsAsked,
    /// The budgets that hold the work, or may, and that nobody could weigh, in the order of the kinds
    /// and each once: none where every budget was weighed.
    #[schemars(extend("uniqueItems" = true))]
    pub unweighed: Vec<Unweighed>,
}

impl DecidedLimits {
    /// The limits name a budget that lowered the tier exactly where the reason says that it was
    /// lowered, and none with a pin, which no budget lowers. The chosen account is none of those that
    /// were left out. What nobody could weigh stands in its order, each once. Each budget has a day
    /// exactly where its place has one.
    fn check(&self, placement: &Chosen) -> Result<(), EventError> {
        let is_lowered = placement.reason.downgraded_from.is_some();
        let lowers = self.lowered.len() <= 2
            && self.lowered.is_empty() != is_lowered
            && self.lowered.iter().all(|one| one.pin.is_none());
        let passes = |one: &LeftOut| one.account.is_none() || one.account != placement.account;
        let in_order = self.unweighed.is_sorted_by(|one, next| one < next);
        if !(lowers && in_order && self.left_out.iter().all(passes)) {
            return Err(EventError::Limits);
        }
        let of_accounts = self.left_out.iter().filter_map(LeftOut::bound);
        self.lowered
            .iter()
            .chain(&self.lost)
            .chain(of_accounts)
            .try_for_each(BudgetBound::check)
    }
}

/// Whether the account of the work could be held to the lists and the seals of its project.
///
/// Serialised as `"asked"`, `"unknown"` or `"unread"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ListsAsked {
    /// It was: they let it through, or none of them restricts the accounts.
    Asked,
    /// A list or a seal restricts the accounts, and the account of the work is not known.
    Unknown,
    /// The file of the project, or of one above it, did not read.
    Unread,
}

/// A budget that nobody could weigh for a piece of work.
///
/// Serialised as `"account"` or `"runs"`.
#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Unweighed {
    /// One of an account: a budget stands on an account, and the one of the work is not known.
    Account,
    /// One of a run: a run above the work is not known, and a budget stands on a run that is none of
    /// those that are.
    Runs,
}

/// The first version of `placement.decided`, which this build writes for a decision that was held to
/// nothing beside the router and reads through the upcast of the second. Serialised as
/// `{"placement":{...},"level":"shadow"}`.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct DecidedV1 {
    /// The choice and the reason.
    placement: Chosen,
    /// What became of the choice: reported, shown, or applied.
    level: Level,
}

// The list names the second version alone, so the first says by hand that it is of the list.
impl sealed::Listed for DecidedV1 {}

impl Kind for DecidedV1 {
    const NAME: &'static str = Decided::NAME;
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = Decided::DEPTH;
    const WHO: Who = Decided::WHO;
    const KEYING: Keying = Decided::KEYING;
}

/// A placement that the router chose: the fields of a chosen [`Placement`], which keep its rules.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Chosen {
    /// The harness the session runs in.
    pub harness: HarnessName,
    /// The node the session runs on.
    pub node: NodeId,
    /// The workspace the session runs in.
    pub workspace: WorkspaceId,
    /// The tier.
    pub tier: Tier,
    /// The model the tier resolved to on the harness.
    pub model: DialSetting,
    /// The effort the tier resolved to, or `null` where the model has no effort to set.
    pub effort: Option<DialSetting>,
    /// The account, or `null` where it is not known, because no order of accounts is known or
    /// because no source has reported the account that the session runs on.
    pub account: Option<AccountRef>,
    /// What decided each part: the harness, the tier, the account, the node and the workspace.
    pub reason: Reason,
}

impl Chosen {
    /// The placement that this choice is, or the rule of a placement that it breaks.
    pub fn placement(&self) -> Result<Placement, EventError> {
        Ok(Placement::new(PlacementFields::Chosen {
            harness: self.harness.clone(),
            node: self.node,
            workspace: self.workspace,
            tier: self.tier,
            model: self.model.clone(),
            effort: self.effort.clone(),
            account: self.account.clone(),
            reason: self.reason.clone(),
        })?)
    }
}

impl Kind for Decided {
    const NAME: &'static str = "placement.decided";
    const VERSION: Version = SECOND;
    const OLDEST: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// The choice keeps the rules of a chosen placement: an account that the strategy `priority`
    /// or `most-headroom` or the person chose is one that the person listed, a reason without a
    /// source of the account names no account, a tier is not lowered to itself, and no tier is
    /// lowered to `max`. Its limits fit it ([`DecidedLimits`]). The agent of the envelope is the
    /// session's or a worker hosted in it, which no rule here can tell apart (the module doc).
    fn check(&self, _event: &EventFields) -> Result<(), EventError> {
        self.placement.placement()?;
        match &self.limits {
            Some(limits) => limits.check(&self.placement),
            None => Ok(()),
        }
    }

    /// The first version for a decision that was held to nothing beside the router, and the second for
    /// one with its limits.
    fn version(&self) -> Version {
        if self.limits.is_none() {
            Version::FIRST
        } else {
            SECOND
        }
    }

    /// The second version has the limits, as this build writes it for a decision with limits alone. In
    /// a view of the API they may be missing.
    fn schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let mut schema = Self::json_schema(generator);
        if let Some(required) = schema
            .get_mut("required")
            .and_then(serde_json::Value::as_array_mut)
        {
            required.push("limits".into());
        }
        schema
    }

    /// The first version, which this build writes for every decision of shadow mode.
    fn older_schemas(
        generator: &mut schemars::SchemaGenerator,
    ) -> Vec<(Version, schemars::Schema)> {
        vec![(Version::FIRST, DecidedV1::json_schema(generator))]
    }

    /// The first version: nobody said what held the decision.
    fn upcast(version: Version, data: &RawValue) -> Result<Self, EventError> {
        let old: DecidedV1 = read_kind(version, data)?;
        Ok(Self::by_the_router(old.placement, old.level))
    }
}

/// The level of control the router decided at (`docs/concepts/router.md`, three levels).
///
/// Serialised as `"shadow"`, `"advise"` or `"enforce"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Computed for a session Hive observes, to report the difference in cost. Nothing changed.
    Shadow,
    /// Shown to the person or the coordinator, who applies it.
    Advise,
    /// Set at the launch of the session.
    Enforce,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Data;
    use crate::event::tests::{AGENT, EVENT, SESSION, read, round_trip, text};
    use crate::id::{AgentId, ExternalId, SessionId};
    use crate::spine::SpineError;

    const PLACE: &str = r#""harness":"claude-code","node":"019af463-8f9b-7005-8203-040506070809","workspace":"019af463-8f9b-7006-8203-040506070809""#;

    fn chosen(tier: &str, downgraded_from: &str) -> String {
        format!(
            r#"{{{PLACE},"tier":"{tier}","model":"claude-opus-4-5","effort":"high","account":null,"reason":{{"harness":null,"tier":{{"kind":"rule","rule":"reviewers","project":null}},"downgraded_from":{downgraded_from},"account":{{"kind":"kept"}},"node":null,"workspace":null}}}}"#
        )
    }

    #[test]
    fn a_placement_decided_is_a_chosen_one_with_its_level() {
        for level in ["shadow", "advise", "enforce"] {
            let data = format!(
                r#"{{"placement":{},"level":"{level}"}}"#,
                chosen("deep", "null")
            );
            round_trip(&text(
                EVENT,
                "placement.decided",
                &data,
                "null",
                Depth::Session,
            ));
        }
        let decided = format!(
            r#"{{"placement":{},"level":"enforce"}}"#,
            chosen("deep", "null")
        );
        let rule = r#"{"kind":"rule","rule":"reviewers","project":null}"#;
        assert_eq!(
            read(&text(
                EVENT,
                "placement.decided",
                &decided,
                rule,
                Depth::Session
            ))
            .unwrap_err(),
            EventError::Actor
        );
        let tagged = format!(
            r#"{{"placement":{},"level":"shadow"}}"#,
            chosen("deep", "null")
        )
        .replace(r#"{"placement":{"#, r#"{"placement":{"kind":"chosen","#);
        assert!(matches!(
            read(&text(
                EVENT,
                "placement.decided",
                &tagged,
                "null",
                Depth::Session
            )),
            Err(EventError::Data { .. })
        ));
        let to_itself = format!(
            r#"{{"placement":{},"level":"advise"}}"#,
            chosen("fast", r#""fast""#)
        );
        assert_eq!(
            read(&text(
                EVENT,
                "placement.decided",
                &to_itself,
                "null",
                Depth::Session
            ))
            .unwrap_err(),
            EventError::Spine(SpineError::DowngradedToSame)
        );
    }

    /// A decision for a worker hosted in the session names the worker as the agent of its envelope,
    /// in the session of its envelope, and is the same data as a decision of the session: at each
    /// of the three levels it reads and writes back as it came, in the first version of the kind,
    /// and nothing in the event tells it from the session's, which a reader learns from the start
    /// of the session (the module doc).
    #[test]
    fn a_decision_for_a_worker_hosted_in_the_session_names_the_worker_as_its_agent() {
        let session: SessionId = serde_json::from_str(&format!(r#""{SESSION}""#)).unwrap();
        let harness_id = ExternalId::try_from("a3f9c2e17b6d04e58".to_owned()).unwrap();
        let worker = AgentId::worker(session, &harness_id);
        for level in ["shadow", "advise", "enforce"] {
            let data = format!(
                r#"{{"placement":{},"level":"{level}"}}"#,
                chosen("standard", "null")
            );
            let of_the_session = round_trip(&text(
                EVENT,
                "placement.decided",
                &data,
                "null",
                Depth::Session,
            ));
            let text_of_the_worker =
                text(EVENT, "placement.decided", &data, "null", Depth::Session).replace(
                    &format!(r#""agent":"{AGENT}""#),
                    &format!(r#""agent":"{worker}""#),
                );
            let of_the_worker = round_trip(&text_of_the_worker);
            assert!(text_of_the_worker.contains(r#""version":1,"#), "{level}");
            assert_eq!(of_the_worker.agent, Some(worker), "{level}");
            assert_eq!(of_the_worker.session, Some(session), "{level}");
            assert_eq!(of_the_worker.data.version(), Version::FIRST, "{level}");
            assert_eq!(of_the_worker.data, of_the_session.data, "{level}");
            assert!(
                matches!(of_the_worker.data, Data::PlacementDecided(_)),
                "{level}"
            );
        }
    }

    const PROJECT: &str = r#"{"place":{"kind":"project","project":"019af463-8f9b-7001-8203-040506070809"},"day":{"from":"2026-12-21T23:00:00.000Z","until":"2026-12-22T23:00:00.000Z"},"cap":80000000,"unit":"money","spent":60000000,"unpriced":0,"held":0,"pin":null,"cure":"cap"}"#;
    const ACCOUNT: &str = r#"{"kind":"listed","account":"019af463-8f9b-7002-8203-040506070809"}"#;
    const NONE: &str =
        r#"{"lowered":[],"left_out":[],"lost":null,"accounts":"asked","unweighed":[]}"#;

    /// A decision with these limits, in the second version.
    fn limited(downgraded_from: &str, limits: &str) -> String {
        let chosen = chosen("standard", downgraded_from);
        second(&format!(
            r#"{{"placement":{chosen},"level":"enforce","limits":{limits}}}"#
        ))
    }

    /// A decision in the second version, with this data.
    fn second(data: &str) -> String {
        let first = text(EVENT, "placement.decided", data, "null", Depth::Session);
        first.replace(r#""version":1,"#, r#""version":2,"#)
    }

    /// The limits with one of their members in another form.
    fn with(from: &str, to: &str) -> String {
        assert!(NONE.contains(from), "{from}");
        NONE.replace(from, to)
    }

    /// A decision with its limits is written in the second version, and reads and writes back as it
    /// came, whatever held it.
    #[test]
    fn a_decision_with_its_limits_is_of_the_second_version() {
        let waits = PROJECT.replace(r#""cure":"cap""#, r#""cure":"wait""#);
        let left_out = format!(
            r#""left_out":[{{"account":null,"why":{{"kind":"not_allowed"}}}},{{"account":{ACCOUNT},"why":{{"kind":"budget","bound":{PROJECT}}}}},{{"account":{ACCOUNT},"why":{{"kind":"used_up","resets":null}}}}]"#
        );
        for (downgraded_from, limits) in [
            ("null", NONE.to_owned()),
            (
                r#""deep""#,
                with(r#""lowered":[]"#, &format!(r#""lowered":[{PROJECT}]"#)),
            ),
            (
                r#""deep""#,
                with(
                    r#""lowered":[]"#,
                    &format!(r#""lowered":[{PROJECT},{waits}]"#),
                ),
            ),
            ("null", with(r#""left_out":[]"#, &left_out)),
            (
                "null",
                with(r#""lost":null"#, &format!(r#""lost":{PROJECT}"#)),
            ),
            ("null", with(r#""asked""#, r#""unknown""#)),
            ("null", with(r#""asked""#, r#""unread""#)),
            (
                "null",
                with(r#""unweighed":[]"#, r#""unweighed":["account"]"#),
            ),
            ("null", with(r#""unweighed":[]"#, r#""unweighed":["runs"]"#)),
            (
                "null",
                with(r#""unweighed":[]"#, r#""unweighed":["account","runs"]"#),
            ),
        ] {
            let event = round_trip(&limited(downgraded_from, &limits));
            assert_eq!(event.data.version(), SECOND, "{limits}");
        }
    }

    /// One fact has one text: the first version holds no limits, and the second is refused without
    /// them. A decision of the first is read as one of which nobody said what held it.
    #[test]
    fn a_decision_with_no_limits_is_of_the_first_version_alone() {
        let data = format!(
            r#"{{"placement":{},"level":"shadow"}}"#,
            chosen("deep", "null")
        );
        let first = text(EVENT, "placement.decided", &data, "null", Depth::Session);
        let event = round_trip(&first);
        assert_eq!(event.data.version(), Version::FIRST);
        let Data::PlacementDecided(decided) = &event.data else {
            panic!("{event:?} is no decision");
        };
        assert_eq!(decided.limits, None);
        assert_eq!(
            *decided,
            Decided::by_the_router(decided.placement.clone(), Level::Shadow)
        );
        let null = data.replace(r#""level":"shadow""#, r#""level":"shadow","limits":null"#);
        let limits = data.replace(
            r#""level":"shadow""#,
            &format!(r#""level":"shadow","limits":{NONE}"#),
        );
        let in_the_first =
            |data: &str| text(EVENT, "placement.decided", data, "null", Depth::Session);
        for refused in [
            second(&data),
            second(&null),
            in_the_first(&null),
            in_the_first(&limits),
        ] {
            assert!(read(&refused).is_err(), "{refused} is read");
        }
        assert!(read(&second(&limits)).is_ok());
    }

    /// Each rule of the limits, broken alone.
    #[test]
    fn limits_that_do_not_fit_their_decision_are_refused() {
        let lowered = |bounds: &[&str]| {
            with(
                r#""lowered":[]"#,
                &format!(r#""lowered":[{}]"#, bounds.join(",")),
            )
        };
        let pinned = PROJECT.replace(
            r#""pin":null"#,
            r#""pin":{"rule":"reviewers","project":null}"#,
        );
        let unweighed =
            |words: &str| with(r#""unweighed":[]"#, &format!(r#""unweighed":[{words}]"#));
        for (downgraded_from, limits) in [
            // A budget lowered it exactly where the reason says so, and two at most did.
            ("null", lowered(&[PROJECT])),
            (r#""deep""#, NONE.to_owned()),
            (r#""deep""#, lowered(&[PROJECT, PROJECT, PROJECT])),
            (r#""deep""#, lowered(&[&pinned])),
            (r#""deep""#, lowered(&[PROJECT, &pinned])),
            ("null", unweighed(r#""runs","account""#)),
            ("null", unweighed(r#""runs","runs""#)),
        ] {
            assert_eq!(
                read(&limited(downgraded_from, &limits)).unwrap_err(),
                EventError::Limits,
                "{limits}"
            );
        }
        // The chosen account is none of those that were left out.
        let left_out = with(
            r#""left_out":[]"#,
            &format!(r#""left_out":[{{"account":{ACCOUNT},"why":{{"kind":"not_allowed"}}}}]"#),
        );
        let of_it = limited("null", &left_out).replace(
            r#""account":null,"reason""#,
            &format!(r#""account":{ACCOUNT},"reason""#),
        );
        assert_eq!(read(&of_it).unwrap_err(), EventError::Limits);
        // A budget of a day names its day wherever it stands.
        let day = r#""day":{"from":"2026-12-21T23:00:00.000Z","until":"2026-12-22T23:00:00.000Z"}"#;
        let dayless = PROJECT.replace(day, r#""day":null"#);
        assert_ne!(dayless, PROJECT);
        let by_it = format!(
            r#""left_out":[{{"account":null,"why":{{"kind":"budget","bound":{dayless}}}}}]"#
        );
        for (downgraded_from, limits) in [
            (r#""deep""#, lowered(&[&dayless])),
            (
                "null",
                with(r#""lost":null"#, &format!(r#""lost":{dayless}"#)),
            ),
            ("null", with(r#""left_out":[]"#, &by_it)),
        ] {
            assert_eq!(
                read(&limited(downgraded_from, &limits)).unwrap_err(),
                EventError::Budget,
                "{limits}"
            );
        }
    }

    /// The event of the second version has its limits, and a view of the API, which holds a decision
    /// of either version, may lack them.
    #[test]
    fn the_schema_of_the_event_asks_for_the_limits_and_the_one_of_the_type_does_not() {
        let generator = || schemars::generate::SchemaSettings::draft2020_12().into_generator();
        let asks = |schema: &schemars::Schema| {
            let required = schema.get("required").and_then(serde_json::Value::as_array);
            required.is_some_and(|required| required.contains(&"limits".into()))
        };
        assert!(asks(&<Decided as Kind>::schema(&mut generator())));
        assert!(!asks(&Decided::json_schema(&mut generator())));
        let older = Decided::older_schemas(&mut generator());
        assert_eq!(older.len(), 1);
        assert!(
            older
                .iter()
                .all(|(version, schema)| *version == Version::FIRST
                    && schema.pointer("/properties/limits").is_none())
        );
    }
}
