//! The detector of what was carried: tools, servers of tools and skills that a session was given
//! and never used. Its findings go to the optimizer (block B37).
//!
//! What a session was given comes through the seam [`Facts::given`], which
//! [`super::given::GivenReports`] fills from the reports `session.given`. Where the seam is
//! empty, the detector says nothing.

use std::collections::BTreeSet;

use hive_core::event::Data;
use hive_core::event::tool::ToolClass;
use hive_core::finding::Topic;
use hive_core::id::ExternalId;

use super::facts::Gift;
use super::index::Point;
use super::time::{count, sessions_of};
use super::{Detector, Facts};
use crate::findings::Found;

/// The things a session was given and never used at least for them to be a finding.
pub const UNUSED_AT_LEAST: usize = 1;

/// The detectors of this module.
pub const ALL: &[&dyn Detector] = &[&GivenUnused];

/// What a session used, as the events of the run say it.
#[derive(Default)]
struct Used {
    /// The tools that it called, by the name that the harness reports.
    tools: BTreeSet<String>,
    /// The connectors of the tools that it called, by the class of each tool.
    servers: BTreeSet<String>,
    /// The skills that it loaded.
    skills: BTreeSet<String>,
}

impl Used {
    /// Adds what another session used.
    fn add(&mut self, other: Self) {
        self.tools.extend(other.tools);
        self.servers.extend(other.servers);
        self.skills.extend(other.skills);
    }

    /// Whether a gift was used: a tool called, a server one of whose tools was called, a skill
    /// loaded.
    fn uses(&self, gift: &Gift) -> bool {
        match gift {
            Gift::Tool(name) => self.tools.contains(name),
            Gift::Server(name) => self.servers.contains(name),
            Gift::Skill(name) => self.skills.contains(name),
        }
    }
}

/// `given-unused`: what a session was given and never used: a tool it never called, a server none
/// of whose tools it called, a skill it never loaded. One finding for each agent, over its
/// sessions.
///
/// A tool is called where the projection of time holds a call of it, by the name that the harness
/// reports. A server is used where a tool of its connector was called: a call whose class is
/// `connector:<name>`, the name of the server. A skill is loaded where the index holds a
/// `skill.loaded` of it in the session. Each counts up to the time of the facts.
///
/// Numbers: `unused`, `given` (each thing once), `sessions` (those that were given something). Agent: the agent.
/// Subject: the one thing unused, where only one is. Events: the starts of the sessions that were
/// given something, and the reports `session.given` in them.
pub struct GivenUnused;

impl GivenUnused {
    /// What a session used up to the time of the facts.
    fn used(facts: &Facts<'_>, session: hive_core::id::SessionId) -> Used {
        let mut used = Used::default();
        if let Some(track) = facts.time.track(session) {
            for (_, call) in track.calls.iter().filter(|(point, _)| point.0 <= facts.at) {
                used.tools.insert(call.tool.as_str().to_owned());
                if let Some(ToolClass::Connector(name)) = &call.class {
                    used.servers.insert(name.to_string());
                }
            }
        }
        let loaded = facts
            .index
            .in_session("skill.loaded", session)
            .filter(|seen| seen.point.0 <= facts.at);
        for seen in loaded {
            if let Data::SkillLoaded(skill) = &seen.event.data {
                used.skills.insert(skill.skill.as_str().to_owned());
            }
        }
        used
    }
}

impl Detector for GivenUnused {
    fn name(&self) -> &'static str {
        "given-unused"
    }
    fn about(&self) -> Topic {
        Topic::Carried
    }
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found> {
        let Some(given) = facts.given else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for node in facts.tree.agents(facts.run) {
            let mut gifts: BTreeSet<Gift> = BTreeSet::new();
            let mut used = Used::default();
            let mut sessions = 0u64;
            let mut points: Vec<Point> = Vec::new();
            let of_agent = sessions_of(facts)
                .into_iter()
                .filter(|of| of.session.agent == node.agent.id);
            for of in of_agent {
                used.add(Self::used(facts, of.session.id));
                let Some(of_session) = given.given(of.session.id) else {
                    continue;
                };
                sessions += 1;
                gifts.extend(of_session);
                for kind in ["session.started", "session.given"] {
                    points.extend(
                        facts
                            .index
                            .in_session(kind, of.session.id)
                            .filter(|seen| seen.point.0 <= facts.at)
                            .map(|seen| seen.point),
                    );
                }
            }
            let unused: Vec<&Gift> = gifts.iter().filter(|gift| !used.uses(gift)).collect();
            if unused.len() < UNUSED_AT_LEAST || points.is_empty() {
                continue;
            }
            let subject = match unused.len() {
                1 => unused.first().and_then(|gift| {
                    let (Gift::Tool(name) | Gift::Server(name) | Gift::Skill(name)) = gift;
                    ExternalId::from_reported(name).ok()
                }),
                _ => None,
            };
            let numbers = vec![
                count("unused", unused.len() as u64),
                count("given", gifts.len() as u64),
                count("sessions", sessions),
            ];
            found.push(Found {
                agent: Some(node.agent.id),
                subject,
                ..Found::new(self, numbers, points)
            });
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use hive_core::id::SessionId;

    use super::super::facts::Given;
    use super::super::time::played::{HEAD, Played, fold, texts};
    use super::*;
    use crate::findings::Measure;

    /// A double of what each session was given.
    struct Gave(BTreeMap<SessionId, Vec<Gift>>);

    impl Given for Gave {
        fn given(&self, session: SessionId) -> Option<Vec<Gift>> {
            self.0.get(&session).cloned()
        }
    }

    /// A session that calls Bash and a tool of the server `tracker`, and loads the skill `review`
    /// through a call of the tool `Skill`. The native adapter gives no class of a tool and no load
    /// of a skill, so the test writes the class into the text of the call, and the load as a text
    /// of its own beside the call, under a made id.
    fn worked() -> Played {
        let (mut texts, zone) = texts(&format!(
            "{HEAD}sessions:
  - id: dev
    run: one
    surfaces: [hook_http]
    plays:
      - prompt: \"Change the cart.\"
      - usage: {{ input: 3000, output: 400, takes: 10s }}
      - tool: {{ name: Bash, input: \"cargo test\", takes: 10s }}
      - tool: {{ name: mcp__tracker__create_issue, input: \"cart\", takes: 2s }}
      - usage: {{ input: 3000, output: 400, takes: 10s }}
      - tool: {{ name: Skill, input: \"review\", takes: 1s }}
      - stop
      - end
hive:
  - {{ when: \"+0s\", kind: run.started, run: one }}
  - {{ when: dev.end, kind: run.ended, run: one, data: {{ outcome: met }} }}
"
        ));
        let call = "\"tool\":\"mcp__tracker__create_issue\",\"class\":null";
        let classed = texts
            .iter_mut()
            .filter(|text| text.contains(call))
            .map(|text| {
                *text = text.replace(
                    call,
                    "\"tool\":\"mcp__tracker__create_issue\",\"class\":\"connector:tracker\"",
                );
            })
            .count();
        assert_eq!(classed, 1, "the call of the tool of the server");
        let made = texts
            .iter()
            .find(|text| text.contains("\"kind\":\"run.started\""))
            .and_then(|text| text.get(7..43))
            .expect("the start of the run, under a made id")
            .to_owned();
        let other = if made.ends_with('0') { "1" } else { "0" };
        let made = format!("{}{other}", &made[..35]);
        let skill = texts
            .iter()
            .find(|text| text.contains("\"tool\":\"Skill\"") && text.contains("tool.called"))
            .expect("the call of the tool Skill");
        let loaded = format!("{{\"id\":\"{made}{}", &skill[43..]);
        let at = loaded.find("\"kind\":").expect("a kind");
        let loaded = format!(
            "{}\"kind\":\"skill.loaded\",\"version\":1,\"data\":{{\"harness_id\":null,\"skill\":\"review\"}}}}",
            &loaded[..at]
        );
        texts.push(loaded);
        fold(texts, zone)
    }

    /// The one session of the run.
    fn session(played: &Played) -> SessionId {
        let agents = played.tree.agents(played.run.id);
        played.tree.sessions(agents[0].agent.id)[0].id
    }

    /// What the double gives the one session of the run.
    fn gave(played: &Played, gifts: &[Gift]) -> Gave {
        Gave(BTreeMap::from([(session(played), gifts.to_vec())]))
    }

    #[test]
    fn a_double_of_given_finds_the_unused_tool() {
        let played = worked();
        let gifts = [
            Gift::Tool("Bash".into()),
            Gift::Tool("Edit".into()),
            Gift::Server("tracker".into()),
            Gift::Server("notes".into()),
            Gift::Skill("review".into()),
            Gift::Skill("deploy".into()),
            Gift::Tool("Bash".into()),
        ];
        let double = gave(&played, &gifts);
        let facts = played.facts_with(played.facts().at, &[], Some(&double));
        let found = GivenUnused.detect(&facts);
        assert_eq!(found.len(), 1);
        let found = &found[0];
        found.check().expect("the finding keeps the rules");
        assert_eq!(
            found.number("unused"),
            Some(Measure::Count(3)),
            "Edit, the server notes and the skill deploy"
        );
        assert_eq!(found.number("given"), Some(Measure::Count(6)), "Bash once");
        assert_eq!(played.index.unread(), 0, "the load of the skill reads");
        assert_eq!(played.index.of_kind("skill.loaded").count(), 1);
        assert_eq!(found.number("sessions"), Some(Measure::Count(1)));
        assert_eq!(found.subject, None, "three things unused");
        assert_eq!(found.events.len(), 1, "the start of the session");

        // Given only Edit beside what it used: the one thing unused is the subject.
        let double = gave(
            &played,
            &[Gift::Tool("Bash".into()), Gift::Tool("Edit".into())],
        );
        let facts = played.facts_with(played.facts().at, &[], Some(&double));
        let found = GivenUnused.detect(&facts);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].number("unused"), Some(Measure::Count(1)));
        assert_eq!(
            found[0].subject.as_ref().map(ExternalId::as_str),
            Some("Edit")
        );

        // Given only what it used.
        let used = [
            Gift::Tool("mcp__tracker__create_issue".into()),
            Gift::Server("tracker".into()),
            Gift::Skill("review".into()),
        ];
        let double = gave(&played, &used);
        let facts = played.facts_with(played.facts().at, &[], Some(&double));
        assert_eq!(GivenUnused.detect(&facts), []);
    }

    #[test]
    fn without_the_seam_nothing_is_found() {
        let played = worked();
        assert_eq!(GivenUnused.detect(&played.facts()), [], "no seam");
        let double = Gave(BTreeMap::new());
        let facts = played.facts_with(played.facts().at, &[], Some(&double));
        assert_eq!(
            GivenUnused.detect(&facts),
            [],
            "a seam that knows no session"
        );
    }
}
