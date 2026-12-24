//! The tools that Hive replaces, by what each does, as `docs/architecture.md` names them in its
//! section 10. A tool whose place in Hive is not built stays, and the block that builds it takes its
//! line out of [`Tool::stays`].

/// A tool that Hive replaces.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Tool {
    /// The countdown of the cache, the cost and the limits, with buttons, in the status line.
    StatusLine,
    /// What makes an exit wait for a handoff.
    HandoffGuard,
    /// What asks an idle session for a handoff.
    IdleHandoff,
    /// What carries sessions to another account.
    AccountSwitch,
    /// What opens sessions again after a reboot.
    SessionRestore,
    /// What carries the question of a sub-agent through the main session.
    Relay,
    /// The skill of the coordinator, with its guard and its viewer.
    Coordinator,
}

impl Tool {
    /// Every tool, in the order in which they are switched off.
    pub const ALL: [Self; 7] = [
        Self::StatusLine,
        Self::HandoffGuard,
        Self::IdleHandoff,
        Self::AccountSwitch,
        Self::SessionRestore,
        Self::Relay,
        Self::Coordinator,
    ];

    /// The table of the list that names its programs and plugins.
    pub const fn key(self) -> &'static str {
        match self {
            Self::StatusLine => "status_line",
            Self::HandoffGuard => "handoff_guard",
            Self::IdleHandoff => "idle_handoff",
            Self::AccountSwitch => "account_switch",
            Self::SessionRestore => "session_restore",
            Self::Relay => "relay",
            Self::Coordinator => "coordinator",
        }
    }

    /// Its name for the person, as the docs have it.
    pub const fn words(self) -> &'static str {
        match self {
            Self::StatusLine => "the status-line module",
            Self::HandoffGuard => "the handoff guard",
            Self::IdleHandoff => "the idle-handoff timer",
            Self::AccountSwitch => "the account-switch tool",
            Self::SessionRestore => "the session-restore tool",
            Self::Relay => "the relay convention",
            Self::Coordinator => "the coordinator skill",
        }
    }

    /// What Hive has to have shown beside the tool before it is switched off.
    pub const fn shown(self) -> &'static str {
        match self {
            Self::StatusLine => {
                "the countdown of the cache, the cost of the next message and the limits, and a rotation by hand"
            }
            Self::HandoffGuard => "an exit, a clear and a resume that wait for a current handoff",
            Self::IdleHandoff => "a handoff of an idle session while its cache is warm",
            Self::AccountSwitch => {
                "the price of each session across a switch, and a session that goes on under another account"
            }
            Self::SessionRestore => "the sessions of before a reboot, each continued",
            Self::Relay => {
                "the question of a worker in the inbox, and its answer back at the worker"
            }
            Self::Coordinator => "a run of a swarm, from its goal to its merge",
        }
    }

    /// Until when the tool stays in place, for one whose work this build does not do yet: advice to
    /// take it out would leave nobody who does it.
    pub const fn stays(self) -> Option<&'static str> {
        match self {
            Self::StatusLine => Some("until this build rotates an agent, as its buttons do"),
            Self::HandoffGuard => {
                Some("until this build has an exit, a clear and a resume wait for a handoff")
            }
            Self::IdleHandoff => Some("until this build asks an idle session for a handoff"),
            Self::AccountSwitch => {
                Some("until this build continues an agent under another account")
            }
            Self::SessionRestore => {
                Some("until this build continues the agents of before a reboot")
            }
            Self::Relay => Some("until this build brings the question of a worker to the inbox"),
            Self::Coordinator => Some("until phase 3 of the plan"),
        }
    }
}
