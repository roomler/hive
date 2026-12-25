//! A toy adapter, which exists for tests only, so that the suite has an adapter to run against
//! before the fake harness of the test kit exists. It runs the suite by the one line that every
//! adapter's crate writes.
//!
//! Its harness writes a line of JSON per hook, and a transcript whose first line names the version,
//! the session, and the folder, host and user it ran in. It reaches its harness on one level,
//! controls a stand-in harness that records every call that reached it (`control`), and builds its
//! events from the generators of `hive-core`, so that they follow the kinds when those change: it
//! takes an event of the kind from its generator once, and puts in what the line said.

mod control;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use hive_core::clock::draw;
use hive_core::event::permission::Requested;
use hive_core::event::session::Ended;
use hive_core::event::turn::Started;
use hive_core::event::{Data, Event, EventId, EventKey, KindName, Source};
use hive_core::id::{ExternalId, TurnId};
use hive_core::strategy as generate;
use hive_core::time::Timestamp;
use hive_rules::contract::{Answer, Ask, Can, Go, Point, Subject, Through, Typed};
use proptest::strategy::{Strategy, ValueTree};
use serde_json::{Value, json};

use self::control::{ToyControl, ToyHarness};
use super::{Controls, Recording, Take};
use crate::control::Control;
use crate::conversation::{By, Line, Raw, Said as SaidLine, What, Whose};
use crate::declare::{
    AdapterLevel, Capability, Declaration, HarnessVersion, IdScope, Tested, VersionRange,
};
use crate::observe::{
    Adapter, Asked, Cx, Input, ObserveError, Observed, Resume, Skipped, Tree, Warning,
};

/// The toy adapter: its declaration, and an event of each kind it writes, taken from the
/// generators once.
pub(crate) struct Toy {
    declaration: Declaration,
    turn: &'static Event,
    ended: &'static Event,
    request: &'static Event,
    control: ToyControl,
    harness: Arc<ToyHarness>,
}

/// What the lines of the harness have said so far: the version and the harness's id of the
/// session, as the harness gave them.
#[derive(Clone, Default)]
struct Said {
    version: Option<String>,
    session: Option<String>,
}

/// An event of a kind from its generator, the first of its runner that this check takes.
fn template(kind: &KindName, fits: impl Fn(&Event) -> bool) -> Event {
    let name = kind.as_str();
    let generator = generate::generators()
        .into_iter()
        .find(|generator| generator.name == name)
        .unwrap_or_else(|| panic!("hive-core has no generator of {name}"));
    let events = generate::event_of(generator.data);
    let mut runner = generate::runner_of(name);
    (0..1024)
        .find_map(|_| {
            let event = events.new_tree(&mut runner).ok()?.current();
            fits(&event).then_some(event)
        })
        .unwrap_or_else(|| panic!("the generator of {name} drew no event that fits the toy"))
}

/// The events the toy writes, taken once.
fn templates() -> &'static (Event, Event, Event) {
    static TEMPLATES: OnceLock<(Event, Event, Event)> = OnceLock::new();
    TEMPLATES.get_or_init(|| {
        (
            template(&KindName::of::<Started>(), |_| true),
            template(&KindName::of::<Ended>(), |event| event.actor.is_none()),
            template(&KindName::of::<Requested>(), |_| true),
        )
    })
}

/// The version of a text, as hexadecimal digits of its bytes.
fn hex(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02x}")).collect()
}

/// The text of hexadecimal digits of its bytes.
fn unhex(digits: &str) -> Option<String> {
    let bytes: Option<Vec<u8>> = digits
        .as_bytes()
        .chunks(2)
        .map(|pair| {
            core::str::from_utf8(pair)
                .ok()
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
        })
        .collect();
    String::from_utf8(bytes?).ok()
}

pub(crate) fn make() -> Toy {
    let (turn, ended, request) = templates();
    let harness = "toy-harness"
        .parse()
        .unwrap_or_else(|error| panic!("{error:?}"));
    let mut declaration =
        Declaration::new(harness, BTreeSet::from([AdapterLevel::Exec]), IdScope::Node);
    let version = |text: &str| {
        HarnessVersion::from_reported(text).unwrap_or_else(|error| panic!("{text}: {error}"))
    };
    declaration.tested = vec![
        VersionRange::new(version("1.0"), version("1.9"))
            .unwrap_or_else(|| panic!("1.0 is not after 1.9")),
    ];
    declaration.capabilities = BTreeMap::from([
        (
            Capability::EventStream,
            BTreeSet::from([AdapterLevel::Exec]),
        ),
        (
            Capability::BlockingHooks,
            BTreeSet::from([AdapterLevel::Exec]),
        ),
        (Capability::FollowUp, BTreeSet::from([AdapterLevel::Exec])),
        (Capability::Interrupt, BTreeSet::from([AdapterLevel::Exec])),
        (
            Capability::AnswerPermission,
            BTreeSet::from([AdapterLevel::Exec]),
        ),
        (
            Capability::AnswerQuestion,
            BTreeSet::from([AdapterLevel::Exec]),
        ),
        (Capability::Resume, BTreeSet::from([AdapterLevel::Exec])),
    ]);
    declaration.points = BTreeMap::from([
        (
            Point::PermissionRequested,
            Can::new(true, true, false, false),
        ),
        (Point::PromptSubmitted, Can::new(true, false, false, true)),
    ]);
    declaration.writers.unidentified = BTreeMap::from([
        (KindName::of::<Started>(), Source::Hook),
        (KindName::of::<Ended>(), Source::Hook),
    ]);
    let harness = Arc::new(ToyHarness::default());
    Toy {
        control: ToyControl::new(declaration.clone(), Arc::clone(&harness)),
        declaration,
        turn,
        ended,
        request,
        harness,
    }
}

/// The toy controls: a new toy, and the stand-in harness that its control reaches.
pub(crate) fn controls() -> Controls<Toy> {
    let adapter = make();
    let harness = Arc::clone(&adapter.harness);
    Controls::Yes { adapter, harness }
}

pub(crate) fn recording(take: &Take) -> Recording {
    let line = |mut value: Value| {
        value["session"] = Value::from(take.session.as_str());
        if let Some(version) = &take.version {
            value["version"] = Value::from(version.as_str());
        }
        (Source::Hook, format!("{value}\n").into_bytes())
    };
    let inputs = vec![
        line(json!({ "what": "prompt", "text": "Deliver the ticket." })),
        line(json!({ "what": "turn", "id": "prompt-1", "at": 1_000_000 })),
        line(json!({ "what": "turn" })),
        line(json!({
            "what": "permission",
            "id": "call-1",
            "of": "prompt-1",
            "tool": "Bash",
            "input": { "command": "ls" },
        })),
        line(json!({ "what": "end" })),
    ];
    let places = [FOLDER, HOST, USER].map(String::from);
    let mut header = json!({
        "session": take.session,
        "folder": FOLDER,
        "host": HOST,
        "user": USER,
    });
    if let Some(version) = &take.version {
        header["version"] = Value::from(version.as_str());
    }
    let lines = [
        header,
        json!({ "what": "turn", "id": "prompt-1", "at": 1_000_000 }),
        json!({ "what": "turn", "id": "prompt-2", "at": 1_000_500 }),
        json!({ "what": "turn", "id": "prompt-3", "at": 1_001_000 }),
        json!({ "what": "end", "at": 1_002_000 }),
    ];
    let transcript = lines
        .iter()
        .map(|line| format!("{line}\n"))
        .collect::<String>();
    Recording::new(inputs, Some(transcript.into_bytes())).with_places(places.to_vec())
}

/// The folder that the toy's transcript names, a place of a machine.
const FOLDER: &str = "/srv/work/project-a";
/// The host that the toy's transcript names.
const HOST: &str = "build-host-1.example.org";
/// The user that the toy's transcript names.
const USER: &str = "user-a";

impl Toy {
    /// The token of the version said, where it is tested, with a warning where it is not.
    fn tested(&self, said: &Said, observed: &mut Observed) -> Option<Tested> {
        let version = said
            .version
            .as_deref()
            .and_then(|text| HarnessVersion::from_reported(text).ok());
        let Some(version) = version else {
            observed.warnings.push(Warning::NoVersion);
            return None;
        };
        match self.declaration.tested(&version) {
            Ok(tested) => Some(tested),
            Err(untested) => {
                observed.warnings.push(Warning::Untested(untested.version));
                None
            }
        }
    }

    /// The tree of the session said, and the harness's id of it: the tree that Hive gave it where
    /// Hive launched it, and the derived one otherwise. An id that is no external id is never cut:
    /// the reading is reported.
    fn tree(
        &self,
        said: &Said,
        cx: &Cx<'_>,
        observed: &mut Observed,
    ) -> Option<(Tree, ExternalId)> {
        let Some(session) = &said.session else {
            observed.skipped.push(Skipped::Unreadable {
                what: "a line before the harness named its session",
            });
            return None;
        };
        let Ok(id) = ExternalId::from_reported(session) else {
            observed.skipped.push(Skipped::BadId {
                what: "the harness's id of the session",
            });
            return None;
        };
        let tree = cx.known.session(&id).unwrap_or_else(|| {
            Tree::by_hand(
                &self.declaration.harness,
                self.declaration.session_ids,
                cx.node,
                &id,
            )
        });
        Some((tree, id))
    }

    /// An event of the template, with the envelope of this line and the data changed so.
    #[allow(clippy::too_many_arguments)]
    fn event(
        template: &Event,
        id: EventId,
        at: Timestamp,
        source: &Source,
        tree: Tree,
        turn: Option<TurnId>,
        cx: &Cx<'_>,
        change: impl FnOnce(&mut Data),
        observed: &mut Observed,
    ) {
        let mut fields = template.clone().into_fields();
        fields.id = id;
        fields.at = at;
        fields.node = cx.node;
        fields.source = source.clone();
        fields.run = Some(tree.run);
        fields.agent = Some(tree.agent);
        fields.session = Some(tree.session);
        fields.turn = turn;
        change(&mut fields.data);
        match Event::new(fields) {
            Ok(event) => observed.events.push(event),
            Err(_) => observed.skipped.push(Skipped::Unreadable {
                what: "a line whose event breaks a rule",
            }),
        }
    }

    /// What a line lets an answer do at a point, where it asks there: a hook of a tested version,
    /// at a point that the declaration names.
    fn asks(&self, point: Point, tested: Option<&Tested>, source: &Source) -> Option<Can> {
        let can = self.declaration.points.get(&point)?;
        (tested.is_some() && *source == Source::Hook).then_some(*can)
    }

    /// The ask of a hook at a point, of a session whose tree is known, which can take this.
    fn ask(
        &self,
        point: Point,
        can: Can,
        subject: Subject,
        at: Timestamp,
        tree: Tree,
        cx: &Cx<'_>,
    ) -> Ask {
        let mut ask = Ask::new(point, Through::Hook, at, cx.node, subject);
        ask.harness = Some(self.declaration.harness.clone());
        ask.run = Some(tree.run);
        ask.agent = Some(tree.agent);
        ask.session = Some(tree.session);
        ask.can = can;
        ask
    }

    /// One line of the harness, of a session whose tree is known, with the harness's id of it.
    fn line(
        &self,
        line: &Value,
        (tree, session): (Tree, &ExternalId),
        source: &Source,
        tested: Option<&Tested>,
        cx: &Cx<'_>,
        observed: &mut Observed,
    ) {
        let at = line["at"]
            .as_i64()
            .and_then(|millis| Timestamp::from_unix_millis(millis).ok())
            .unwrap_or_else(|| cx.clock.now());
        let writes =
            |map: &BTreeMap<KindName, Source>, kind: KindName| map.get(&kind) == Some(source);
        match line["what"].as_str() {
            Some("turn") => {
                let id = line["id"].as_str().map(ExternalId::from_reported);
                match id {
                    Some(Ok(prompt)) => {
                        let key = EventKey {
                            session: tree.session,
                            kind: KindName::of::<Started>(),
                            harness_id: prompt.clone(),
                        };
                        let turn = TurnId::derived(tree.session, &prompt);
                        let change = |data: &mut Data| {
                            if let Data::TurnStarted(start) = data {
                                start.harness_id = Some(prompt.clone());
                            }
                        };
                        Self::event(
                            self.turn,
                            EventId::derived(&key),
                            at,
                            source,
                            tree,
                            Some(turn),
                            cx,
                            change,
                            observed,
                        );
                    }
                    _ if writes(
                        &self.declaration.writers.unidentified,
                        KindName::of::<Started>(),
                    ) =>
                    {
                        let drawn = draw(cx.clock, cx.entropy)
                            .and_then(|turn| draw(cx.clock, cx.entropy).map(|event| (turn, event)));
                        let Ok((turn, event)) = drawn else {
                            observed.skipped.push(Skipped::NoId { what: "a turn" });
                            return;
                        };
                        let change = |data: &mut Data| {
                            if let Data::TurnStarted(start) = data {
                                start.harness_id = None;
                            }
                        };
                        Self::event(
                            self.turn,
                            event.id(EventId::new),
                            at,
                            source,
                            tree,
                            Some(turn.id(TurnId::new)),
                            cx,
                            change,
                            observed,
                        );
                    }
                    Some(Err(_)) => observed.skipped.push(Skipped::BadId {
                        what: "the harness's id of a prompt",
                    }),
                    None => observed.skipped.push(Skipped::Unreadable {
                        what: "a turn without an id, which only the hook writes",
                    }),
                }
            }
            Some("prompt") => {
                let point = Point::PromptSubmitted;
                let Some(can) = self.asks(point, tested, source) else {
                    return;
                };
                let Some(text) = line["text"].as_str() else {
                    observed.skipped.push(Skipped::Unreadable {
                        what: "a prompt without its text",
                    });
                    return;
                };
                let subject = Subject::Prompt {
                    text: text.to_owned(),
                    typed: Typed::Person,
                };
                observed.ask = Some(self.ask(point, can, subject, at, tree, cx));
            }
            Some("permission") => {
                let tool = line["tool"]
                    .as_str()
                    .and_then(|tool| ExternalId::from_reported(tool).ok());
                let input = serde_json::value::to_raw_value(&line["input"]).ok();
                let id_of = |field: &str| {
                    let id = line[field].as_str()?;
                    ExternalId::from_reported(id).ok()
                };
                let (Some(tool), Some(input), Some(call), Some(prompt)) =
                    (tool, input, id_of("id"), id_of("of"))
                else {
                    observed.skipped.push(Skipped::Unreadable {
                        what: "a permission without its tool, its call or its prompt",
                    });
                    return;
                };
                let key = EventKey {
                    session: tree.session,
                    kind: KindName::of::<Requested>(),
                    harness_id: call.clone(),
                };
                let request = EventId::derived(&key);
                let change = |data: &mut Data| {
                    if let Data::PermissionRequested(asks) = data {
                        *asks = Requested {
                            harness_id: Some(call),
                            tool: tool.clone(),
                            class: None,
                        };
                    }
                };
                Self::event(
                    self.request,
                    request,
                    at,
                    source,
                    tree,
                    Some(TurnId::derived(tree.session, &prompt)),
                    cx,
                    change,
                    observed,
                );
                if (observed.events.iter()).any(|event| event.id == request) {
                    let words = input.get().to_owned();
                    observed.asked.push(Asked::new(request, words));
                }
                let point = Point::PermissionRequested;
                let Some(can) = self.asks(point, tested, source) else {
                    return;
                };
                let subject = Subject::ToolCall {
                    tool,
                    class: None,
                    input,
                };
                observed.ask = Some(self.ask(point, can, subject, at, tree, cx));
            }
            Some("end") => {
                // The end is keyed as the core keys it, through `Ended::reported`. The toy's
                // harness names no prompt in its end, so the end has a made id, and the hook alone
                // writes it, as the declaration names.
                if *source != Source::Hook || cx.known.ended(tree.session).is_some() {
                    return;
                }
                let Ok(event) = draw(cx.clock, cx.entropy) else {
                    observed.skipped.push(Skipped::NoId { what: "an end" });
                    return;
                };
                let change = |data: &mut Data| {
                    if let Data::SessionEnded(end) = data {
                        *end = Ended::reported(end.cause, session, None);
                    }
                };
                Self::event(
                    self.ended,
                    event.id(EventId::new),
                    at,
                    source,
                    tree,
                    None,
                    cx,
                    change,
                    observed,
                );
            }
            _ => observed.skipped.push(Skipped::Unreadable {
                what: "a line the toy does not read",
            }),
        }
    }

    /// A hook: one line that says the version and the session.
    fn hook(&self, bytes: &[u8], cx: &Cx<'_>) -> Observed {
        let mut observed = Observed::default();
        let Ok(line) = serde_json::from_slice::<Value>(bytes) else {
            observed
                .skipped
                .push(Skipped::Unreadable { what: "a hook" });
            return observed;
        };
        let said = Said {
            version: line["version"].as_str().map(str::to_owned),
            session: line["session"].as_str().map(str::to_owned),
        };
        let tested = self.tested(&said, &mut observed);
        observed.tested.clone_from(&tested);
        if let Some((tree, session)) = self.tree(&said, cx, &mut observed) {
            self.line(
                &line,
                (tree, &session),
                &Source::Hook,
                tested.as_ref(),
                cx,
                &mut observed,
            );
        }
        observed
    }

    /// A part of a transcript: what the resume says of the parts before, and then its lines.
    fn import(&self, input: Input<'_>, cx: &Cx<'_>) -> Observed {
        let mut observed = Observed::default();
        let mut said = input.resume.map(read).unwrap_or_default();
        for bytes in input.bytes.split(|byte| *byte == b'\n') {
            if bytes.is_empty() {
                continue;
            }
            let Ok(line) = serde_json::from_slice::<Value>(bytes) else {
                observed.skipped.push(Skipped::Unreadable {
                    what: "a line of a transcript",
                });
                continue;
            };
            if line.get("what").is_none() {
                said.version = line["version"].as_str().map(str::to_owned);
                said.session = line["session"].as_str().map(str::to_owned);
                continue;
            }
            if let Some((tree, session)) = self.tree(&said, cx, &mut observed) {
                self.line(
                    &line,
                    (tree, &session),
                    input.source,
                    None,
                    cx,
                    &mut observed,
                );
            }
        }
        self.tested(&said, &mut observed);
        observed.resume = Some(written(&said));
        observed
    }
}

/// What the parts before said, from a resume: `v:` and the version, `s:` and the harness's id of
/// the session, each in hexadecimal digits of its bytes, and `x` where the session was named by
/// an id that is no external id.
fn read(resume: &Resume) -> Said {
    let mut said = Said::default();
    for part in resume.as_str().split(',') {
        match part.split_once(':') {
            Some(("v", value)) => said.version = unhex(value),
            Some(("s", value)) => said.session = unhex(value),
            _ if part == "x" => said.session = Some("x".repeat(ExternalId::MAX_LEN + 1)),
            _ => {}
        }
    }
    said
}

/// A resume of what the parts so far said: a version only where it reads as one, and the
/// session's id only where it is an external id, so that it fits in a resume. An id that is not
/// is kept as a mark that the session was named by one, so that the parts after it report their
/// lines as one pass does.
fn written(said: &Said) -> Resume {
    let mut parts = vec![String::from("toy")];
    let version = said
        .version
        .as_deref()
        .filter(|version| HarnessVersion::from_reported(version).is_ok());
    if let Some(version) = version {
        parts.push(format!("v:{}", hex(version)));
    }
    match &said.session {
        Some(session) if ExternalId::from_reported(session).is_ok() => {
            parts.push(format!("s:{}", hex(session)));
        }
        Some(_) => parts.push(String::from("x")),
        None => {}
    }
    Resume::new(parts.join(","))
        .unwrap_or_else(|| panic!("a resume of the toy holds hexadecimal digits and marks only"))
}

impl Adapter for Toy {
    fn declaration(&self) -> &Declaration {
        &self.declaration
    }

    fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
        match input.source {
            Source::Hook => Ok(self.hook(input.bytes, cx)),
            Source::TranscriptImport => Ok(self.import(input, cx)),
            _ => Err(ObserveError::NotMySource),
        }
    }

    fn reply(&self, point: Point, answer: &Answer, tested: Option<&Tested>) -> Vec<u8> {
        let steered = tested.is_some_and(|tested| self.declaration.gives(tested));
        let can = self
            .declaration
            .points
            .get(&point)
            .filter(|_| steered)
            .map_or_else(Can::default, |can| can.and(point.most()));
        let mut reply = serde_json::Map::new();
        match &answer.go {
            Go::Refused { reason, .. } if can.refuse => {
                reply.insert("decision".into(), "block".into());
                reply.insert("reason".into(), reason.as_str().into());
            }
            Go::Held { reason, .. } if can.hold => {
                reply.insert("decision".into(), "wait".into());
                reply.insert("reason".into(), reason.as_str().into());
            }
            _ => {}
        }
        if let Some(rewritten) = answer.rewritten.as_ref().filter(|_| can.rewrite) {
            reply.insert("rewritten".into(), rewritten.get().into());
        }
        if can.add_context && !answer.context.is_empty() {
            reply.insert("context".into(), answer.context.clone().into());
        }
        Value::Object(reply).to_string().into_bytes()
    }

    fn control(&self) -> Option<&dyn Control> {
        Some(&self.control)
    }

    /// The toy's transcript names its session on the first line, which nobody said, and says each
    /// turn and the end in a line of its own, which the toy gives as words of its harness.
    fn read_line(&self, line: &[u8], _whose: Whose) -> Option<Line> {
        if line.iter().all(u8::is_ascii_whitespace) {
            return Some(Line::Passed);
        }
        let Ok(value) = serde_json::from_slice::<Value>(line) else {
            return Some(Line::NoJson);
        };
        let what = value.get("what").and_then(Value::as_str);
        Some(match what {
            None if value.get("folder").is_some() => Line::Passed,
            Some("turn" | "end") => Line::Items(vec![SaidLine {
                at: value["at"]
                    .as_i64()
                    .and_then(|at| Timestamp::from_unix_millis(at).ok()),
                by: By::Harness,
                request: None,
                what: What::Words(Raw::new(what.unwrap_or_default())),
            }]),
            _ => Line::Unknown {
                shape: what.map(str::to_owned),
            },
        })
    }
}

crate::adapter_suite!(make, recording, controls);

/// The toy's own tests, in a module of their own, so that the tests of the suite that the toy runs
/// are the tests of its module alone.
mod tests {
    use std::sync::Arc;

    use hive_core::clock::{SeededEntropy, SimulatedClock};
    use hive_core::cost::Money;
    use hive_core::event::Data;
    use hive_core::event::session::{CarryHow, Ended};
    use hive_core::id::{ExternalId, NodeId, SessionId};
    use hive_core::strategy as generate;
    use hive_core::time::Timestamp;
    use proptest::strategy::{Strategy, ValueTree};

    use super::{make, recording};
    use crate::control::{Alone, CarryOver, Control, ControlError, Launch};
    use crate::declare::HarnessVersion;
    use crate::observe::{Adapter, Cx, Input};
    use crate::suite::{Collected, Facts, StandIn, Take, dialled};

    /// The toy holds a session to no cap and has no mode in which one starts alone, so it refuses a launch
    /// and a carry-over that ask for either, and nothing reaches its harness. The same launch without them
    /// starts.
    #[test]
    fn the_toy_starts_no_session_that_has_a_cap_or_starts_alone() {
        let toy = make();
        let version =
            HarnessVersion::from_reported("1.0").unwrap_or_else(|error| panic!("{error}"));
        toy.harness.install(Some(version));
        let tested = toy
            .control
            .installed()
            .unwrap_or_else(|error| panic!("{error}"));
        let placement = generate::placement()
            .new_tree(&mut generate::runner_of(
                "a launch that the toy cannot start",
            ))
            .unwrap_or_else(|error| panic!("{error}"))
            .current();
        let launch = |cap: Option<Money>, alone: Option<Alone>| {
            let mut launch = Launch::new(
                SessionId::new(Timestamp::MIN, [1; 10]),
                dialled(&placement, &*toy.harness),
                "workspace".into(),
                "profile".into(),
                "the brief".into(),
            );
            launch.cap = cap;
            launch.alone = alone;
            launch
        };
        let sink = || Arc::new(Collected::default());
        let before = toy.harness.reached();
        let cap = Some(Money::from_micros(2_000_000).unwrap_or_else(|error| panic!("{error}")));
        for (cap, alone) in [
            (cap, None),
            (None, Some(Alone::with_no_tool())),
            (None, Some(Alone::reading("work".into()))),
        ] {
            let launched = toy
                .control
                .launch(launch(cap, alone.clone()), &tested, sink());
            assert!(
                matches!(launched, Err(ControlError::Cannot)),
                "{launched:?}"
            );
            let fresh = CarryOver::Fresh {
                launch: launch(cap, alone),
                how: CarryHow::Handoff,
            };
            let carried = toy.control.carry(fresh, &tested, sink());
            assert!(matches!(carried, Err(ControlError::Cannot)), "{carried:?}");
        }
        assert_eq!(toy.harness.reached(), before, "nothing was started");
        let launched = toy.control.launch(launch(None, None), &tested, sink());
        assert!(launched.is_ok(), "{launched:?}");
    }

    /// The end that the toy's harness says is keyed as the core keys it, through
    /// [`Ended::reported`]: the harness names no prompt in its end, so the end names no id of the
    /// harness and has a made id, and the harness's id of the session keys no end.
    #[test]
    fn the_toy_keys_an_end_as_the_core_does() {
        let toy = make();
        let session = "toy-session-1";
        let version =
            HarnessVersion::from_reported("1.0").unwrap_or_else(|error| panic!("{error}"));
        let recording = recording(&Take::new(Some(version), session.to_owned()));
        let at = Timestamp::from_unix_millis(1_000_000).unwrap_or_else(|error| panic!("{error:?}"));
        let (clock, entropy, facts) = (
            SimulatedClock::new(at),
            SeededEntropy::new(7),
            Facts::default(),
        );
        let cx = Cx::new(
            NodeId::new(Timestamp::MIN, [1; 10]),
            &clock,
            &entropy,
            &facts,
        );
        let ends: Vec<_> = recording
            .inputs
            .iter()
            .flat_map(|(source, bytes)| {
                toy.observe(Input::new(source, bytes), &cx)
                    .unwrap_or_else(|error| panic!("the toy refused its own input: {error}"))
                    .events
            })
            .filter_map(|event| match &event.data {
                Data::SessionEnded(end) => Some((event.id, end.clone())),
                _ => None,
            })
            .collect();
        let harness_id =
            ExternalId::from_reported(session).unwrap_or_else(|error| panic!("{error:?}"));
        let [(id, end)] = ends.as_slice() else {
            panic!("the recording of the toy gave the ends {ends:?}, and not one");
        };
        assert_eq!(*end, Ended::reported(end.cause, &harness_id, None));
        assert!(
            !id.is_derived(),
            "the end at no prompt has the derived id {id}, where it has a made id"
        );
    }
}
