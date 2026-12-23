//! Why a rule holds a call that the person is asked about.
//!
//! A rule that holds a call leaves it to the person, with a reason. The harness gets the reason as
//! the answer to its hook, and in a session that Hive launched nobody reads it there. So the item
//! of the request says it: the writer keeps the holds of late ([`Holds`]), and the job that raises
//! the item puts the rule and its reason into the question (`inbox.rs`, [`asked`](super::asked)).
//!
//! The call is held as it is about to run, and the harness asks for its permission after that, by a
//! hook or on the stream of the session. So a hold is found by the call: by the id that the item of
//! a request derives from the harness's id of the call. A hold of the request itself is found by its
//! event as well. A request that names no call, as that of a hook, has no hold here after a hold of
//! the call alone, and its question says none. The reverse holds too: a hold of the hook's request
//! alone is not found at the request of the stream, which is another event. In a session that the
//! person started no rule acts, so nothing is held there.
//!
//! The log holds which rule decided and never its reason, which may hold words of the person. So the
//! holds are in memory alone, the last [`MOST`]. After a start of the daemon between a hold and its
//! request, the question says no reason.

use std::collections::VecDeque;

use hive_core::event::{Data, Event, EventId};
use hive_core::name::RuleName;
use hive_core::needs::{NeedsYouId, NeedsYouKind};
use hive_orch::inbox::source::{Id, Raise};
use hive_rules::contract::Go;

/// The most holds that are kept: far more than the calls that wait for their request at once. The
/// oldest goes first.
pub(super) const MOST: usize = 1024;

/// A rule that holds a call, and why.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Hold {
    /// The rule.
    pub rule: RuleName,
    /// The reason that it gives the person.
    pub reason: String,
}

/// What a hold is found by.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Of {
    /// The item of a request for the call.
    Item(NeedsYouId),
    /// The request.
    Request(EventId),
}

/// The holds of late.
#[derive(Default, Debug)]
pub struct Holds(VecDeque<(Of, Hold)>);

impl Holds {
    /// The job of a hook takes `events`, and the list answered `go` to what passed: where a rule
    /// holds it, the calls and the requests among the events are held by that rule.
    pub fn take(&mut self, events: &[Event], go: &Go) {
        let Go::Held { by, reason, .. } = go else {
            return;
        };
        let hold = Hold {
            rule: by.clone(),
            reason: reason.clone(),
        };
        for event in events {
            let (call, request) = match &event.data {
                Data::ToolCalled(called) => (&called.harness_id, None),
                Data::PermissionRequested(asked) => (&asked.harness_id, Some(event.id)),
                _ => continue,
            };
            let item = event.session.zip(call.as_ref());
            let item = item.map(|(session, call)| NeedsYouId::derived(session, call));
            for of in (item.map(Of::Item).into_iter()).chain(request.map(Of::Request)) {
                if self.0.len() >= MOST {
                    self.0.pop_front();
                }
                self.0.push_back((of, hold.clone()));
            }
        }
    }

    /// The hold of what `raise` asks the person about: the last one, where several rules held it at
    /// one point after the other.
    pub fn of(&self, raise: &Raise) -> Option<&Hold> {
        let NeedsYouKind::Permission { request } = raise.kind else {
            return None;
        };
        let mut late = self.0.iter().rev();
        let found = late.find(|(of, _)| match (of, raise.id) {
            (Of::Item(item), Id::Derived(id)) => *item == id,
            (Of::Item(_), Id::Made) => false,
            (Of::Request(of), _) => *of == request,
        });
        found.map(|(_, hold)| hold)
    }
}
