//! What the harness of a session says of its rest, in the words of the reading ([`hive_orch::rotation::read`]).

use std::path::Path;

use hive_claude::launch::rest::Busy;
use hive_orch::rotation::policy::Beside;
use hive_orch::rotation::read::Word;

use super::plan::Plan;
use crate::daemon::launched::unstarted;

/// What is said of a session of which the spool holds a hook.
pub const NOT_TAKEN_IN: &str = "may have done something that Hive has not taken in yet";

/// The word on a session of which the part of the daemon that holds its process says `busy`
/// ([`Rests::busy`](crate::daemon::launched::part::Rests::busy)). `waits` is whether the spool holds hooks that the
/// log does not have: what the session did may stand there alone.
pub fn word(busy: Option<Busy>, waits: bool) -> Word {
    let Some(busy) = busy else {
        return if waits {
            Word::Not {
                why: NOT_TAKEN_IN.to_owned(),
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

/// Whether a hook of the session of `plan` lies in the spool of `home` or waits there for its folder, or may: where the
/// spool does not say what it holds, one of the session may lie in it. A hook leaves the one place for the other and the
/// last of them for the log, and is written to the next before it leaves the last. So whoever reads the log after this
/// answer finds what was gone by then.
pub fn waits_in(home: &Path, plan: &Plan) -> bool {
    let harness = plan.harness.as_str();
    unstarted::waits_in(home, harness, plan.session, &plan.harness_id, || {}).unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;

    use super::super::shown::tests::one_plan;
    use super::*;
    use crate::daemon::spool::{self, SPOOL};
    use crate::daemon::stamp::{SEED_BYTES, Stamp};

    /// The log does not have yet what a hook tells that lies in the spool, also one that left it to wait for the folder of
    /// its session, and nobody knows what a spool holds that does not read.
    #[test]
    fn a_hook_that_the_log_does_not_have_yet_is_found_wherever_it_waits() {
        let plan = one_plan();
        let home = Home::new("rotation-hooks").expect("a folder");
        let kept = |second: i64, named: &str| {
            let at = Timestamp::from_unix_millis(1_790_000_000_000 + second * 1_000);
            let (at, seed) = (at.expect("a time"), [4; SEED_BYTES]);
            let body = format!(r#"{{"session_id":"{named}"}}"#);
            let (harness, stamp) = (plan.harness.as_str(), Stamp { at, seed });
            spool::keep(
                home.folder(),
                harness,
                &stamp,
                body.as_bytes(),
                &spool::BOUND,
            )
            .expect("the hook is kept");
        };
        assert!(!waits_in(home.folder(), &plan), "there is no spool");
        kept(0, "another");
        assert!(!waits_in(home.folder(), &plan), "it is of another session");
        kept(1, plan.harness_id.as_str());
        assert!(waits_in(home.folder(), &plan), "it lies in the spool");

        let home = Home::new("rotation-folders").expect("a folder");
        let waits = (home.folder().join(SPOOL).join(plan.harness.as_str())).join("waits");
        fs::create_dir_all(&waits).expect("a folder");
        assert!(!waits_in(home.folder(), &plan), "nothing waits");
        fs::write(waits.join(format!("{}.log", plan.session)), "").expect("a file");
        assert!(waits_in(home.folder(), &plan), "it waits for its folder");

        let home = Home::new("rotation-no-spool").expect("a folder");
        fs::write(home.folder().join(SPOOL), "").expect("a file");
        assert!(waits_in(home.folder(), &plan), "nobody knows what it holds");
    }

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
