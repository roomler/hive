//! The skill family: a skill was loaded (`docs/concepts/skill.md`).
//!
//! A skill is a packaged procedure that an agent loads when a task calls for it. Only its name and
//! one line of description are in the context of a session at first. Its body enters the context
//! when the skill is loaded, and that is the fact of this family: which skill, in which turn of
//! which session. The agent loads a skill by a call of a tool of the harness, and the person loads
//! one by naming it in a prompt.
//!
//! A load is an observation, so the event names no actor: the tree says whose turn it was. The body
//! of a skill, what it was given and what it cost are in no kind of this family: the call that
//! loaded it is a call of a tool with its own kinds, and the tokens are those of the requests of a
//! model that followed. The skills that a session was offered, and one that it started with, are
//! part of what the session was given, which no kind holds yet.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, Keying, Kind, Version, Who};
use crate::id::ExternalId;

/// `skill.loaded`: a skill was loaded into the context of a session, in one of its turns.
///
/// The event says that the load happened: a call for a skill that the harness refused, or that
/// failed, loaded nothing, and its adapter writes no load for it.
///
/// The kind is keyed by its occurrence, which is the call that loaded the skill: where the agent
/// loaded it by a call of a tool and the harness gives its own id of that call, the event names
/// the id (`harness_id`), and its id is derived from the session, the kind and that id, so that
/// every source of the call writes one event and a hook sent again writes nothing new. It is the
/// id that the call of the tool bears (`tool.called`), which joins the two. A load that no call
/// made, as where the person named the skill in a prompt, names no id and has a made id, and one
/// source writes it.
///
/// It holds the skill by its name and nothing else, which every source of a load reports alike. A
/// version is in no load: no harness says one of a skill that it loads, so a load that named one
/// would have it from somewhere else, and what only some sources know of a load belongs to a
/// report of this family. Serialised as `{"harness_id":"toolu_01","skill":"review"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Loaded {
    /// The harness's own id of the call that loaded the skill, or `None` where no call loaded it
    /// or the harness gives the call no id.
    pub harness_id: Option<ExternalId>,
    /// The skill, by the name under which the harness knows it, whole: the name alone, as
    /// `review`, or with what the harness puts before it to tell two skills of one name apart, as
    /// the plugin of `shop-tools:review` and the folder inside a project of `apps/web:deploy`. It
    /// is the name by which the skill is found among the skills that the session was offered. It
    /// is never a folder of a node: where a harness names a skill by where its files lie, the
    /// adapter gives the name that the skill gives itself, or the name of its own folder alone.
    pub skill: ExternalId,
}

impl Kind for Loaded {
    const NAME: &'static str = "skill.loaded";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Turn, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        self.harness_id.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{EVENT, PERSON, SESSION, made, read, round_trip, text};
    use crate::event::{Data, EventError, EventId, EventKey, KindName};

    /// A load sits in a turn and names nobody. The skill is named as the harness names it, with
    /// what the harness puts before the name.
    #[test]
    fn a_loaded_skill_is_written_with_its_name_in_its_turn() {
        for skill in ["review", "shop-tools:review", "apps/web:deploy"] {
            let data = format!(r#"{{"harness_id":null,"skill":"{skill}"}}"#);
            let event = round_trip(&text(EVENT, "skill.loaded", &data, "null", Depth::Turn));
            let Data::SkillLoaded(loaded) = &event.data else {
                panic!("a loaded skill: {event:?}");
            };
            assert_eq!(loaded.skill.as_str(), skill);
            assert!(made(&text(EVENT, "skill.loaded", &data, "null", Depth::Turn)).is_ok());
        }
        let data = r#"{"harness_id":null,"skill":"review"}"#;
        let in_session = read(&text(EVENT, "skill.loaded", data, "null", Depth::Session));
        assert_eq!(in_session.unwrap_err(), EventError::TooShallow);
        let by_someone = read(&text(EVENT, "skill.loaded", data, PERSON, Depth::Turn));
        assert_eq!(by_someone.unwrap_err(), EventError::Actor);
    }

    /// A load by a call is keyed by the call: its id is derived from the session, the kind and the
    /// harness's id of the call, so that the load sent twice is one event. It is another event
    /// than the call itself, which bears the same id of the harness under its own kind. A load
    /// that no call made has a made id.
    #[test]
    fn a_load_by_a_call_is_keyed_by_the_call() {
        let call = ExternalId::try_from("toolu_01".to_owned()).unwrap();
        let derived = |kind: &'static str| {
            EventId::derived(&EventKey {
                session: SESSION.parse().unwrap(),
                kind: KindName::known(kind),
                harness_id: call.clone(),
            })
        };
        let id = derived("skill.loaded");
        assert_ne!(id, derived("tool.called"));
        let data = r#"{"harness_id":"toolu_01","skill":"review"}"#;
        let event = text(&id.to_string(), "skill.loaded", data, "null", Depth::Turn);
        let read_back = round_trip(&event);
        assert_eq!(read_back.data.key(), Some(&call));
        assert!(made(&event).is_ok());
        let made_id = text(EVENT, "skill.loaded", data, "null", Depth::Turn);
        assert!(read(&made_id).is_ok());
        assert_eq!(made(&made_id).unwrap_err(), EventError::Id);
        let by_prompt = r#"{"harness_id":null,"skill":"review"}"#;
        assert!(made(&text(EVENT, "skill.loaded", by_prompt, "null", Depth::Turn)).is_ok());
        let derived_id = text(
            &id.to_string(),
            "skill.loaded",
            by_prompt,
            "null",
            Depth::Turn,
        );
        assert_eq!(made(&derived_id).unwrap_err(), EventError::Id);
    }

    /// Refusal: a load without the name of its skill, with a name that is no id of a harness, or
    /// with a field that the kind does not hold, a version among them.
    #[test]
    fn a_load_names_its_skill_and_nothing_else() {
        for data in [
            r#"{"harness_id":null}"#,
            r#"{"harness_id":null,"skill":null}"#,
            r#"{"harness_id":null,"skill":""}"#,
            r#"{"harness_id":null,"skill":"code review"}"#,
            r#"{"harness_id":null,"skill":"review","version":"1.2.0"}"#,
            r#"{"harness_id":null,"skill":"review","plugin":"shop-tools"}"#,
        ] {
            let read_back = read(&text(EVENT, "skill.loaded", data, "null", Depth::Turn));
            assert!(
                matches!(
                    read_back,
                    Err(EventError::Data {
                        kind: "skill.loaded",
                        ..
                    })
                ),
                "{data}: {read_back:?}"
            );
        }
    }
}
