//! The tool that runs in a session, from the events of its tool calls.
//!
//! A person who reads along sees nothing new while a tool runs for minutes. The event log knows of
//! the call before the harness writes its result, so the view says what runs and since when. It
//! says so beside the conversation, never as a line of it.
//!
//! The events are to be asked for by the session alone. The daemon finds those by an index, and it
//! reads its whole log for a list that is narrowed by a kind or an agent as well, which takes many
//! seconds where the log is long. So the kinds and the agent are picked here: the calls and their
//! ends, and the turns, at whose start and end no call of before still runs.

use std::collections::BTreeMap;

use hive_api::contract::cursor::Cursor;
use hive_api::contract::live::{EventItem, EventPage};
use hive_core::event::{Data, Event, ReadEvent};
use hive_core::id::AgentId;
use hive_core::time::Timestamp;

/// The calls of a session that did not finish.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Running {
    /// The cursor of the last event read, which the next page starts after.
    after: Option<Cursor>,
    /// The calls, by the harness's id of each, or by the event's where the harness gives none.
    open: BTreeMap<String, (String, Timestamp)>,
    /// Whether an event says that Hive launched the session.
    launched: bool,
    /// Whether an event did not read in this build, which may be the launch.
    unread: bool,
}

impl Running {
    /// The cursor to ask for events after, or `None` before the first page.
    pub fn after(&self) -> Option<&Cursor> {
        self.after.as_ref()
    }

    /// Takes a page of the events of the session: those of `agent`, or of every agent where that is
    /// `None`. Whether more follow it.
    pub fn take(&mut self, page: &EventPage, agent: Option<AgentId>) -> bool {
        for item in &page.items {
            match item {
                EventItem::Read { event, .. } => match event.read() {
                    Ok(ReadEvent::Read(event)) => {
                        if agent.is_none() || event.agent == agent {
                            self.event(&event);
                        }
                    }
                    _ => self.unread = true,
                },
                EventItem::Unread { .. } => self.unread = true,
                _ => {}
            }
            self.after = Some(item.cursor().clone());
        }
        match &page.next {
            Some(next) => {
                self.after = Some(next.clone());
                true
            }
            None => false,
        }
    }

    /// Takes one event.
    fn event(&mut self, event: &Event) {
        match &event.data {
            Data::ToolCalled(called) => {
                let id = called
                    .harness_id
                    .as_ref()
                    .map_or_else(|| event.id.to_string(), |id| id.as_str().to_owned());
                self.open
                    .insert(id, (called.tool.as_str().to_owned(), event.at));
            }
            Data::ToolFinished(finished) => match &finished.harness_id {
                Some(id) => {
                    self.open.remove(id.as_str());
                }
                // Without an id of the harness the end is that of the tool's oldest call.
                None => {
                    let oldest = (self.open.iter())
                        .filter(|(_, (tool, _))| tool == finished.tool.as_str())
                        .min_by_key(|(_, (_, at))| *at)
                        .map(|(id, _)| id.clone());
                    if let Some(id) = oldest {
                        self.open.remove(&id);
                    }
                }
            },
            Data::TurnStarted(_) | Data::TurnEnded(_) => self.open.clear(),
            Data::SessionLaunched(_) => self.launched = true,
            _ => {}
        }
    }

    /// Whether Hive launched the session, as an event of it says. `None` where none says so and one did not
    /// read, as of a newer daemon.
    pub fn is_launched(&self) -> Option<bool> {
        (self.launched || !self.unread).then_some(self.launched)
    }

    /// The call that was made last of those that did not finish: the tool, and since when.
    pub fn last(&self) -> Option<(String, Timestamp)> {
        self.open.values().max_by_key(|(_, at)| *at).cloned()
    }
}

#[cfg(test)]
mod tests {
    use hive_core::strategy::examples;
    use serde_json::{Value, json};

    use super::*;

    /// The event of an example of `hive-core` of a tool call, with this kind, second and data. A
    /// reader takes an id as its writer gave it.
    fn event(kind: &str, second: u32, data: &Value) -> Value {
        let example = examples()
            .into_iter()
            .find(|event| matches!(event.data, Data::ToolCalled(_)))
            .expect("an example of a call");
        let mut event = serde_json::to_value(&example).expect("an event is written");
        event["kind"] = json!(kind);
        event["at"] = json!(format!("2026-12-06T10:00:{second:02}.000Z"));
        event["data"] = data.clone();
        event["id"] = json!(format!("019af463-8f9b-7004-8203-0405060708{second:02}"));
        event
    }

    fn called(second: u32, id: Option<&str>, tool: &str) -> Value {
        let data = json!({ "harness_id": id, "tool": tool, "class": null });
        event("tool.called", second, &data)
    }

    fn finished(second: u32, id: Option<&str>, tool: &str) -> Value {
        let data = json!({ "harness_id": id, "tool": tool, "outcome": "ok" });
        event("tool.finished", second, &data)
    }

    fn page(events: &[Value], next: Option<&str>) -> EventPage {
        let items: Vec<Value> = (1..)
            .zip(events)
            .map(|(at, event)| {
                json!({
                    "state": "read", "cursor": format!("store.{at}"), "again": false,
                    "event": event, "stored_version": 1,
                })
            })
            .collect();
        serde_json::from_value(json!({
            "cursor": "store.99", "at": "2026-12-06T10:01:00.000Z", "narrowed": null,
            "items": items, "next": next,
        }))
        .expect("a page")
    }

    fn last_of(events: &[Value]) -> Option<String> {
        let mut running = Running::default();
        assert!(!running.take(&page(events, None), None));
        running.last().map(|(tool, _)| tool)
    }

    #[test]
    fn the_call_that_runs_is_the_last_that_did_not_finish() {
        let calls = [called(1, Some("a"), "Bash"), called(2, Some("b"), "Read")];
        assert_eq!(last_of(&calls).as_deref(), Some("Read"));
        let mut one = calls.to_vec();
        one.push(finished(3, Some("b"), "Read"));
        assert_eq!(last_of(&one).as_deref(), Some("Bash"));
        one.push(finished(4, Some("a"), "Bash"));
        assert_eq!(last_of(&one), None);
    }

    #[test]
    fn a_launch_says_that_hive_started_the_session() {
        let mut running = Running::default();
        running.take(&page(&[called(1, None, "Bash")], None), None);
        assert_eq!(running.is_launched(), Some(false));
        let launched = (examples().into_iter())
            .find(|event| matches!(event.data, Data::SessionLaunched(_)))
            .expect("an example of a launch");
        // One that does not read may be the launch.
        let mut later = json!(launched);
        later["version"] = json!(99);
        running.take(&page(&[later], None), None);
        assert_eq!(running.is_launched(), None);
        running.take(&page(&[json!(launched)], None), None);
        assert_eq!(running.is_launched(), Some(true));
    }

    #[test]
    fn a_call_without_an_id_ends_with_the_end_of_its_tool() {
        let mut events = vec![called(1, None, "Bash"), called(2, None, "Read")];
        events.push(finished(3, None, "Read"));
        assert_eq!(last_of(&events).as_deref(), Some("Bash"));
    }

    #[test]
    fn no_call_runs_past_the_end_of_its_turn() {
        let ended = event(
            "turn.ended",
            3,
            &json!({ "cause": { "kind": "interrupted" } }),
        );
        assert_eq!(last_of(&[called(1, Some("a"), "Bash"), ended]), None);
    }

    #[test]
    fn of_an_agent_its_own_calls_and_turns_are_read_alone() {
        let agent = |n: u8| format!("019af463-8f9b-7{n:03}-8203-040506070809");
        let by = |n: u8, mut event: Value| {
            event["agent"] = json!(agent(n));
            event
        };
        let cause = json!({ "cause": { "kind": "interrupted" } });
        let events = [
            by(1, called(1, Some("a"), "Bash")),
            by(2, called(2, Some("b"), "Read")),
            by(2, event("turn.ended", 3, &cause)),
        ];
        let last = |whose: Option<u8>| {
            let whose = whose.map(|n| agent(n).parse().expect("an id"));
            let mut running = Running::default();
            assert!(!running.take(&page(&events, None), whose));
            // The next page starts after the events of the others too.
            assert_eq!(running.after().map(Cursor::as_str), Some("store.3"));
            running.last().map(|(tool, _)| tool)
        };
        assert_eq!(last(Some(1)).as_deref(), Some("Bash"));
        assert_eq!(last(Some(2)), None);
        assert_eq!(last(None), None);
    }

    #[test]
    fn the_next_page_starts_after_the_last_event_read() {
        let mut running = Running::default();
        assert!(running.after().is_none());
        assert!(running.take(
            &page(&[called(1, Some("a"), "Bash")], Some("store.7")),
            None
        ));
        let after = |running: &Running| running.after().map(|after| after.as_str().to_owned());
        assert_eq!(after(&running).as_deref(), Some("store.7"));
        assert!(!running.take(&page(&[finished(2, Some("a"), "Bash")], None), None));
        assert_eq!(after(&running).as_deref(), Some("store.1"));
        assert_eq!(running.last(), None);
        assert!(!running.take(&page(&[], None), None));
        assert_eq!(after(&running).as_deref(), Some("store.1"));
    }
}
