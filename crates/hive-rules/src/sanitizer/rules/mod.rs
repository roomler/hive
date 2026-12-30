//! The rules of the sanitizer at the points of a session that Hive launched: at the prompt, at the call of
//! a tool and at its result (`docs/concepts/sanitizer.md`, the doors). A list asks them before every other
//! rule ([`crate::contract::SanitizerRules`]), but for the last one, which it asks after every other ([`last`]).
//!
//! | Rule | Point | What it does | Where nobody can be asked |
//! |---|---|---|---|
//! | [`PROMPT`] | a prompt is submitted | holds it, and says where the value stands and of which handle | open: what the person types passes |
//! | [`CALL`] | a tool or a worker is about to start | refuses it | closed |
//! | [`FILES`] | the same | refuses a read of a file that holds secrets, and a command that prints the environment ([`Judged`]) | closed |
//! | [`RESULT`] | the result of a tool is back | gives it on with each value masked | open: the tool has run, so nothing can be refused, and whoever could not ask writes words in its place |
//! | [`UNREAD`], the last | a tool is about to run | asks the person about a call that is too long for the rule on files to read | closed |
//!
//! They hold always:
//!
//! - **Only where the harness lets an answer act.** The ask of a session that the person started by hand
//!   lets nothing be held, refused or rewritten ([`Ask::can`]), and no rule asks what stands in it: that is
//!   found afterwards.
//! - **No rule searches a text** (`seen.rs`), writes over one or reads the words of a call. Whoever makes the ask
//!   did, and the rules go by what they are told ([`Look`]). A rule only copies the result that goes on, which is of
//!   [`SEARCHED_MOST`] bytes at the most. Where the list gives no answer in time all the same, whoever made the ask
//!   has what goes on in its hands and gives that.
//! - **Nothing that is unchecked is sent.** While the values of the vault cannot be read, a prompt is held
//!   and a call is refused, also where nothing was found. A result has come already: it is masked by what
//!   is known, and found again when the vault opens. What was not searched to its end is held and refused as
//!   well, and of a result words stand in its place.
//! - **A question comes after every refusal.** The first rule that holds a call ends the answer, so a hold at
//!   the head of the list would put to the person what a rule of theirs forbids, and one yes would let it run.
//! - **A reason names the secret and the place, and never the value** nor how long it is. The names that
//!   stand in it, of a handle and of a member of the input, are searched as well, since a name could hold a
//!   value of another secret.

use std::sync::Arc;

use hive_core::event::tool::ToolClass;
use hive_core::name::RuleName;

use super::denied::{GIVEN, Judged, Refused};
use crate::contract::{
    Action, Answer, Answered, Ask, Done, Go, Matched, Point, Rule, Runner, Subject, Unreachable,
    Verdict,
};

mod seen;
#[cfg(test)]
mod tests;

pub use seen::{LAYERS_MOST, OfText, SEARCHED_MOST, Seen, Unsearched, names, seen, seen_in};

/// The rule at the prompt.
pub const PROMPT: &str = "sanitizer-prompt";
/// The rule on the values in a call.
pub const CALL: &str = "sanitizer-call";
/// The rule on the files and the commands that show secrets.
pub const FILES: &str = "sanitizer-files";
/// The rule at the result of a tool.
pub const RESULT: &str = "sanitizer-result";

/// The rule on a call that nobody read, which a list asks last.
pub const UNREAD: &str = "sanitizer-unread";

/// What is known of an ask as the list is asked. All of it was made before.
#[derive(Clone, Debug)]
pub struct Look {
    /// What was seen in it before.
    pub seen: Arc<Seen>,
    /// Whether it was searched by the values that the vault guards now. Where it was not, it was by the patterns
    /// and by the values that were known last, and a text in which nothing was found is unchecked
    /// ([`Guards::unchecked`]).
    pub open: bool,
    /// What the call shows, by the files and the commands that are denied
    /// ([`Denied::judges`](super::Denied::judges)).
    pub shows: Judged,
}

/// Why nobody can say of a text that it holds no secret, though nothing was found in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unchecked {
    /// The vault cannot be read, so its values are not known.
    Vault,
    /// The file `sanitizer.toml` in the home does not read, at this line, so nobody knows what it adds.
    File(u32),
    /// The vault or the file changed after the text was searched.
    Changed,
}

impl Unchecked {
    /// It in words, as the end of a sentence on a text.
    fn words(self) -> String {
        match self {
            Self::Vault => {
                "the vault cannot be read now, so nobody looked for its values in it".to_owned()
            }
            Self::File(line) => format!(
                "the file `sanitizer.toml` in the home of Hive does not read, at line {line}, so nobody looked \
                 for what it adds"
            ),
            Self::Changed => {
                "what the sanitizer looks for changed while it was searched".to_owned()
            }
        }
    }
}

/// What the rules ask, which is what the daemon knows at the time of the ask.
pub trait Guards: Send + Sync {
    /// What stands in the text of `ask`, by the values of the vault, the patterns that ship with Hive and those
    /// that the person adds, and what its call shows. It is asked in the time of the ask, so it gives what is known
    /// and works out nothing.
    fn look(&self, ask: &Ask) -> Look;

    /// Why a text is unchecked where [`Look::open`] says that it is.
    fn unchecked(&self) -> Unchecked {
        Unchecked::Vault
    }
}

/// The rules that are asked before every other, in their order.
pub fn rules(guards: &Arc<dyn Guards>) -> Vec<Arc<dyn Rule>> {
    let calls = &[Point::ToolAboutToRun, Point::WorkerAboutToStart];
    let (open, closed) = (Unreachable::Open, Unreachable::Closed);
    vec![
        rule(PROMPT, &[Point::PromptSubmitted], open, prompt, guards),
        rule(CALL, calls, closed, call, guards),
        rule(FILES, calls, closed, files, guards),
        rule(RESULT, &[Point::ToolResultBack], open, result, guards),
    ]
}

/// Whether one of the rules stands at `point`, so that what the daemon knows is asked there.
pub fn stand_at(point: Point) -> bool {
    matches!(
        point,
        Point::PromptSubmitted
            | Point::ToolAboutToRun
            | Point::WorkerAboutToStart
            | Point::ToolResultBack
    )
}

/// The rule that is asked after every other, so that each refusal stands and is not turned into a question.
pub fn last(guards: &Arc<dyn Guards>) -> Arc<dyn Rule> {
    let calls = &[Point::ToolAboutToRun];
    rule(UNREAD, calls, Unreachable::Closed, unread, guards)
}

/// The answer to `ask` where the list gave none in time: `answer`, that of a list which cannot be reached, with what
/// was known of the text before the ask. Whoever makes the ask calls it, since on that thread a copy of what goes on
/// is in nobody's way. So a prompt in which something was found is held, a call is refused with the reason that the
/// rule has for it, and a result goes on masked. A refusal of `answer` stays, since nobody knows what the other rules
/// would have said.
pub fn unreached(guards: &Arc<dyn Guards>, ask: &Ask, mut answer: Answer) -> Answer {
    let asked = rules(guards);
    let mut asked = asked
        .iter()
        .filter(|rule| rule.points().contains(&ask.point));
    let Some((rule, verdict)) = asked.find_map(|rule| Some((rule.name(), rule.evaluate(ask)?)))
    else {
        return answer;
    };
    let by = rule.clone();
    match &verdict {
        Verdict::Act(Action::Deny { reason }) => {
            let reason = reason.clone();
            answer.go = Go::Refused { by, reason };
        }
        Verdict::Act(Action::Hold { reason }) => {
            answer.go = Go::Held {
                by,
                reason: reason.clone(),
                item: None,
            };
        }
        Verdict::Act(Action::Rewrite { with }) => answer.rewritten = Some(with.clone()),
        _ => unreachable!("no rule of the sanitizer does this: {verdict:?}"),
    }
    answer.matched.push(Matched {
        rule: rule.clone(),
        verdict,
        done: Done::Applied,
    });
    answer
}

/// What the model is told beside a result that goes on cut.
const CUT: &str = "Hive gives on 1 MB of a result at the most, so lists in this one end before their end. What \
                   stands in it is not all that the tool gave.";

/// What the model is told beside a result in which an image or a document gave way.
const WITHHELD: &str = "Hive withheld an image or a document of this result: its data holds a secret, or it is too long \
                        to be searched for one, or it was not searched in time. What stands in its place, an image of \
                        a single point or words, is not what the tool gave. A smaller image can be searched.";

/// What the model is told beside the result that goes on in the place of the one of which this was seen.
fn beside(seen: &Seen) -> Vec<String> {
    [(seen.is_cut(), CUT), (seen.is_without_an_image(), WITHHELD)]
        .into_iter()
        .filter(|(is_so, _)| *is_so)
        .map(|(_, words)| words.to_owned())
        .collect()
}

/// `answer`, that of the list to `ask` or that of [`unreached`], with a word for the model where the result that goes
/// on in it was cut, or where an image in it gave way, which the result does not say itself. Whoever makes the ask
/// calls it.
pub fn says_it_is_cut(guards: &Arc<dyn Guards>, ask: &Ask, mut answer: Answer) -> Answer {
    if answer.rewritten.is_some() && ask.can.and(ask.point.most()).add_context {
        answer.context.extend(beside(&guards.look(ask).seen));
    }
    answer
}

fn rule(
    name: &str,
    points: &'static [Point],
    unreachable: Unreachable,
    says: Says,
    guards: &Arc<dyn Guards>,
) -> Arc<dyn Rule> {
    let name = name
        .parse()
        .unwrap_or_else(|error| unreachable!("{name} is a name of a rule: {error:?}"));
    Arc::new(OfTheSanitizer {
        name,
        points,
        unreachable,
        says,
        guards: Arc::clone(guards),
    })
}

/// What a rule says to an ask.
type Says = fn(&dyn Guards, &Ask) -> Option<Action>;

/// One of the rules.
struct OfTheSanitizer {
    name: RuleName,
    points: &'static [Point],
    unreachable: Unreachable,
    says: Says,
    guards: Arc<dyn Guards>,
}

impl Rule for OfTheSanitizer {
    fn name(&self) -> &RuleName {
        &self.name
    }

    fn points(&self) -> &[Point] {
        self.points
    }

    fn runs(&self) -> Runner {
        Runner::Code
    }

    fn reports_only(&self) -> bool {
        false
    }

    fn unreachable(&self) -> Unreachable {
        self.unreachable
    }

    fn answered(&self) -> Answered {
        Answered::Node
    }

    fn evaluate(&self, ask: &Ask) -> Option<Verdict> {
        (self.says)(&*self.guards, ask).map(Verdict::Act)
    }
}

/// What [`PROMPT`] and [`RESULT`] say of `subject` where nobody searched it, for this reason, for whoever answers in
/// the place of a list that nobody heard, and what the model is told beside a result. Nothing is said of a call, which
/// another rule closes, and of a result that holds no text.
pub fn unsearched(subject: &Subject, why: Unsearched) -> Option<(Action, Vec<String>)> {
    let seen = Seen::not_searched(subject, why);
    let action = match subject {
        Subject::Prompt { .. } => holds(&seen, None).map(|reason| Action::Hold { reason }),
        _ => seen.masked().map(|with| Action::Rewrite {
            with: with.to_owned(),
        }),
    };
    action.map(|action| (action, beside(&seen)))
}

/// Holds a prompt in which a value stands, or which nobody could check.
fn prompt(guards: &dyn Guards, ask: &Ask) -> Option<Action> {
    if !matches!(ask.subject, Subject::Prompt { .. }) || !ask.can.hold {
        return None;
    }
    let Look { seen, open, .. } = guards.look(ask);
    let unchecked = (!open).then(|| guards.unchecked());
    holds(&seen, unchecked).map(|reason| Action::Hold { reason })
}

/// Why a prompt is held of which this was seen, and which was not checked by all that is looked for where
/// `unchecked` says why, or `None` where it is not.
fn holds(seen: &Seen, unchecked: Option<Unchecked>) -> Option<String> {
    let stands = seen.stands();
    let why = match seen.unsearched() {
        Some(why) => {
            let stands = stands.map(|stands| format!(" In it stands {stands}."));
            let again = match why {
                Unsearched::Nobody => "Send it again",
                Unsearched::Silent => "Send it again later",
                Unsearched::Starts => "Send it again in a moment",
                Unsearched::Unknown => "End this session and start another one with Hive",
                Unsearched::Layers => "Send it again without them",
                Unsearched::Long => {
                    "Send a shorter one, which names the file that the rest stands in"
                }
                Unsearched::Stays => "Write the handle in the place of the value and send it again",
            };
            format!("it {}.{} {again}", why.words(), stands.unwrap_or_default())
        }
        None => match stands {
            Some(stands) => format!(
                "in it stands {stands}. Write the handle in the place of the value and send it again"
            ),
            None => {
                let unchecked = unchecked?;
                let again = match unchecked {
                    Unchecked::Vault => "Send it again when the vault is open",
                    Unchecked::File(_) => {
                        "Mend that line, of which `hive check` says what is wrong, and send it again"
                    }
                    Unchecked::Changed => "Send it again",
                };
                format!("{}. {again}", unchecked.words())
            }
        },
    };
    Some(format!(
        "Hive holds this prompt and sent nothing of it: {why}"
    ))
}

/// Refuses a call in whose input a value stands, or which nobody could check.
fn call(guards: &dyn Guards, ask: &Ask) -> Option<Action> {
    let is_a_call = matches!(
        ask.subject,
        Subject::ToolCall { .. } | Subject::Spawn { .. }
    );
    if !is_a_call || !ask.can.refuse {
        return None;
    }
    let Look { seen, open, .. } = guards.look(ask);
    let stands = seen.stands();
    let why = match seen.unsearched() {
        Some(why) => {
            let stands = stands.map(|stands| format!(" In it stands {stands}."));
            let again = match why {
                Unsearched::Nobody | Unsearched::Silent | Unsearched::Starts => {
                    "Make it again, and tell the person where it stays so"
                }
                Unsearched::Unknown => "Tell the person that another session is needed",
                Unsearched::Layers => "Make it again without them",
                Unsearched::Long => "Make it in shorter ones",
                Unsearched::Stays => "Leave the value out",
            };
            let stands = stands.unwrap_or_default();
            format!("its input {}.{stands} {again}", why.words())
        }
        None => match stands {
            Some(stands) => format!(
                "in its input stands {stands}. Leave the value out, and name the handle where the person \
                 has to know which one is meant"
            ),
            None if open => return None,
            None => {
                let why = guards.unchecked().words();
                format!("{why}. Make the call again, and tell the person where it stays so")
            }
        },
    };
    let reason = format!("Hive refuses this call: {why}");
    Some(Action::Deny { reason })
}

/// Whether `ask` is about a call of a tool that the rule on files judges, and the harness lets it be refused.
fn is_judged(ask: &Ask) -> bool {
    matches!(ask.subject, Subject::ToolCall { class: Some(_), .. }) && ask.can.refuse
}

/// How one works with a file that holds secrets.
const UNSEEN: &str = "without showing it, as `source` and `--env-file` do, \
                      and in PowerShell `Get-Content` in a pipe to `ForEach-Object` with `SetEnvironmentVariable`, or ask \
                      the person";

/// Refuses a call that would show a file with secrets or the environment, or of which nobody looked whether it
/// does.
fn files(guards: &dyn Guards, ask: &Ask) -> Option<Action> {
    if !is_judged(ask) {
        return None;
    }
    let what = match guards.look(ask).shows {
        Judged::Passes | Judged::Unread => return None,
        Judged::Nobody => {
            "nobody looked in time whether it shows a file that holds secrets, or the \
                           environment. Make it again, and tell the person where it stays so"
                .to_owned()
        }
        Judged::Refused(Refused::Reads(path)) if path.is_of_hive() => format!(
            "it reads a file in the home of Hive that holds a key or a token, by the rule `{}` of the sanitizer. \
             The commands of Hive read it themselves, so run the one that you need, or ask the person",
            path.as_str()
        ),
        Judged::Refused(Refused::Reads(path)) => format!(
            "it reads a file that holds secrets, by the rule `{}` of the sanitizer. Work with the file {UNSEEN}",
            path.as_str()
        ),
        Judged::Refused(Refused::ReadsBeside(path)) => format!(
            "it reads a file that holds secrets, by the rule `{}` of the sanitizer. The person allowed one file that \
             this rule names in the checkout in which this session runs, and that one is read with {} of the harness, by \
             its whole path, letter for letter as the system spells it. A command, a sign for several files and a tool of \
             a connector are refused with it too. Work with any other file that the rule names {UNSEEN}",
            path.as_str(),
            GIVEN.map(|(tool, _)| format!("`{tool}`")).join(" or "),
        ),
        Judged::Refused(Refused::Runs(command)) => format!(
            "it runs `{command}`, which shows secrets. One variable whose name does not read as that of a secret is \
             shown by `printenv NAME`, and in PowerShell by `$env:NAME`. Whether any other is set is said by \
             `echo ${{NAME:+set}}`, and in PowerShell by `Test-Path env:NAME`. For anything else ask the person"
        ),
        Judged::Refused(Refused::Denied(command)) => format!(
            "it runs `{command}`, which the person denied in `sanitizer.toml`. Go on without it, or ask the person"
        ),
    };
    let reason = format!("Hive refuses this call: {what}");
    Some(Action::Deny { reason })
}

/// Asks the person about a call that is too long or nested too deep to be read, and refuses it where nobody can be asked. The reason says
/// how the work goes on, since the agent reads it where the call is refused, and the person where they are asked.
fn unread(guards: &dyn Guards, ask: &Ask) -> Option<Action> {
    if !is_judged(ask) || guards.look(ask).shows != Judged::Unread {
        return None;
    }
    let runs = matches!(
        ask.subject,
        Subject::ToolCall {
            class: Some(ToolClass::Execute),
            ..
        }
    );
    let reason = if runs {
        "Hive did not read this command, since its input is longer than 16 KiB or nested too deep, so it may show a \
         file that holds secrets, or the environment. Write a long text or script into a file with the tool of the \
         harness that writes files, which is not held for its length, and then run a shorter command that uses that \
         file"
    } else {
        "Hive did not read what this call asks for, since its input is longer than 16 KiB or nested too deep, so it \
         may name a file that holds secrets. Make the call with a shorter input, for fewer files at once"
    };
    let reason = reason.to_owned();
    Some(if ask.can.hold {
        Action::Hold { reason }
    } else {
        Action::Deny { reason }
    })
}

/// Gives a result on with each value masked, and with words in the place of what was not searched.
fn result(guards: &dyn Guards, ask: &Ask) -> Option<Action> {
    if !matches!(ask.subject, Subject::ToolResult { .. }) || !ask.can.rewrite {
        return None;
    }
    let with = guards.look(ask).seen.masked()?.to_owned();
    Some(Action::Rewrite { with })
}
