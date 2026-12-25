//! An adapter of the tests of the daemon that closes what a turn leaves open where the turn ends,
//! from what Hive holds open (`hive_adapter::Known::standing`), as an adapter of a harness whose
//! hooks run beside it does, so that the tests of the hub play the closings without the adapter of
//! a real harness. It reads the input of a hook of Claude Code, and the points that the adapter of
//! the skeleton reads it hands to that adapter. Of the others it reads five, under the rules that
//! follow, and skips the rest:
//!
//! - `PreToolUse` calls a tool, keyed by the harness's id of the call. Where the ends of its turn
//!   (`hive_adapter::Known::turn_ends`) hold one of the session's own agent at or after its time,
//!   it closes the call at once, at the time of the first such end: `refused` with `deny` after an
//!   end that finished, and `interrupted` after one that was interrupted.
//! - `PermissionRequest` asks a permission, under a made id.
//! - `PostToolUse` ends the call `ok`, with the decision `allow` that let it run.
//! - `Stop` ends the turn, under a made id, and refuses each call of the session's own agent in
//!   the turn that stands: `deny` and `refused`.
//! - `Interrupt` ends the turn as interrupted, under a made id. Where its reason is
//!   `permission_denied`, each request of the turn that stands refuses the latest open call of
//!   its tool that no other request took, and where no request of the turn stands, the latest
//!   call refused; every other call that stands is `interrupted`.
//!
//! Each closing is keyed by the call that it closes, and has the time of the input that closes.

use std::collections::BTreeSet;

use hive_adapter::{
    Adapter, Asked, Control, Cx, Declaration, Input, ObserveError, Observed, OpenCall, Skipped,
    Tested, Tree,
};
use hive_claude::adapter::ClaudeCode;
use hive_core::clock::draw;
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, Kind, KindName, Source, permission, tool, turn,
};
use hive_core::id::{ExternalId, TurnId};
use hive_core::spine::TurnEndCause;
use hive_core::time::Timestamp;
use hive_rules::contract::{Answer, Point};

/// The adapter of the tests that closes (the module doc).
pub(crate) struct Closer {
    adapter: ClaudeCode,
    declaration: Declaration,
}

impl Closer {
    pub(crate) fn new() -> Self {
        let adapter = ClaudeCode::observing();
        let mut declaration = adapter.declaration().clone();
        // The writers that the adapter of Claude Code declares, and those of the kinds that this one
        // writes with no key or with a made id.
        let writers = &mut declaration.writers;
        writers
            .unkeyed
            .insert(KindName::of::<turn::Ended>(), Source::Hook);
        writers
            .unidentified
            .insert(KindName::of::<permission::Requested>(), Source::Hook);
        Self {
            adapter,
            declaration,
        }
    }
}

/// The fields of the input of a hook that the adapter reads.
#[derive(serde::Deserialize)]
struct Hook {
    hook_event_name: String,
    session_id: String,
    prompt_id: Option<String>,
    tool_name: Option<String>,
    tool_use_id: Option<String>,
    tool_input: Option<Box<serde_json::value::RawValue>>,
    reason: Option<String>,
}

/// How an end of a turn closes what stands.
#[derive(Clone, Copy)]
enum Closing {
    /// Each call is refused.
    Refuse,
    /// The call of each request is refused, and every other call interrupted.
    RefuseAsked,
    /// Each call is interrupted.
    Interrupt,
}

/// A hook of a turn, in its session.
struct Place<'a> {
    tree: Tree,
    turn: TurnId,
    cx: &'a Cx<'a>,
}

impl Place<'_> {
    fn write(&self, observed: &mut Observed, id: EventId, at: Timestamp, data: Data) {
        let fields = EventFields {
            id,
            at,
            node: self.cx.node,
            source: Source::Hook,
            run: Some(self.tree.run),
            agent: Some(self.tree.agent),
            session: Some(self.tree.session),
            turn: Some(self.turn),
            actor: None,
            data,
        };
        match Event::new(fields) {
            Ok(event) => observed.events.push(event),
            Err(_) => observed.skipped.push(Skipped::Unreadable {
                what: "an input whose event breaks a rule of its kind",
            }),
        }
    }

    fn keyed<K: Kind>(&self, call: &ExternalId) -> EventId {
        EventId::derived(&EventKey {
            session: self.tree.session,
            kind: KindName::of::<K>(),
            harness_id: call.clone(),
        })
    }

    fn made(&self) -> Option<EventId> {
        draw(self.cx.clock, self.cx.entropy)
            .ok()
            .map(|draw| draw.id(EventId::new))
    }

    /// The end of `call` at `at` as `outcome`, with the decision `deny` of a call refused and
    /// `allow` of one that ran.
    fn finished(
        &self,
        observed: &mut Observed,
        call: &OpenCall,
        at: Timestamp,
        outcome: tool::ToolOutcome,
    ) {
        let Some(id) = &call.harness_id else {
            return;
        };
        let verdict = match outcome {
            tool::ToolOutcome::Refused => Some(permission::PermissionVerdict::Deny),
            tool::ToolOutcome::Ok => Some(permission::PermissionVerdict::Allow),
            _ => None,
        };
        if let Some(verdict) = verdict {
            let decided = permission::Decided {
                harness_id: Some(id.clone()),
                tool: call.tool.clone(),
                verdict,
            };
            let key = self.keyed::<permission::Decided>(id);
            self.write(observed, key, at, decided.into());
        }
        let finished = tool::Finished {
            harness_id: Some(id.clone()),
            tool: call.tool.clone(),
            outcome,
        };
        let key = self.keyed::<tool::Finished>(id);
        self.write(observed, key, at, finished.into());
    }

    fn called(&self, observed: &mut Observed, call: ExternalId, tool: ExternalId) {
        let now = self.cx.clock.now();
        let called = tool::Called {
            harness_id: Some(call.clone()),
            tool: tool.clone(),
            class: None,
        };
        self.write(
            observed,
            self.keyed::<tool::Called>(&call),
            now,
            called.into(),
        );
        let ends = self.cx.known.turn_ends(self.tree.session, self.turn);
        let first = ends
            .iter()
            .filter(|ended| ended.agent == self.tree.agent && now <= ended.end.at)
            .min_by_key(|ended| ended.end.at);
        let Some(first) = first else {
            return;
        };
        let open = OpenCall::new(Some(call), tool, self.tree.agent, self.turn);
        match first.end.cause {
            TurnEndCause::Finished {} => {
                self.finished(observed, &open, first.end.at, tool::ToolOutcome::Refused)
            }
            TurnEndCause::Interrupted {} => self.finished(
                observed,
                &open,
                first.end.at,
                tool::ToolOutcome::Interrupted,
            ),
            TurnEndCause::SessionEnded {} => {}
        }
    }

    /// The request, and what its call would do where the input says it.
    fn asked(&self, observed: &mut Observed, tool: ExternalId, input: Option<&str>) {
        let Some(id) = self.made() else {
            return;
        };
        observed
            .asked
            .extend(input.map(|input| Asked::new(id, input.to_owned())));
        let requested = permission::Requested {
            harness_id: None,
            tool,
            class: None,
        };
        self.write(observed, id, self.cx.clock.now(), requested.into());
    }

    fn ended(&self, observed: &mut Observed, cause: TurnEndCause, closing: Closing) {
        let Some(id) = self.made() else {
            return;
        };
        let now = self.cx.clock.now();
        self.write(observed, id, now, turn::Ended::of(cause).into());
        let standing = self.cx.known.standing(self.tree.session);
        let calls: Vec<&OpenCall> = standing
            .calls
            .iter()
            .filter(|call| call.agent == self.tree.agent && call.turn == self.turn)
            .collect();
        let refused: BTreeSet<usize> = match closing {
            Closing::Refuse => (0..calls.len()).collect(),
            Closing::Interrupt => BTreeSet::new(),
            Closing::RefuseAsked
                if !standing
                    .requests
                    .iter()
                    .any(|asked| asked.turn == self.turn) =>
            {
                calls.len().checked_sub(1).into_iter().collect()
            }
            Closing::RefuseAsked => {
                let mut refused = BTreeSet::new();
                let asked = standing.requests.iter().filter(|request| {
                    request.agent == self.tree.agent && request.turn == self.turn
                });
                for request in asked {
                    let latest = (0..calls.len())
                        .rev()
                        .find(|at| !refused.contains(at) && calls[*at].tool == request.tool);
                    refused.extend(latest);
                }
                refused
            }
        };
        for (at, call) in calls.iter().enumerate() {
            let outcome = if refused.contains(&at) {
                tool::ToolOutcome::Refused
            } else {
                tool::ToolOutcome::Interrupted
            };
            self.finished(observed, call, now, outcome);
        }
    }
}

impl Adapter for Closer {
    fn declaration(&self) -> &Declaration {
        &self.declaration
    }

    fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
        let Ok(hook) = serde_json::from_slice::<Hook>(input.bytes) else {
            return self.adapter.observe(input, cx);
        };
        if ![
            "PreToolUse",
            "PermissionRequest",
            "PostToolUse",
            "Stop",
            "Interrupt",
        ]
        .contains(&hook.hook_event_name.as_str())
        {
            return self.adapter.observe(input, cx);
        }
        let mut observed = Observed::default();
        let id = |text: Option<&str>| text.and_then(|text| ExternalId::from_reported(text).ok());
        let (Some(session), Some(prompt)) =
            (id(Some(&hook.session_id)), id(hook.prompt_id.as_deref()))
        else {
            observed.skipped.push(Skipped::BadId { what: "an id" });
            return Ok(observed);
        };
        let tree = cx.known.session(&session).unwrap_or_else(|| {
            Tree::by_hand(
                &self.declaration.harness,
                self.declaration.session_ids,
                cx.node,
                &session,
            )
        });
        let place = Place {
            turn: TurnId::derived(tree.session, &prompt),
            tree,
            cx,
        };
        let tool = id(hook.tool_name.as_deref());
        match (hook.hook_event_name.as_str(), tool) {
            ("PreToolUse", Some(tool)) => {
                if let Some(call) = id(hook.tool_use_id.as_deref()) {
                    place.called(&mut observed, call, tool);
                }
            }
            ("PermissionRequest", Some(tool)) => {
                let input = hook.tool_input.as_ref().map(|input| input.get());
                place.asked(&mut observed, tool, input);
            }
            ("PostToolUse", Some(tool)) => {
                if let Some(call) = id(hook.tool_use_id.as_deref()) {
                    let ran = OpenCall::new(Some(call), tool, place.tree.agent, place.turn);
                    let now = cx.clock.now();
                    place.finished(&mut observed, &ran, now, tool::ToolOutcome::Ok);
                }
            }
            ("Stop", _) => place.ended(&mut observed, TurnEndCause::Finished {}, Closing::Refuse),
            ("Interrupt", _) => {
                let closing = if hook.reason.as_deref() == Some("permission_denied") {
                    Closing::RefuseAsked
                } else {
                    Closing::Interrupt
                };
                place.ended(&mut observed, TurnEndCause::Interrupted {}, closing);
            }
            _ => observed.skipped.push(Skipped::BadId { what: "a tool" }),
        }
        Ok(observed)
    }

    fn reply(&self, point: Point, answer: &Answer, tested: Option<&Tested>) -> Vec<u8> {
        self.adapter.reply(point, answer, tested)
    }

    fn control(&self) -> Option<&dyn Control> {
        None
    }
}
