//! The seam between what a fake session does and the bytes of one harness.
//!
//! The engine knows steps, and a dialect knows one harness: how it writes a step on each of its
//! surfaces, which flags start it, what it reads on standard input, and what the answer to a hook
//! makes it do. The kit holds one dialect of its own ([`super::native`]). The dialect of a real
//! harness is written from that harness's recorded fixtures by the block that builds its adapter.

use serde::{Deserialize, Serialize};

use super::engine::{Came, Emitted, Surface, Surfaces};
use super::script::{Script, Step};

/// One step of one session, with what a harness states beside it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Said<'a> {
    /// The script of the session.
    pub script: &'a Script,
    /// The time of the step, in milliseconds of Unix time.
    pub at_ms: i64,
    /// The place of the step in its script, from 0, which a harness that numbers its lines
    /// states. It is the same on every surface and in every process that plays the session, so
    /// that what a harness derives from it is the same wherever it is read.
    pub count: u64,
    /// The turn that the step belongs to: the count of the prompt that began it, or `None` outside
    /// a turn. A prompt belongs to the turn it begins, and the end of a turn to the turn it ends.
    pub turn: Option<u64>,
    /// Whether the step is said before it happens or after.
    pub moment: Moment,
    /// The step, as it happened: a tool call with the input that ran and the end that it had.
    pub step: &'a Step,
}

/// Whether a step is said before it happens or after.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Moment {
    /// Before it happens, on a hook that asks whether it may and waits for the answer. Only a
    /// tool call is said so, on the hooks alone, and the answers decide whether it runs and with
    /// which input. Its end is not known yet, and a reader takes none from it.
    Before,
    /// After it happened, as it happened.
    After,
}

/// What the answer to a hook makes the harness do.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// It goes on.
    GoOn,
    /// It does not do what it asked for, and tells its model why.
    Refused(String),
    /// It does what it asked for with this input in place of its own.
    Rewritten(String),
    /// It does not do what it asked for until the person answers, and tells its model why. The
    /// fake harness has nobody to answer, so what was held never happens in its session: a held
    /// tool call is said as one refused with this reason, and a held prompt begins no turn.
    Held(String),
    /// It goes on, and gives its model these texts beside what it asked for, in this order.
    Context(Vec<String>),
    /// The answer does not read. The harness goes on, as a harness does.
    Unread,
}

/// How a harness was started.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Started {
    /// The harness's own id of the session, where a flag gave it.
    pub session: Option<String>,
    /// The session to take up again, where a flag named one.
    pub resume: Option<String>,
    /// Whether the session to take up again is forked.
    pub fork: bool,
    /// The model, where a flag named one.
    pub model: Option<String>,
    /// The first prompt, where a flag gave it.
    pub prompt: Option<String>,
    /// Whether the harness was asked for its version and nothing else.
    pub version_only: bool,
    /// Whether the session is headless: `-p` or `--print`.
    pub print: bool,
    /// The form of the standard input, where a flag named one.
    pub input_format: Option<String>,
    /// The form of the standard output, where a flag named one.
    pub output_format: Option<String>,
    /// Whether the stream of output says everything: `--verbose`.
    pub verbose: bool,
    /// Whether each prompt, and each answer to a request of the session, comes back on the stream of output:
    /// `--replay-user-messages`.
    pub replay: bool,
    /// Whether the stream of output says each hook as it begins and as it ends: `--include-hook-events`.
    pub hook_events: bool,
    /// The tool that answers a call that asks, where a flag named one.
    pub prompt_tool: Option<String>,
    /// The mode of the permissions, where a flag named one.
    pub permission_mode: Option<String>,
    /// The effort, where a flag named one.
    pub effort: Option<String>,
    /// The most that the process may spend, as the number of dollars that a flag gave.
    pub max_budget: Option<String>,
    /// The roles that the session may take, as the JSON text that a flag gave.
    pub agents: Option<String>,
    /// The role that the session takes, where a flag named one.
    pub agent: Option<String>,
    /// The file of the settings of this start alone, where a flag named one.
    pub settings: Option<String>,
}

impl Started {
    /// The harness's own id of the session that a start plays: the one that `--session-id`
    /// names, or the one that `--resume` takes up again. A fork is a new session, which
    /// `--session-id` names.
    pub fn id(&self) -> Result<String, String> {
        match (&self.session, &self.resume, self.fork) {
            (Some(session), None, _) | (Some(session), Some(_), true) => Ok(session.clone()),
            (None, Some(resume), false) => Ok(resume.clone()),
            (Some(session), Some(resume), false) if session == resume => Ok(session.clone()),
            (Some(_), Some(_), false) => Err(
                "`--session-id` and `--resume` name two sessions, and without `--fork` they are one"
                    .into(),
            ),
            (None, Some(_), true) => {
                Err("`--fork` makes a new session, and `--session-id` names none".into())
            }
            (None, None, _) => {
                Err("a session of the fake harness is named by `--session-id` or `--resume`".into())
            }
        }
    }

    /// Whether the start takes its session up again where an earlier process left it: a resume
    /// that is no fork.
    pub fn goes_on(&self) -> bool {
        self.resume.is_some() && !self.fork
    }
}

/// One harness, as the fake harness speaks it.
pub trait Dialect: Send + Sync {
    /// The name of the harness.
    fn harness(&self) -> &str;

    /// One step as the harness writes it, on each of the surfaces that the session has and that
    /// the harness writes this step on, in the order of [`Surface::ALL`].
    fn says(&self, said: &Said<'_>, surfaces: &Surfaces) -> Vec<Emitted>;

    /// What the answer to a hook makes the harness do.
    fn reads(&self, surface: Surface, answer: &[u8]) -> Verdict;

    /// The flags of the harness, read from its command line without the flags of the fake
    /// harness's own.
    fn started(&self, args: &[String]) -> Result<Started, String>;

    /// One line on standard input, as the harness takes it, or `None` for a line that it does
    /// not take.
    fn takes(&self, line: &[u8]) -> Option<Came>;

    /// Why the harness refuses one line on standard input, which ends the session with 1, or
    /// `None` for a line that it reads, whether or not it takes it. A dialect whose harness reads
    /// every line keeps the default, `None`.
    fn refuses(&self, _line: &[u8]) -> Option<String> {
        None
    }

    /// What the harness writes on its standard output at once for one line on its standard
    /// input, before the session takes the line, with its line feed: the answer to a request, or the line
    /// itself where the harness writes it back. A dialect whose harness answers no line on its standard
    /// input keeps the default, `None`.
    fn replies(&self, _line: &[u8]) -> Option<Vec<u8>> {
        None
    }
}
