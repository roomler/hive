//! What is recorded of the secrets that were found in the input of a hook, where no decision of a rule of the
//! sanitizer names them: in a session that the person started by hand, in what waited in the spool, and in a text that
//! a rule held or wrote over without reading it to its end (`docs/concepts/sanitizer.md`).
//!
//! An event says what became of the text, and nothing else decides which one it is ([`Became`]). The daemon says that in
//! one place, by the answer that went out and by what the shim did (`daemon/ruled.rs`).
//!
//! | Found in | Event | What it says |
//! |---|---|---|
//! | a prompt that was sent | `secret.passed` | it went to the model |
//! | the result of a tool, or the words with which it failed | `secret.exposed`, which names the call | the model read it |
//! | the input of a call | `secret.caught` at the door of what is stored | Hive keeps it out of its log |
//! | a prompt or a result that did not go on | `secret.caught` at the door of either | no model read it |
//!
//! Each hook in which a secret is found gives one event for each secret of it, also beside another that a rule caught.
//! One that a rule caught in a text that did not go on has the event of that decision, and no second one. The item that
//! asks the person to rotate the secret is raised once for a secret and a session (`hive_orch::inbox::exposed`).
//!
//! Only the text that the hook is about is looked at, and each at its own hook ([`About`]). The hook after a call
//! repeats the input of the call, which was recorded before it ran, and that of a typed command repeats the line that was
//! typed. No hook gives the text of the file of a command or a skill, so nothing here tells a secret in one. And a
//! folder or a file whose name holds a value stands in every hook of its session: it is masked in each, and writes no
//! event for each. A hook of another kind, as that of a batch, gives none either: what stands in it came in another one
//! as well.
//!
//! Nothing is searched here. The search that masks the input before anything reads it says where each secret stood in
//! it, so the answer to the hook waits for no second one.
//!
//! A model wrote the input of a call, so it knows a value of the vault that stands there: the item is raised for
//! that as well. For what a pattern finds there it is not, since a model writes many a text that looks like a key.
//!
//! The id of an event is made from the seed of the stamp of the hook and from the secret ([`FoundIds`]), so that a
//! hook that comes again out of the spool, after a daemon that ended before it answered, makes the events that the
//! log has, also where the vault has another value since.
//!
//! Where the adapter makes no event of the hook, as of a prompt that names no turn, there is none that would say
//! where the secret stood. The daemon says in its log then how many went on ([`Noticed::untold`]).
//!
//! The action of `secret.caught` names what the door does with a value that was found. A result too long to be searched
//! is withheld whole, so words stand in its place and no handle, and its event says `replaced` all the same: the contract
//! has no word that is nearer.

use std::ops::Range;

use hive_api::contract::proof::hmac_sha256;
use hive_core::clock::{Clock, Entropy, NoEntropy, draw};
use hive_core::event::secret::{Action, Caught, Door, Exposed, OpenDoor, Unchecked};
use hive_core::event::{Data, Event, EventError, EventId, Source};
use hive_core::handle::SecretRef;
use hive_core::id::{ExternalId, RANDOM_BYTES};
use hive_rules::sanitizer::Stood;
use serde::Deserialize;
use serde_json::value::RawValue;

use crate::daemon::stamp::SEED_BYTES;

/// What became of the text of a hook, which the harness hands to the model.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Became {
    /// It went on as it came.
    WentOn,
    /// It was held, or a rule of the sanitizer wrote it over: what went on in its place holds none of these values.
    KeptBack,
}

/// What the harness gave.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gave<'a> {
    /// A prompt that was sent.
    Prompt,
    /// The result of a call.
    Result {
        /// The harness's own id of the call, where it has one.
        call: Option<&'a ExternalId>,
        /// The tool, as the harness names it.
        tool: &'a ExternalId,
    },
    /// The input of a call, which the model wrote.
    Call,
    /// A prompt that did not go on.
    HeldPrompt,
    /// The result of a call that did not go on.
    HeldResult {
        /// The harness's own id of the call, where it has one.
        call: Option<&'a ExternalId>,
        /// The tool, as the harness names it.
        tool: &'a ExternalId,
    },
}

/// The secret, caught at `door`.
fn caught(secret: SecretRef, door: Door) -> Data {
    let action = match (&door, &secret) {
        (Door::TypedPrompt {}, _) => Action::Held,
        (_, SecretRef::Handle { .. }) => Action::Replaced,
        (_, SecretRef::Pattern { .. }) => Action::Masked,
    };
    Data::SecretCaught(Caught {
        secret,
        door,
        action,
    })
}

/// The event of each of `secrets`, whose values were found in what the harness `gave`.
pub fn events<'a>(gave: Gave<'a>, secrets: &'a [SecretRef]) -> impl Iterator<Item = Data> + 'a {
    secrets.iter().map(move |secret| {
        let secret = secret.clone();
        match gave {
            Gave::Prompt => Data::SecretPassed(Unchecked {
                door: OpenDoor::TypedPrompt {},
                secret: Some(secret),
                // The log holds the prompt with the value masked, so no event of it holds the value.
                event: None,
            }),
            Gave::Result { call, tool } => Data::SecretExposed(Exposed {
                secret,
                harness_id: call.cloned(),
                tool: tool.clone(),
            }),
            Gave::Call => caught(secret, Door::Stored {}),
            Gave::HeldPrompt => caught(secret, Door::TypedPrompt {}),
            Gave::HeldResult { call, tool } => {
                let (harness_id, tool) = (call.cloned(), tool.clone());
                caught(secret, Door::HarnessResult { harness_id, tool })
            }
        }
    })
}

/// The text that a hook is about, as Claude Code names the hook.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum About {
    /// A prompt, at `UserPromptSubmit`.
    Prompt,
    /// The input of a call, at `PreToolUse`.
    Call,
    /// The result of a call at `PostToolUse`, or the words with which it failed at `PostToolUseFailure`.
    Result,
}

/// The secrets that were found in the text that a hook is about, each once.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Found {
    about: About,
    secrets: Vec<SecretRef>,
}

/// The members of the input of a hook that hold what was said, as Claude Code names them.
#[derive(Deserialize)]
struct Hook<'a> {
    hook_event_name: String,
    #[serde(borrow)]
    prompt: Option<&'a RawValue>,
    #[serde(borrow)]
    tool_input: Option<&'a RawValue>,
    #[serde(borrow)]
    tool_response: Option<&'a RawValue>,
    #[serde(borrow)]
    error: Option<&'a RawValue>,
}

/// The bytes of `input` that `member` of it holds.
fn range_of(input: &[u8], member: &RawValue) -> Range<usize> {
    // The value is a part of the text of the input.
    let start = member.get().as_ptr().addr() - input.as_ptr().addr();
    start..start + member.get().len()
}

impl Found {
    /// What was found in the text that `input` is about, that of a hook, by where each secret `stood` in it. One of
    /// which nobody knows where it stood is taken for one of that text. It is `None` where nothing was found there, and
    /// of an input that is no such hook.
    pub fn of(input: &[u8], stood: &[Stood]) -> Option<Self> {
        if stood.is_empty() {
            return None;
        }
        let hook: Hook<'_> = serde_json::from_slice(input).ok()?;
        let (about, member) = match hook.hook_event_name.as_str() {
            "UserPromptSubmit" => (About::Prompt, hook.prompt),
            "PreToolUse" => (About::Call, hook.tool_input),
            "PostToolUse" => (About::Result, hook.tool_response),
            "PostToolUseFailure" => (About::Result, hook.error),
            _ => return None,
        };
        let member = range_of(input, member?);
        let mut secrets: Vec<SecretRef> = Vec::new();
        for Stood { at, secret } in stood {
            let is_in =
                (at.as_ref()).is_none_or(|at| at.start < member.end && member.start < at.end);
            if is_in && !secrets.contains(secret) {
                secrets.push(secret.clone());
            }
        }
        (!secrets.is_empty()).then_some(Self { about, secrets })
    }

    /// What is told of what was found in a hook of which the adapter read `observed` and whose text `became` this: an
    /// event for each secret, in the envelope of the event that it belongs to and with an id of `ids`, at the time of
    /// `clock`. Of a text that did not go on, those that were `caught` by a decision have its event.
    ///
    /// # Errors
    ///
    /// Where `ids` gives no bytes, or an event does not hold together.
    pub fn events(
        &self,
        observed: &[Event],
        (became, caught): (Became, &[SecretRef]),
        clock: &dyn Clock,
        ids: &FoundIds<'_>,
    ) -> Result<Noticed, NotRecorded> {
        let went_on = became == Became::WentOn;
        let read = observed.iter().find_map(|event| {
            let gave = match (self.about, &event.data) {
                (About::Result, Data::ToolFinished(finished)) => {
                    let (call, tool) = (finished.harness_id.as_ref(), &finished.tool);
                    if went_on {
                        Gave::Result { call, tool }
                    } else {
                        Gave::HeldResult { call, tool }
                    }
                }
                (About::Call, Data::ToolCalled(_)) => Gave::Call,
                (About::Prompt, Data::TurnStarted(_)) => {
                    if went_on {
                        Gave::Prompt
                    } else {
                        Gave::HeldPrompt
                    }
                }
                _ => return None,
            };
            Some((event, gave))
        });
        let Some((of, gave)) = read else {
            // The input of a call stands in more hooks than the one before it, which says it.
            let is_told = !went_on || self.about == About::Call;
            return Ok(Noticed {
                events: Vec::new(),
                untold: if is_told { 0 } else { self.secrets.len() },
            });
        };
        let has_its_event = |secret: &&SecretRef| {
            let went_on = went_on && self.about != About::Call;
            !went_on && caught.contains(secret)
        };
        let secrets = self.secrets.iter().filter(|secret| !has_its_event(secret));
        let secrets: Vec<SecretRef> = secrets.cloned().collect();
        let events: Result<Vec<Event>, NotRecorded> = events(gave, &secrets)
            .zip(&secrets)
            .map(|(data, secret)| {
                let entropy = ids.of(data.name(), secret);
                let mut fields = of.clone().into_fields();
                fields.id = draw(clock, &entropy)
                    .map_err(NotRecorded::Entropy)?
                    .id(EventId::new);
                fields.at = clock.now();
                fields.source = Source::Hive;
                fields.actor = None;
                fields.data = data;
                Event::new(fields).map_err(NotRecorded::Event)
            })
            .collect();
        Ok(Noticed {
            events: events?,
            untold: 0,
        })
    }
}

/// What is told of the secrets that were found in a hook.
#[derive(Debug, Default)]
pub struct Noticed {
    /// The event of each.
    pub events: Vec<Event>,
    /// How many of a prompt or a result that went on no event can tell, since the adapter made none of the hook.
    pub untold: usize,
}

/// Why what was found was not made into events.
#[derive(Debug)]
pub enum NotRecorded {
    /// The source of randomness gave no bytes.
    Entropy(NoEntropy),
    /// An event did not hold together.
    Event(EventError),
}

impl core::fmt::Display for NotRecorded {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Entropy(_) => formatter.write_str("the source of randomness gave no bytes"),
            Self::Event(error) => write!(formatter, "what was found makes no event: {error}"),
        }
    }
}

impl std::error::Error for NotRecorded {}

/// The label of the ids of these events: no draw of what the adapter observed of the hook has it, and none of a
/// decision of the rules does (`rules/ids.rs`).
const LABEL: &[u8] = b"hive-secret";

/// What the ids of what was found in a hook are made of.
pub enum FoundIds<'e> {
    /// The seed of the stamp of the hook, with the secret and the kind of the event.
    Of([u8; SEED_BYTES]),
    /// Nothing that a hook without a stamp would give again.
    Drawn(&'e dyn Entropy),
}

impl FoundIds<'_> {
    /// The source of the id of the event `kind` about `secret`.
    fn of(&self, kind: &str, secret: &SecretRef) -> FoundEntropy<'_> {
        match self {
            Self::Of(seed) => {
                let (name, project) = match secret {
                    SecretRef::Handle { handle } => (handle.as_str(), None),
                    SecretRef::Pattern { pattern, project } => (pattern.as_str(), project.as_ref()),
                };
                let project = project.map_or_else(String::new, ToString::to_string);
                // No name holds a zero, so none goes on where another begins. A handle has its sign before it,
                // which the name of a pattern cannot have.
                let parts = [LABEL, kind.as_bytes(), name.as_bytes(), project.as_bytes()];
                FoundEntropy::Made(hmac_sha256(seed, &parts.join(&0)))
            }
            Self::Drawn(entropy) => FoundEntropy::Drawn(*entropy),
        }
    }
}

/// The source of the id of one event.
enum FoundEntropy<'e> {
    /// It gives this at each draw.
    Made([u8; 32]),
    /// It draws from this one.
    Drawn(&'e dyn Entropy),
}

impl Entropy for FoundEntropy<'_> {
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
        match self {
            Self::Made(made) => Ok(std::array::from_fn(|at| made[at])),
            Self::Drawn(entropy) => entropy.draw(),
        }
    }
}

#[cfg(test)]
mod tests {
    use hive_core::handle::Handle;
    use hive_core::id::ProjectId;

    use super::*;
    use crate::rules::ids::RuleEntropy;

    fn handle(name: &str) -> SecretRef {
        SecretRef::Handle {
            handle: Handle::try_from(name.to_owned()).expect("a handle"),
        }
    }

    fn pattern(name: &str, project: Option<ProjectId>) -> SecretRef {
        SecretRef::Pattern {
            pattern: name.parse().expect("a name"),
            project,
        }
    }

    fn external(text: &str) -> ExternalId {
        ExternalId::try_from(text.to_owned()).expect("an id")
    }

    #[test]
    fn each_secret_has_an_event_that_says_how_far_it_came() {
        let secrets = [handle("vault:shop/db"), pattern("github-token", None)];
        let (call, tool) = (external("toolu_01"), external("Read"));
        let gave = Gave::Result {
            call: Some(&call),
            tool: &tool,
        };
        let exposed: Vec<Data> = events(gave, &secrets).collect();
        let is = secrets.clone().map(|secret| {
            Data::SecretExposed(Exposed {
                secret,
                harness_id: Some(call.clone()),
                tool: tool.clone(),
            })
        });
        assert_eq!(exposed, is);
        let passed: Vec<Data> = events(Gave::Prompt, &secrets).collect();
        assert!(passed.iter().zip(&secrets).all(|(data, is)| matches!(
            data,
            Data::SecretPassed(Unchecked { door: OpenDoor::TypedPrompt {}, secret: Some(secret), event: None })
                if secret == is
        )));
        let held = Gave::HeldResult {
            call: Some(&call),
            tool: &tool,
        };
        let at = Door::HarnessResult {
            harness_id: Some(call.clone()),
            tool: tool.clone(),
        };
        for (gave, door) in [
            (Gave::Call, Door::Stored {}),
            (Gave::HeldPrompt, Door::TypedPrompt {}),
            (held, at),
        ] {
            let all: Vec<Data> = events(gave, &secrets).collect();
            for (data, secret) in all.iter().zip(&secrets) {
                let Data::SecretCaught(caught) = data else {
                    panic!("{data:?}");
                };
                assert_eq!(caught.allowed(), Ok(()), "{caught:?}");
                assert_eq!((&caught.secret, &caught.door), (secret, &door));
            }
            assert_eq!(all.len(), secrets.len());
        }
        assert_eq!(events(Gave::Prompt, &[]).count(), 0);
    }

    /// The values of a vault with two of them.
    fn finder() -> std::sync::Arc<crate::sanitizer::Values> {
        let (sanitizer, told, _) = crate::sanitizer::tests::guarding();
        told.guards(&[
            ("vault:shop/db", "planted-first-value"),
            ("vault:shop/api", "planted-second-value"),
        ]);
        sanitizer.ready();
        sanitizer.values().expect("an open vault")
    }

    /// Each hook is about one text, and what stands beside it came in another one: the input of a call at its result,
    /// what was typed at its expansion, and the folder of the session in each. The search of the whole input says where
    /// each secret stood, also where it reads the input string by string.
    #[test]
    fn what_is_found_is_told_apart_by_where_it_stood() {
        let (db, api) = (handle("vault:shop/db"), handle("vault:shop/api"));
        let (first, second) = ("a planted-first-value", "a planted-second-value");
        let values = finder();
        let of = |input: &[u8]| {
            let read = hive_rules::sanitizer::input(input, &*values);
            let stood: Vec<Stood> = read.iter().flat_map(|read| read.stood()).collect();
            Found::of(input, &stood)
        };
        let deep = format!("\\{}", "x5c".repeat(20));
        for beside in ["", &deep] {
            let found = |hook: &str, members: serde_json::Value| {
                let mut input = serde_json::json!({
                    "cwd": "/srv/planted-second-value", "hook_event_name": hook, "beside": beside,
                });
                for (name, value) in members.as_object().expect("members") {
                    input[name] = value.clone();
                }
                of(input.to_string().as_bytes())
            };
            let is = |about: About, secrets: &[&SecretRef]| {
                let secrets = secrets.iter().map(|&secret| secret.clone()).collect();
                Some(Found { about, secrets })
            };
            let call = |input: &str, result: &str| serde_json::json!({ "tool_input": { "command": input }, "tool_response": { "stdout": result } });
            let with_both = call(first, second);
            assert_eq!(
                found("PreToolUse", with_both.clone()),
                is(About::Call, &[&db])
            );
            assert_eq!(found("PostToolUse", with_both), is(About::Result, &[&api]));
            assert_eq!(found("PostToolUse", call(first, "done")), None);
            let prompt = |text: String| serde_json::json!({ "prompt": text });
            assert_eq!(
                found(
                    "UserPromptSubmit",
                    prompt(format!("{first} and {second}, {first}"))
                ),
                is(About::Prompt, &[&db, &api])
            );
            // A call that failed says it in words, which the model reads. No other hook has a call that failed.
            let error = serde_json::json!({ "tool_input": {}, "error": first });
            assert_eq!(
                found("PostToolUseFailure", error.clone()),
                is(About::Result, &[&db])
            );
            assert_eq!(found("StopFailure", error), None);
            // The hook of a typed command has the line that was typed, which the hook of the prompt told.
            let typed =
                serde_json::json!({ "command_args": first, "prompt": format!("/deploy {first}") });
            assert_eq!(found("UserPromptExpansion", typed), None);
            assert_eq!(found("SessionStart", serde_json::json!({})), None);
        }
        assert_eq!(of(first.as_bytes()), None);
        // One that nobody can place is taken for one of the text.
        let input = br#"{"hook_event_name":"UserPromptSubmit","prompt":"a"}"#;
        let stood = Stood {
            at: None,
            secret: db.clone(),
        };
        let found = Found::of(input, &[stood]).expect("it is told");
        assert_eq!(found.secrets, [db]);
    }

    /// The time of the tests.
    fn at() -> hive_core::time::Timestamp {
        hive_core::time::Timestamp::from_unix_millis(1_790_000_000_000).expect("a time")
    }

    /// The event of a turn that began with a prompt.
    fn started() -> Event {
        let at = at();
        Event::new(hive_core::event::EventFields {
            id: EventId::new(at, [1; RANDOM_BYTES]),
            at,
            node: hive_core::id::NodeId::new(at, [2; RANDOM_BYTES]),
            source: Source::Hook,
            run: Some(hive_core::id::RunId::new(at, [3; RANDOM_BYTES])),
            agent: Some(hive_core::id::AgentId::new(at, [4; RANDOM_BYTES])),
            session: Some(hive_core::id::SessionId::new(at, [5; RANDOM_BYTES])),
            turn: Some(hive_core::id::TurnId::new(at, [6; RANDOM_BYTES])),
            actor: None,
            data: Data::TurnStarted(hive_core::event::turn::Started { harness_id: None }),
        })
        .expect("a turn")
    }

    /// A prompt that was held reached no model, and its event says so. The event stands in the envelope of the one
    /// that the hook gave, by Hive.
    #[test]
    fn a_prompt_that_was_refused_did_not_reach_the_model() {
        let (started, clock) = (started(), hive_core::clock::SimulatedClock::new(at()));
        let (db, api) = (handle("vault:shop/db"), handle("vault:shop/api"));
        let found = Found {
            about: About::Prompt,
            secrets: vec![db.clone(), api.clone()],
        };
        let of = |became, caught: &[SecretRef]| {
            let ids = FoundIds::Of([7; SEED_BYTES]);
            let told = found.events(
                std::slice::from_ref(&started),
                (became, caught),
                &clock,
                &ids,
            );
            let told = told.expect("they are made");
            assert_eq!(told.untold, 0);
            let data = told.events.into_iter().map(|event| {
                assert_eq!(event.turn, started.turn);
                assert_eq!(event.source, Source::Hive);
                event.into_fields().data
            });
            data.collect::<Vec<Data>>()
        };
        // A decision that names one of them did not hold a prompt that went on all the same.
        for caught in [&[][..], std::slice::from_ref(&db)] {
            let passed = of(Became::WentOn, caught);
            assert_eq!(passed.len(), 2);
            let is_passed = |data: &Data| matches!(data, Data::SecretPassed(_));
            assert!(passed.iter().all(is_passed));
        }
        // Of one that was held, the event of the decision says those that it names, and the others have one of their own.
        for (named, are) in [(vec![], vec![&db, &api]), (vec![db.clone()], vec![&api])] {
            let held = of(Became::KeptBack, &named);
            let secrets: Vec<&SecretRef> = (held.iter())
                .map(|data| match data {
                    Data::SecretCaught(caught) => {
                        assert_eq!(caught.door, Door::TypedPrompt {});
                        &caught.secret
                    }
                    other => panic!("a prompt that was refused did not pass: {other:?}"),
                })
                .collect();
            assert_eq!(secrets, are);
        }
    }

    /// What the adapter makes no event of is counted, so that the daemon can say it: a prompt and a result that went
    /// on, and not the input of a call, which stands in more hooks than one.
    #[test]
    fn what_no_event_can_tell_is_counted() {
        let clock = hive_core::clock::SimulatedClock::new(at());
        let of = |secrets: &[&str]| secrets.iter().map(|name| handle(name)).collect::<Vec<_>>();
        let (one, two) = (
            of(&["vault:shop/db"]),
            of(&["vault:shop/db", "vault:shop/api"]),
        );
        for (about, secrets, untold) in [
            (About::Prompt, one.clone(), 1),
            (About::Result, two, 2),
            (About::Call, one, 0),
        ] {
            let found = Found { about, secrets };
            for (became, untold) in [(Became::WentOn, untold), (Became::KeptBack, 0)] {
                let ids = FoundIds::Of([7; SEED_BYTES]);
                let told = found.events(&[], (became, &[]), &clock, &ids);
                let told = told.expect("nothing is made");
                assert_eq!((told.events.len(), told.untold), (0, untold), "{found:?}");
            }
        }
    }

    /// A hook that comes again gives each secret the id that it had, also where the vault grew since and another is
    /// found before it. No two of them have one id, and none has that of a decision on the same hook.
    #[test]
    fn an_id_is_that_of_the_secret_and_the_hook() {
        let (started, clock) = (started(), hive_core::clock::SimulatedClock::new(at()));
        let ids = |seed: u8, refused: bool, secrets: &[SecretRef]| -> Vec<EventId> {
            let found = Found {
                about: About::Prompt,
                secrets: secrets.to_vec(),
            };
            let ids = FoundIds::Of([seed; SEED_BYTES]);
            let became = if refused {
                Became::KeptBack
            } else {
                Became::WentOn
            };
            let told = found.events(std::slice::from_ref(&started), (became, &[]), &clock, &ids);
            let events = told.expect("they are made").events;
            events.into_iter().map(|event| event.id).collect()
        };
        let project = |n: u8| ProjectId::new(at(), [n; RANDOM_BYTES]);
        let (db, api) = (handle("vault:shop/db"), handle("vault:shop/api"));
        let before = ids(7, false, std::slice::from_ref(&db));
        assert_eq!(before, ids(7, false, &[api.clone(), db.clone()])[1..]);
        let secrets = [
            db,
            api,
            pattern("a-key", None),
            pattern("a-key", Some(project(1))),
            pattern("a-key", Some(project(2))),
        ];
        let mut all = ids(7, false, &secrets);
        all.extend(ids(7, true, &secrets));
        all.extend(ids(8, false, &secrets));
        let seed = [7; SEED_BYTES];
        for rules in [RuleEntropy::of(seed), RuleEntropy::of_the_shim(seed)] {
            all.push(draw(&clock, &rules).expect("a seed draws").id(EventId::new));
        }
        let many = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!((all.len(), many), (17, 17));
    }
}
