//! In which folder a call was made, for a request on the stream of its session, which names no folder.
//!
//! A session that Hive launched asks for the permission of a call on its stream. The hook of the call
//! (`PreToolUse`) came before that, and it says where the session worked as it made the call. So the writer
//! keeps the folders of the calls of late ([`Called`]), and the job that raises the item of the request keeps
//! it with that folder where it is the one of the launch (`hub.rs`, `folder_of_the_launch`).
//!
//! No event holds the folder of a call, so these are in memory alone, the last [`MOST`]. Of a call whose hook
//! did not come, or came before a start of the daemon, nothing is known here.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use hive_core::event::{Data, Event};
use hive_core::id::{AgentId, SessionId, WorkspaceId};
use hive_core::needs::NeedsYouId;

/// The most calls that are kept: far more than those that wait for their request at once. The oldest goes
/// first.
pub(super) const MOST: usize = 1024;

/// A folder as the harness named it, with the workspace by which the log knows it.
pub type CalledIn = (WorkspaceId, PathBuf);

/// A call: the item that a request for it has, who made it, and the folder that its hook named, or `None`
/// where it named none and where two hooks of the call do not say the same.
type Call = (NeedsYouId, Option<(AgentId, CalledIn)>);

/// The calls of late.
#[derive(Default, Debug)]
pub struct Called(VecDeque<Call>);

impl Called {
    /// The job of a hook takes `events`, and `named` is the folder that the hook named for a session.
    pub fn take(&mut self, events: &[Event], named: impl Fn(SessionId) -> Option<CalledIn>) {
        for event in events {
            let (Data::ToolCalled(called), Some(session)) = (&event.data, event.session) else {
                continue;
            };
            let Some(call) = &called.harness_id else {
                continue;
            };
            let item = NeedsYouId::derived(session, call);
            let made = event.agent.zip(named(session));
            if let Some((_, known)) = self.0.iter_mut().find(|(of, _)| *of == item) {
                if *known != made {
                    *known = None;
                }
                continue;
            }
            if self.0.len() >= MOST {
                self.0.pop_front();
            }
            self.0.push_back((item, made));
        }
    }

    /// Where `agent` made the call about which `item` asks, as the hook of the call named it.
    pub fn by(&self, agent: AgentId, item: NeedsYouId) -> Option<(WorkspaceId, &Path)> {
        let (_, made) = self.0.iter().find(|(of, _)| *of == item)?;
        let (_, (workspace, folder)) = made.as_ref().filter(|(of, _)| *of == agent)?;
        Some((*workspace, folder))
    }
}
