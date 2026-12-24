//! What is read of the disk for the call of a worker, or of a script that starts some, before the hub
//! takes its hook ([`Reading`]).
//!
//! The job of a hook runs on the one thread that writes the log, and the hub answers under one lock. So
//! neither reads what the files of a place say: the listener does, on a thread that may block, with
//! nothing held.
//!
//! 1. It asks the input for the few members that say whether it is of such a call ([`Call::of`]). Most
//!    inputs are not, and cost a look at their bytes.
//! 2. The hub says in which place the session runs, where its list holds the rule of the router or one of
//!    the file that reads what a worker starts on, and is asked about the session: this home launched it, in
//!    a version that Hive was tested with.
//! 3. The files are read ([`Reading::read`]), and the hub takes the hook with what they say ([`Laid`]). After
//!    them the places of the runs are read that the daemon has not asked yet ([`super::learning`]).
//!
//! The job takes what was read for the place that the session runs in ([`Laid::is_of`]), and reads nothing
//! by itself, whatever was not read: every hook of every session would wait for it. Where the session moved in
//! the moment between, or the list held no such rule when the hook came, the files are as those that came too
//! late. A hook of the spool has them read by the drain, before it hands the hook over.
//!
//! **A read has an end.** The harness waits for the answer, and the person's other rules stand at the same
//! call. So the hook waits for the files for half of the time that its answer has ([`Ahead`]). What was not
//! read by then is late ([`Laid::Late`]): the router is not asked, the other rules answer as ever, and the
//! call says that nothing held its worker, whose price is held for the next one (`super::desk`). The read
//! goes on by itself until it ends, and where [`MOST_UNDER_WAY`] do, the next one is late at once.
//!
//! **The places of the other runs keep no call from its judge.** Where they are not read in that time, or
//! another reading is at them, the router judges the worker by what is known ([`SoFar`]), and the coordinator
//! reads that the budgets may lack what was spent there.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hive_core::id::ExternalId;
use hive_store::projections::tree::places::Place;
use serde::Deserialize;

use super::files::{Grounds, Stands};
use super::learning::Learning;
use super::step::{ASKED, config_of};
use super::types::Types;
use crate::daemon::sources::Deadline;
#[cfg(test)]
use crate::daemon::sources::Hand;

/// The point of a harness at which a tool is about to run.
const POINT: &str = "PreToolUse";

/// The members of the input of a hook that are read here, and none of the rest built.
#[derive(Deserialize)]
struct Input {
    hook_event_name: Option<String>,
    tool_name: Option<String>,
    session_id: Option<String>,
    transcript_path: Option<String>,
}

impl Input {
    fn config(&self) -> Option<PathBuf> {
        let transcript = self.transcript_path.as_deref().map(Path::new)?;
        config_of(transcript).map(Path::to_owned)
    }
}

/// The call of a worker, or of a script that starts some, as the input of its hook says it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Call {
    /// The session, as its harness names it.
    pub session: ExternalId,
    /// The configuration folder of the session.
    pub config: Option<PathBuf>,
}

impl Call {
    /// The call that an input is of, or `None` where it is of none that may spawn a worker.
    pub fn of(body: &[u8]) -> Option<Self> {
        // Each call of a tool comes by here, also one that writes a file of megabytes, so the look has to be
        // quick: a search of a text is, and one that compares at each byte is not.
        let text = std::str::from_utf8(body).ok()?;
        let holds = |word: &str| text.contains(word);
        if !holds(POINT) || !ASKED.iter().any(|tool| holds(&format!("\"{tool}\""))) {
            return None;
        }
        let input: Input = serde_json::from_str(text).ok()?;
        let tool = input.tool_name.as_deref()?;
        if input.hook_event_name.as_deref() != Some(POINT) || !ASKED.contains(&tool) {
            return None;
        }
        Some(Self {
            session: ExternalId::from_reported(input.session_id.as_deref()?).ok()?,
            config: input.config(),
        })
    }
}

/// The most readings that are under way at once. One that hangs, as on a disk that is away, holds a thread
/// until it ends.
pub const MOST_UNDER_WAY: usize = 32;

/// A reading that is under way, which counts until it ended.
struct UnderWay(Arc<AtomicUsize>);

impl UnderWay {
    fn one_of(count: &Arc<AtomicUsize>) -> (Self, bool) {
        let before = count.fetch_add(1, Ordering::SeqCst);
        (Self(Arc::clone(count)), before < MOST_UNDER_WAY)
    }
}

impl Drop for UnderWay {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// What is to be read for a call.
pub struct Reading {
    grounds: Arc<dyn Grounds>,
    learning: Option<Learning>,
    place: Option<Place>,
    config: Option<PathBuf>,
    under_way: Option<UnderWay>,
}

impl Reading {
    /// For a session in `place`, by what `grounds` gives, with the configuration folder `config`, after
    /// `learning`.
    pub fn new(
        grounds: Arc<dyn Grounds>,
        learning: Option<Learning>,
        place: Option<Place>,
        config: Option<PathBuf>,
    ) -> Self {
        Self {
            grounds,
            learning,
            place,
            config,
            under_way: None,
        }
    }

    /// The reading as one of those that `count` counts from now until it ended, or `None` where
    /// [`MOST_UNDER_WAY`] are under way.
    pub fn counted(self, count: &Arc<AtomicUsize>) -> Option<Self> {
        let (one, fits) = UnderWay::one_of(count);
        fits.then_some(Self {
            under_way: Some(one),
            ..self
        })
    }

    /// Reads the files of the place, and then the places of the runs that nobody asked yet, meanwhile
    /// `so_far` gives what was read by then.
    pub fn read(self, so_far: &SoFar) -> Laid {
        let _under_way = self.under_way;
        let place = self.place.as_ref();
        let stands = self.grounds.stands(place);
        let others = self
            .learning
            .and_then(|learning| learning.but_for(place, &stands));
        let mut files = Said {
            stands,
            types: self.grounds.types(place, self.config.as_deref()),
            all: others.is_none(),
        };
        if let Some(others) = others {
            so_far.keeps(Laid::Read {
                place: self.place.clone(),
                files: Box::new(files.clone()),
            });
            files.all = others.learns();
            if files.all {
                // What stands for the place knows the checkouts of every other one then.
                files.stands = self.grounds.stands(place);
            }
        }
        Laid::Read {
            place: self.place,
            files: Box::new(files),
        }
    }
}

/// What a reading that is under way has read, for whoever waits for its end no longer.
#[derive(Clone, Default)]
pub struct SoFar(Arc<Mutex<Option<Laid>>>);

impl SoFar {
    fn keeps(&self, laid: Laid) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(laid);
    }

    /// What was read by now, and what came too late where that is nothing.
    pub fn taken(&self) -> Laid {
        let mut laid = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        laid.take().unwrap_or(Laid::Late)
    }
}

/// A reading ahead that the hook of a call waits for.
pub struct Ahead {
    /// What is to be read, or `None` where too many readings are under way.
    pub reading: Option<Reading>,
    /// How long the hook waits for it.
    pub within: Duration,
    /// What ends the wait of a test in the place of the time.
    #[cfg(test)]
    pub hand: Option<Hand>,
}

impl Ahead {
    /// The end of the wait, from now on.
    pub fn deadline(&self) -> Deadline {
        #[cfg(test)]
        if let Some(hand) = &self.hand {
            return hand.deadline();
        }
        Deadline::after(self.within)
    }
}

/// What the files of a place say.
#[derive(Clone, Debug)]
pub struct Said {
    /// The definition files that stand for the place.
    pub stands: Stands,
    /// The types of workers that the session can call.
    pub types: Types,
    /// Whether the place of each run that may count in a budget was asked by then.
    pub all: bool,
}

/// What was read for a call.
#[derive(Clone, Debug)]
pub enum Laid {
    /// The files of this place were read.
    Read {
        /// The place.
        place: Option<Place>,
        /// What they say.
        files: Box<Said>,
    },
    /// They were not read in time (the module doc).
    Late,
}

impl Laid {
    /// Whether the call of a session in `place` goes by it. What came too late is read by no job.
    pub fn is_of(&self, place: Option<&Place>) -> bool {
        match self {
            Self::Read { place: of, .. } => of.as_ref() == place,
            Self::Late => true,
        }
    }

    /// What the files say, or `None` where they were not read in time.
    pub fn files(&self) -> Option<&Said> {
        match self {
            Self::Read { files, .. } => Some(files.as_ref()),
            Self::Late => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    /// Where the rules are stated.
    const RULES: &str = "the module doc of crates/hive/src/daemon/placing/laid.rs";

    #[test]
    fn a_reading_past_the_most_that_are_under_way_is_not_begun() {
        struct Nothing;
        impl Grounds for Nothing {
            fn stands(&self, _: Option<&Place>) -> Stands {
                unreachable!("nothing is read here")
            }
            fn types(&self, _: Option<&Place>, _: Option<&Path>) -> Types {
                unreachable!("nothing is read here")
            }
        }
        let count = Arc::default();
        let one = || Reading::new(Arc::new(Nothing), None, None, None).counted(&count);
        let mut under_way: Vec<_> = (0..MOST_UNDER_WAY).map(|_| one()).collect();
        assert!(under_way.iter().all(Option::is_some), "{RULES}");
        for _ in 0..2 {
            assert!(one().is_none(), "{RULES}");
        }
        under_way.pop();
        let next = one();
        assert!(next.is_some(), "one ended: {RULES}");
        assert!(one().is_none(), "{RULES}");
        drop((under_way, next));
        assert_eq!(count.load(Ordering::SeqCst), 0, "{RULES}");
    }

    /// The input of a call of the tool `tool`.
    fn input(tool: &str) -> Value {
        json!({
            "hook_event_name": "PreToolUse",
            "session_id": "s1",
            "transcript_path": "/home/ada/.claude/projects/-work-shop/s1.jsonl",
            "tool_name": tool,
            "tool_input": { "prompt": "read it" },
        })
    }

    #[test]
    fn the_input_of_a_call_of_a_worker_is_told_from_every_other() {
        let of = |input: &Value| Call::of(input.to_string().as_bytes());
        for tool in ["Agent", "Task", "Workflow"] {
            let call = of(&input(tool)).unwrap_or_else(|| panic!("{tool}: {RULES}"));
            assert_eq!(call.session.as_str(), "s1", "{tool}: {RULES}");
            let config = call.config.expect("the transcript names the folder");
            assert!(config.ends_with(".claude"), "{tool}: {RULES}");
        }
        let changed = |member: &str, value: Value| {
            let mut input = input("Agent");
            input[member] = value;
            input
        };
        let mut others = vec![
            changed("hook_event_name", json!("PostToolUse")),
            // The words stand in what the session wrote, and name no tool there.
            changed("tool_name", json!("Bash")),
            changed("session_id", Value::Null),
            // The result of a call that asked about the point before one.
            changed("hook_event_name", json!("PostToolUse")),
        ];
        others[1]["tool_input"] = json!({ "command": "Agent", "description": "PreToolUse" });
        others[3]["tool_input"] = json!({ "prompt": "say what \"PreToolUse\" is" });
        for other in others {
            assert_eq!(of(&other), None, "{other}: {RULES}");
        }
        assert_eq!(Call::of(b"\"PreToolUse\" \"Agent\""), None, "{RULES}");
    }

    #[test]
    fn an_input_without_a_transcript_of_the_usual_form_names_no_folder() {
        for path in [Value::Null, json!("s1.jsonl"), json!("/tmp/other/s1.jsonl")] {
            let mut input = input("Agent");
            input["transcript_path"] = path.clone();
            let body = input.to_string();
            let call = Call::of(body.as_bytes()).expect("it is a call all the same");
            assert_eq!(call.config, None, "{path}: {RULES}");
        }
    }
}
