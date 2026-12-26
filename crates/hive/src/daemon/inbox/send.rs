//! The send: the answer to a permission on its way into the session that asked for it.
//!
//! An answer is recorded first, as every command is, and given to its session after that. What is to
//! be given stands in the log alone (`hive_orch::inbox::give`): each answer in force whose request waits
//! still. So the answer of the person, the
//! answer of a standing rule and an answer that a killed daemon left behind go the same way, and none
//! is kept anywhere else.
//!
//! The hub looks for such answers after each job that it kept, and gives each once. One that did not
//! arrive, since the daemon does not hold the session yet or its keeper did not take it, is given
//! again on the tick of the ends, for as long as the log says that it is to be given. So is one of which
//! nothing tells whether it arrived. The keeper of a session gives a request one answer alone and names the
//! first (`launched/part.rs`), so an answer that is given twice, as after a restart, arrives once, and the
//! second time says whether the first one did. Until something says so, an answer that may have arrived is
//! never said to have not. With the setting steer off nothing is given.
//!
//! An answer that was handed over may wait for minutes, where the keeper of its session does not answer. So
//! whoever holds the session asks before each try whether the answer may go still ([`Now::still`]). One that
//! was held back then waits here again.
//!
//! # A yes grants what the person was shown
//!
//! A yes carries the words of the call from the question that the item asked, which is the text that
//! the person read, and from nowhere else ([`Says::Allow`]). Whoever gives it to the session holds those
//! words against the input of the request that waits, byte for byte, and gives nothing where they
//! differ. A yes whose item showed no call, or whose option does not read as the one that lets the call
//! run, is not given at all. A no carries nothing, since refusing another call than the one that was
//! shown grants nothing.
//!
//! A question of the agent waits as such a call does, and a yes answers it with nothing. So it is given the
//! words of the person beside the yes ([`ToSession::words`]), and those as well only where the question that
//! waits is the one that they read.
//!
//! # A yes of a standing rule needs the rule
//!
//! Hours may lie between the yes of a standing rule and its session, as where the daemon was off. So the job
//! that hands it over asks whether the rule stands as the person had confirmed it before the rule gave the
//! yes ([`Standing::behind`]). Where it was taken out or changed since, where the person confirmed the
//! rules anew, and while they are not compared yet or their file does not read, nothing is given. A no of a
//! rule goes in all the same.
//!
//! # What became of it
//!
//! The API has no place yet for what became of an answer, so the daemon says it in its log, once for
//! each answer and each outcome, by the ids of the answer, the item and the session. No word of the
//! call or of the question stands there.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_core::body::BodyRef;
use hive_core::decider::Decider;
use hive_core::event::EventId;
use hive_core::event::permission::PermissionVerdict;
use hive_core::id::{ExternalId, NodeId, SessionId};
use hive_core::needs::NeedsYouId;
use hive_orch::inbox::give::{Give, gives};
use hive_orch::inbox::record::Inbox;
use hive_orch::inbox::source::{PERMISSION_OPTIONS, QUESTION_OPTIONS};
use hive_store::contract::{BlobError, Blobs};

use super::{Behind, Standing, shown};
use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::launched::part::{NotHeld, Outcome};

/// What an answer says of the call that waits.
#[derive(Clone, PartialEq, Eq)]
pub enum Says {
    /// The call may run, as it was shown.
    Allow {
        /// The input of the call as the item showed it to the person, whole. The session is given the
        /// yes only where the call that waits has exactly this input. That the question names the tool of
        /// the request was held before ([`shown`]).
        shown: String,
    },
    /// The call does not run.
    Deny,
}

/// An answer to a permission, for the session that asked. It has no `Debug`, since it holds the words
/// of a call.
#[derive(Clone, PartialEq, Eq)]
pub struct ToSession {
    /// The event that records the answer, by which a session is given it once.
    pub record: EventId,
    /// The session.
    pub session: SessionId,
    /// The harness's id of the call that waits.
    pub call: ExternalId,
    /// What it says.
    pub says: Says,
    /// The words of the person, whole, where the call asks them a question: the yes to that call carries them
    /// as the answer. `None` for a permission and for a no.
    pub words: Option<String>,
}

/// Who is told what became of an answer, once.
pub type Told = Box<dyn FnOnce(Outcome) + Send>;

/// The sessions that the daemon holds, into which an answer goes.
pub trait HeldSessions: Send + Sync {
    /// Takes an answer for its session and returns before the session has it. `told` is called once with
    /// what became of it, and never before the call returned an error.
    ///
    /// A yes goes out only where the call that waits has the input of [`Says::Allow`], byte for byte, with
    /// words beside it or without. Where it has another nothing goes out, and the answer is told as
    /// [`Outcome::ShownAnother`], and where the call that waits holds a secret, as [`Outcome::HoldsASecret`].
    ///
    /// # Errors
    ///
    /// [`NotHeld`], with nothing taken and `told` never called, where it can give that session none.
    fn give(&self, answer: ToSession, told: Told) -> Result<(), NotHeld>;
}

/// The log as the writer of the store sees it while a job hands answers over, with the standing rules that
/// are in force then. What the hub read before it handed that job off may be over.
pub struct Now<'a> {
    /// The writer's own copy of the inbox.
    pub inbox: &'a Inbox,
    /// The standing rules.
    pub standing: &'a Standing,
    /// The node of the home, on which the person confirms the rules.
    pub node: NodeId,
}

impl Now<'_> {
    /// Whether the answer that `record` records may go into its session: the log says that it is to be given,
    /// and what gave it stands behind it. `None` where the standing rules are not compared yet.
    pub fn still(&self, record: EventId) -> Option<bool> {
        let gives = gives(self.inbox);
        let Some(give) = gives.iter().find(|give| give.record == record) else {
            return Some(false);
        };
        match self.behind(give) {
            Behind::Stands => Some(true),
            Behind::Over => Some(false),
            Behind::NotCompared => None,
        }
    }

    /// Whether what gave `give` stands behind it still: the person behind what they answered, whoever gave
    /// it behind a no, which grants nothing, and a standing rule behind its yes only as the module says.
    fn behind(&self, give: &Give) -> Behind {
        if give.verdict == PermissionVerdict::Deny {
            return Behind::Stands;
        }
        let entry = self.inbox.entry(give.item);
        let given = entry.as_ref().and_then(|entry| entry.answer());
        match given.map(|given| (&given.answer.by, given.answer.at)) {
            Some((Decider::Person { .. }, _)) => Behind::Stands,
            Some((Decider::Rule { rule, project }, at)) => {
                let confirmed = self.inbox.confirmed(self.node);
                (self.standing).behind((rule, *project), at, confirmed.as_ref())
            }
            None => Behind::Over,
        }
    }
}

/// What is known of an answer that is given still.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Known {
    /// What the log of the daemon last said of it.
    said: Option<String>,
    /// Whether it may have reached its session at an earlier time, though nothing told that it did.
    may_have: bool,
}

/// Where an answer stands on its way.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Stand {
    /// It was handed over, and nothing was told of it yet.
    OnItsWay(Known),
    /// It did not arrive, or nothing tells whether it did, and it is given again on the next tick.
    Waits(Known),
    /// Nothing more is given of it.
    Done,
}

/// The answers on their way, by the events that record them. It holds those alone that the log says are
/// to be given, so it stays as small as what waits.
#[derive(Clone)]
pub struct Sends {
    sessions: Arc<dyn HeldSessions>,
    stands: Arc<Mutex<BTreeMap<EventId, Stand>>>,
}

impl Sends {
    /// The send into `sessions`.
    pub fn new(sessions: Arc<dyn HeldSessions>) -> Self {
        Self {
            sessions,
            stands: Arc::default(),
        }
    }

    /// Gives the answers to `sessions` from here on. What was told of each so far stands.
    pub fn now_into(&mut self, sessions: Arc<dyn HeldSessions>) {
        self.sessions = sessions;
    }

    fn stands(&self) -> MutexGuard<'_, BTreeMap<EventId, Stand>> {
        self.stands.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The answers of `gives`, all that the log says are to be given now, that are handed over next:
    /// each that was not handed yet, and with `again` those that did not arrive. They count as on their
    /// way from here on, and an answer that is no longer to be given is forgotten.
    pub fn due(&self, gives: Vec<Give>, again: bool) -> Vec<Give> {
        let mut stands = self.stands();
        let to_give: BTreeSet<EventId> = gives.iter().map(|give| give.record).collect();
        stands.retain(|record, _| to_give.contains(record));
        let mut due = Vec::new();
        for give in gives {
            let known = match stands.get(&give.record) {
                None => Known::default(),
                Some(Stand::Waits(known)) if again => known.clone(),
                Some(_) => continue,
            };
            stands.insert(give.record, Stand::OnItsWay(known));
            due.push(give);
        }
        due
    }

    /// Hands each answer of `due` that is still to be given by `now` to its session, with the words of the
    /// call from the question in `blobs`, and says in `diagnostics` what became of each.
    pub fn hand(
        &self,
        due: Vec<Give>,
        now: &Now<'_>,
        blobs: &dyn Blobs,
        diagnostics: &Diagnostics,
    ) {
        let still = gives(now.inbox);
        for give in due {
            // Another answer is in force by now, or its request waits no longer.
            if !still.contains(&give) {
                self.put_back(&[give.record]);
                continue;
            }
            let telling = Telling {
                stands: Arc::clone(&self.stands),
                diagnostics: diagnostics.clone(),
                record: give.record,
                item: give.item,
                session: give.session,
            };
            let says = match now.behind(&give) {
                Behind::Stands => says(&give, now.inbox, blobs),
                Behind::Over => Err(Unsaid::RuleOver),
                Behind::NotCompared => Err(Unsaid::NotCompared),
            };
            let (says, words) = match says {
                Ok(says) => says,
                Err(unsaid) => {
                    telling.settle(Err(unsaid));
                    continue;
                }
            };
            let answer = ToSession {
                record: give.record,
                session: give.session,
                call: give.call,
                says,
                words,
            };
            let when_told = telling.clone();
            let told = Box::new(move |outcome| when_told.settle(Ok(outcome)));
            if self.sessions.give(answer, told).is_err() {
                telling.settle(Err(Unsaid::NotHeld));
            }
        }
    }

    /// Lets each answer of `records` that is still on its way be given again on the next tick, since the
    /// job that would hand it over was not taken.
    pub fn put_back(&self, records: &[EventId]) {
        let mut stands = self.stands();
        for record in records {
            if let Some(stand) = stands.get_mut(record)
                && let Stand::OnItsWay(known) = stand
            {
                *stand = Stand::Waits(std::mem::take(known));
            }
        }
    }
}

/// One answer that was handed over, until something is told of it.
#[derive(Clone)]
struct Telling {
    stands: Arc<Mutex<BTreeMap<EventId, Stand>>>,
    diagnostics: Diagnostics,
    record: EventId,
    item: NeedsYouId,
    session: SessionId,
}

impl Telling {
    /// Keeps what became of the answer, and says it where the log did not say the same of it last.
    fn settle(&self, became: Result<Outcome, Unsaid>) {
        let (record, item) = (self.record, self.item);
        // The first answer to a request is named by the keeper, also where it was this one.
        let became = match became {
            Ok(Outcome::AlreadyAnswered(first)) if first == record => Ok(Outcome::Reached),
            became => became,
        };
        let again = matches!(
            became,
            Ok(Outcome::NotReached | Outcome::Withheld | Outcome::Unknown)
                | Err(Unsaid::NotHeld | Unsaid::Unread | Unsaid::RuleOver | Unsaid::NotCompared)
        );
        let mut stands = self.stands.lock().unwrap_or_else(PoisonError::into_inner);
        let stand = stands.get_mut(&record);
        let before = match &stand {
            Some(Stand::OnItsWay(known) | Stand::Waits(known)) => known.clone(),
            // Nothing more is given of it, or the log says so meanwhile.
            Some(Stand::Done) | None => Known::default(),
        };
        let became = match became {
            Ok(Outcome::Reached | Outcome::AlreadyAnswered(_)) => became,
            // What is told of a later time says nothing of the one at which it may have arrived.
            _ if before.may_have => Ok(Outcome::Unknown),
            became => became,
        };
        let line = format!(
            "hive daemon: the answer {record} to the item {item} {}",
            words(became, self.session)
        );
        if let Some(stand) = stand {
            *stand = if again {
                Stand::Waits(Known {
                    said: Some(line.clone()),
                    may_have: became == Ok(Outcome::Unknown),
                })
            } else {
                Stand::Done
            };
        }
        drop(stands);
        if before.said.as_ref() != Some(&line) {
            self.diagnostics.say(line);
        }
    }
}

/// Why an answer was handed to no session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Unsaid {
    /// The daemon holds no session that it could give it.
    NotHeld,
    /// The store did not read the words that the item showed.
    Unread,
    /// The item showed no call that a yes could let run.
    NotShown,
    /// The standing rule that gave the yes does not stand as the person had confirmed it.
    RuleOver,
    /// The standing rules are not compared with what the person confirmed yet.
    NotCompared,
}

/// What `give` says of the call that waits: a yes with the words of the call that the question showed,
/// and only where the chosen option reads as the one that lets it run. Where that is the one which takes the
/// words of the person, they come with it, as the answer in `inbox` that `give` names holds them.
fn says(give: &Give, inbox: &Inbox, blobs: &dyn Blobs) -> Result<(Says, Option<String>), Unsaid> {
    if give.verdict == PermissionVerdict::Deny {
        return Ok((Says::Deny, None));
    }
    let read = |body: &BodyRef| match blobs.get(body) {
        Ok(bytes) => String::from_utf8(bytes).map_err(|_| Unsaid::NotShown),
        Err(BlobError::Unknown) => Err(Unsaid::NotShown),
        Err(_) => Err(Unsaid::Unread),
    };
    let ([(allow, _), _], [(answer, _), _]) = (PERMISSION_OPTIONS, QUESTION_OPTIONS);
    let chosen = read(&give.chosen)?;
    let words = if chosen == answer {
        let entry = inbox.entry(give.item);
        let given = (entry.as_ref()).and_then(|entry| entry.answer());
        let given = given.filter(|given| given.event == give.record);
        let words = given.and_then(|given| given.answer.text.as_ref());
        Some(read(words.ok_or(Unsaid::NotShown)?)?)
    } else if chosen == allow {
        None
    } else {
        return Err(Unsaid::NotShown);
    };
    let question = read(&give.question)?;
    let shown = shown(&question, &give.tool).ok_or(Unsaid::NotShown)?;
    let shown = shown.to_owned();
    Ok((Says::Allow { shown }, words))
}

/// What the log of the daemon says of an answer, after its ids.
fn words(became: Result<Outcome, Unsaid>, session: SessionId) -> String {
    match became {
        Ok(Outcome::Reached) => format!("reached the session {session}"),
        Ok(Outcome::AlreadyAnswered(first)) => format!(
            "changed nothing: the session {session} was given the answer {first} to the same request before"
        ),
        Ok(Outcome::Gone) => {
            format!("was given to nobody: its request waits no longer in the session {session}")
        }
        Ok(Outcome::AsksAQuestion) => format!(
            "was not given: the call asks a question, which a yes does not answer, and waits on in the session {session}"
        ),
        Ok(Outcome::ShownAnother) => format!(
            "was not given: the call that waits in the session {session} is not the one that its item showed, and it waits on until the person interrupts the session"
        ),
        Ok(Outcome::HoldsASecret) => format!(
            "was not given: Hive keeps the call that waits in the session {session} masked, since it holds a secret or could not be searched for one. A yes would let another call run than the one that asked, and it waits on until the person interrupts the session"
        ),
        Ok(Outcome::NotReached) => format!(
            "did not reach the session {session}, and is given again while its request waits"
        ),
        Ok(Outcome::Withheld) => format!(
            "was held back before the session {session} had it: steer is off, another answer is in force or its standing rule is not known to stand"
        ),
        Ok(Outcome::Unknown) => format!(
            "may have reached the session {session} and may not. It is given again while its request waits, and a session that has it takes it no second time. Where nothing more is said of it, the person looks at the session"
        ),
        Err(Unsaid::NotHeld) => format!(
            "waits: the daemon does not hold the session {session} now, and gives it the answer once it does; or it holds the session and answers none of its version, which was not tested, and the person stops the session"
        ),
        Err(Unsaid::Unread) => format!(
            "waits: the store did not read what the item showed, and the session {session} is given the answer once it does"
        ),
        Err(Unsaid::RuleOver) => format!(
            "is not given to the session {session}: the standing rule that said yes does not stand now as the person had confirmed it, and the call waits on"
        ),
        Err(Unsaid::NotCompared) => format!(
            "waits: the standing rules are not held against what the person confirmed yet, as for a moment after a start or while the inbox.toml of the home does not read, and the session {session} is given the yes of a rule once they are"
        ),
        Err(Unsaid::NotShown) => format!(
            "was not given to the session {session}: its item did not show the call that it would let run"
        ),
    }
}
