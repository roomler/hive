//! The cache guard: a prompt that nobody typed does not wake a large cold session. It is held.
//!
//! The guard is an enforcing rule built into Hive. It stands on the point where a prompt is
//! submitted, and holds a prompt that nobody typed (a schedule, a message, a finished worker) where
//! the session's cache is cold at the time of the ask and its context is at least as large as the
//! installation's setting. Rotating the session and replaying the prompt are block B35's.
//!
//! It fails open: where Hive cannot be reached, the prompt goes in, as the page of the
//! interceptor says of a cache guard. It is answered at the home, where the projection of the
//! cache is ([`CacheClocks`]). Where Hive knows nothing of the session's cache, it holds nothing.
//!
//! It is on only where the installation's file of rules has the table `[cache_guard]`.
//!
//! Beside it, [`answers`] keeps the answers to the items of the inbox with the person, and [`launches`] the
//! yes to what a launch takes up. An input
//! that holds half of a character is read for the rest of it ([`halves`]), and a call that no rule
//! refused is then held for the person ([`unread`]).

pub mod answers;
pub mod halves;
pub mod launches;
pub mod unread;

use std::sync::Arc;

use hive_core::id::SessionId;
use hive_core::name::RuleName;
use hive_core::time::Timestamp;

use crate::contract::{
    Action, Answered, Ask, Point, Rule, Runner, Subject, Typed, Unreachable, Verdict,
};

/// The name of the guard in the list.
pub const NAME: &str = "cache-guard";

/// The reason of a hold by the guard.
pub const REASON: &str = "the session's cache is cold and its context is large, so Hive holds a prompt that nobody typed";

/// What the guard reads of a session's cache, through the daemon.
pub trait CacheClocks: Send + Sync {
    /// The session's cache at `at`, or `None` where Hive knows nothing of it.
    fn at(&self, session: SessionId, at: Timestamp) -> Option<CacheNow>;
}

/// A session's cache at one time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CacheNow {
    /// Whether the cache of the clock that the session's last request moved is warm.
    pub warm: bool,
    /// The tokens of the session's context, which a cold start writes again.
    pub context: u64,
}

/// The settings of the guard, from the table `[cache_guard]` of the file of rules.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GuardSettings {
    /// The tokens of context from which a session is large.
    pub large: u64,
}

/// The cache guard.
pub struct CacheGuard {
    name: RuleName,
    settings: GuardSettings,
    clocks: Arc<dyn CacheClocks>,
}

impl CacheGuard {
    /// The guard with its settings, reading the caches through `clocks`.
    pub fn new(settings: GuardSettings, clocks: Arc<dyn CacheClocks>) -> Self {
        let name = NAME
            .parse()
            .unwrap_or_else(|error| unreachable!("{NAME} is a name of a rule: {error:?}"));
        Self {
            name,
            settings,
            clocks,
        }
    }

    /// The settings it holds by.
    pub fn settings(&self) -> GuardSettings {
        self.settings
    }
}

impl Rule for CacheGuard {
    fn name(&self) -> &RuleName {
        &self.name
    }

    fn points(&self) -> &[Point] {
        &[Point::PromptSubmitted]
    }

    fn runs(&self) -> Runner {
        Runner::Code
    }

    fn reports_only(&self) -> bool {
        false
    }

    fn unreachable(&self) -> Unreachable {
        Unreachable::Open
    }

    fn answered(&self) -> Answered {
        Answered::Home
    }

    fn evaluate(&self, ask: &Ask) -> Option<Verdict> {
        let Subject::Prompt {
            typed: Typed::Nobody,
            ..
        } = &ask.subject
        else {
            return None;
        };
        let now = self.clocks.at(ask.session?, ask.at)?;
        (!now.warm && now.context >= self.settings.large).then(|| {
            Verdict::Act(Action::Hold {
                reason: REASON.to_owned(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use hive_core::id::{NodeId, RANDOM_BYTES};
    use hive_core::time::Timestamp;

    use super::*;
    use crate::contract::Through;

    const LARGE: u64 = 100_000;

    /// The caches of the sessions of a test, by the session, known only at the time of the asks
    /// of the tests, so that a guard that reads the cache at another time finds none.
    struct Caches(BTreeMap<SessionId, CacheNow>);

    impl CacheClocks for Caches {
        fn at(&self, session: SessionId, when: Timestamp) -> Option<CacheNow> {
            (when == at())
                .then(|| self.0.get(&session).copied())
                .flatten()
        }
    }

    fn at() -> Timestamp {
        Timestamp::from_unix_millis(1_700_000_000_000).unwrap_or_else(|error| panic!("{error:?}"))
    }

    fn session(byte: u8) -> SessionId {
        SessionId::new(at(), [byte; RANDOM_BYTES])
    }

    /// The guard over one session, 1, with the cache given, or none.
    fn guard(cache: Option<CacheNow>) -> CacheGuard {
        let caches = cache.map(|now| (session(1), now)).into_iter().collect();
        CacheGuard::new(GuardSettings { large: LARGE }, Arc::new(Caches(caches)))
    }

    fn prompt(typed: Typed, of: u8) -> Ask {
        let mut ask = Ask::new(
            Point::PromptSubmitted,
            Through::Hook,
            at(),
            NodeId::new(at(), [3; RANDOM_BYTES]),
            Subject::Prompt {
                text: "Go on.".to_owned(),
                typed,
            },
        );
        ask.session = Some(session(of));
        ask
    }

    fn cold(context: u64) -> Option<CacheNow> {
        Some(CacheNow {
            warm: false,
            context,
        })
    }

    #[test]
    fn a_prompt_that_nobody_typed_into_a_large_cold_session_is_held() {
        for context in [LARGE, LARGE + 1, u64::MAX] {
            assert_eq!(
                guard(cold(context)).evaluate(&prompt(Typed::Nobody, 1)),
                Some(Verdict::Act(Action::Hold {
                    reason: REASON.to_owned()
                })),
                "a cold session of {context} tokens"
            );
        }
    }

    #[test]
    fn a_typed_prompt_a_warm_cache_a_small_context_or_an_unknown_cache_holds_nothing() {
        let cases = [
            ("a typed prompt", cold(LARGE), prompt(Typed::Person, 1)),
            (
                "a warm cache",
                Some(CacheNow {
                    warm: true,
                    context: LARGE,
                }),
                prompt(Typed::Nobody, 1),
            ),
            ("a small context", cold(LARGE - 1), prompt(Typed::Nobody, 1)),
            ("an unknown cache", None, prompt(Typed::Nobody, 1)),
            ("another session", cold(LARGE), prompt(Typed::Nobody, 2)),
        ];
        for (what, cache, ask) in cases {
            assert_eq!(guard(cache).evaluate(&ask), None, "{what}");
        }
        let mut no_session = prompt(Typed::Nobody, 1);
        no_session.session = None;
        assert_eq!(guard(cold(LARGE)).evaluate(&no_session), None, "no session");
        let call = Ask::new(
            Point::PromptSubmitted,
            Through::Hook,
            at(),
            NodeId::new(at(), [3; RANDOM_BYTES]),
            Subject::Lifecycle,
        );
        assert_eq!(guard(cold(LARGE)).evaluate(&call), None, "no prompt");
    }

    #[test]
    fn the_guard_stands_on_the_prompt_alone_and_fails_open() {
        let guard = guard(None);
        assert_eq!(guard.name().as_str(), NAME);
        assert_eq!(guard.points(), [Point::PromptSubmitted]);
        assert_eq!(guard.runs(), Runner::Code);
        assert!(!guard.reports_only());
        assert_eq!(guard.unreachable(), Unreachable::Open);
        assert_eq!(guard.answered(), Answered::Home);
        assert_eq!(guard.settings(), GuardSettings { large: LARGE });
    }
}
