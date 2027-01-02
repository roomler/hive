//! What the harness of a session says of its rest, in the words of the reading ([`hive_orch::rotation::read`]).

use hive_claude::launch::rest::Busy;
use hive_orch::rotation::policy::Beside;
use hive_orch::rotation::read::Word;

/// The word on a session of which the part of the daemon that holds its process says `busy`
/// ([`Rests::busy`](crate::daemon::launched::part::Rests::busy)). `waits` is whether the spool holds hooks that the
/// log does not have: what the session did may stand there alone.
pub fn word(busy: Option<Busy>, waits: bool) -> Word {
    let Some(busy) = busy else {
        return if waits {
            Word::Not {
                why: "may have done something that Hive has not taken in yet".to_owned(),
                beside: Beside::Unknown,
            }
        } else {
            Word::Rests
        };
    };
    let beside = match busy {
        Busy::Works | Busy::Asks | Busy::Prompted | Busy::Hook(_) | Busy::Background(_) => {
            Beside::Something
        }
        // Each is over within seconds, so the word of the person is not asked for what Hive is about to know.
        Busy::Behind | Busy::Woken | Busy::Stopped => Beside::Something,
        Busy::Unheld | Busy::Version(_) | Busy::Unread | Busy::Silent => Beside::Unknown,
    };
    Word::Not {
        why: busy.to_string(),
        beside,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_rests_where_its_harness_says_so_and_the_log_has_every_hook() {
        assert_eq!(word(None, false), Word::Rests);
        let why = "may have done something that Hive has not taken in yet".to_owned();
        let beside = Beside::Unknown;
        assert_eq!(word(None, true), Word::Not { why, beside });
        for (busy, beside) in [
            (Busy::Works, Beside::Something),
            (Busy::Asks, Beside::Something),
            (Busy::Prompted, Beside::Something),
            (Busy::Hook("Stop".to_owned()), Beside::Something),
            (Busy::Background(1), Beside::Something),
            (Busy::Unheld, Beside::Unknown),
            (Busy::Behind, Beside::Something),
            (Busy::Version(None), Beside::Unknown),
            (Busy::Unread, Beside::Unknown),
            (Busy::Silent, Beside::Unknown),
            (Busy::Stopped, Beside::Something),
            (Busy::Woken, Beside::Something),
        ] {
            let why = busy.to_string();
            for waits in [false, true] {
                let why = why.clone();
                assert_eq!(word(Some(busy.clone()), waits), Word::Not { why, beside });
            }
        }
    }
}
