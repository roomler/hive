//! Gathering a pack: the lines of a transcript, one after another, into the nine sections of a
//! handoff.
//!
//! [`Gather::line`] takes each line of the transcript in its order, and [`Gather::pack`] gives the
//! pack at any time. Nothing is asked of a model, and nothing is guessed: each thing that a
//! pack says stands in the transcript.
//!
//! | Section | What stands there |
//! |---|---|
//! | Goal | the first prompt |
//! | Done | the tasks that are done, and the summary that the harness made at its last compaction |
//! | In flight | the open tasks, the calls that nothing answered, the lines that did not read, what was begun in the background, and the last words of the agent |
//! | Decisions | what came back when the agent asked the person, and the calls that were refused |
//! | Files | the files that the session changed, and those that it read |
//! | Verification | the last commands, each with how it ended |
//! | Next | the prompts after the first |
//! | Open questions | what the agent asked the person last, where no answer came |
//!
//! **Who said a thing comes from the records and never from a text** ([`prompts`]). The person is named only
//! above a prompt that the log or the transcript marks as theirs. What an agent wrote is a quotation of the
//! agent, whatever its lines claim, and so is a whole handoff that it wrote. A document at the beginning of
//! a session is one only where the log says that the session was launched with it ([`Gather::new`]), and a
//! prompt of whoever gave it otherwise.
//!
//! **A prompt says how far the agent is with it:** not finished, answered already or stopped. One that was
//! stopped is not gone on with unasked. What the next session is to do comes of that ([`Gather::stands`]).
//!
//! **A pack goes on in the next** ([`before`]). Its lists go on behind those of the session, its prompts are
//! the first prompts of the session, and the last words in it stand until an agent said others. So a task
//! that nobody finished is not lost with a session that never spoke of it, and no document stands within
//! another. Of a handoff each section goes on as a quotation of the agent that wrote it.
//!
//! **What cannot be read is not passed over in silence.** A line of the agent or of a prompt that the reader
//! does not know is counted, and the pack says how many there were. A prompt whose words are not known stands
//! as one, with a mark in the place of the words.
//!
//! **A command that the harness carried out by itself asked the agent nothing.** Its line looks like that of a
//! command that did. What it printed follows it, and by that it is told and by no list of names.
//!
//! **What somebody typed is theirs, whatever it looks like.** The lines of the harness are told by their form,
//! and the person can paste one of them. So no form counts where the line names who gave it or the log knows
//! the text, and it stands as it was given. On any other line it counts only where the whole text has it.
//!
//! **A pack is no word of the person,** though it is sent as a prompt. Its first lines say so
//! ([`write()`](crate::handoff::format::write)). Each text that somebody said is a quotation, each line of it
//! behind `| `, or one line of a list, so none of them passes for a line of Hive's ([`show`]). What no person
//! and no agent gave stands under no prompt: the notices of the harness, what its own commands printed, and
//! the question with which Hive asked for a handoff, together with its answer.
//!
//! **A pack has a bound.** Each part is cut at a length of its own, so the next generation starts
//! small whatever the session was: the parts come to less than [`MOST`] bytes together. What is oldest goes
//! first, and what is open and the last word of the person stay. Where something was cut or left out, the
//! pack says so.
//!
//! **Each text passes the sanitizer whole, before it is cut.** A value cut in two is found by
//! nobody. The document that comes of the sections passes it again
//! ([`Carried`](crate::handoff::carried::Carried)). A text that the sanitizer holds back does not
//! stand in the pack, and the pack says that something was held back.

use std::collections::{BTreeMap, VecDeque};

use hive_adapter::{By, Line, Raw, Said, What};
use hive_core::body::BodyRef;
use hive_core::event::session::CarryHow;
use hive_core::event::tool::ToolOutcome;
use hive_core::handle::SecretRef;
use hive_core::task::TaskStatus;

use super::tools::{Does, Prompt, Tools};
use crate::handoff::format::{Sections, Stands, Title, document};
use crate::rotation::kept::{questions, reference};

mod before;
mod prompts;
mod show;

pub use prompts::{Giver, Givers};
pub use show::MOST;

use before::Before;
use prompts::{Asked, Named, Prompts, State};
use show::{ANSWERS, CALLS, COMMANDS, REFUSALS, Words};

/// What stands in the place of a part of a prompt that the reader does not know, and in that of an image.
const NOT_READ: &str = "[something that could not be read]";
const IMAGE: &str = "[an image]";

/// A pack: its sections, and the secrets whose values were masked in them, each once, for whoever
/// records what was caught.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pack {
    /// The sections.
    pub sections: Sections,
    /// The secrets.
    pub masked: Vec<SecretRef>,
}

/// What a transcript has said so far.
#[derive(Clone, Default)]
pub struct Gather {
    tools: Option<&'static Tools>,
    /// What the session was launched with, as the log says it.
    carried: Option<CarryHow>,
    /// What Hive asks an agent for its handoff, and what earlier builds of it asked, as the log names a prompt.
    questions: Vec<BodyRef>,
    /// Whether the agent answers that question now.
    asked: bool,
    /// What it said last to it, where nobody asked it anything after that.
    answer: Option<Raw>,
    /// The document that the session began with, where it began with one.
    before: Before,
    prompts: Prompts,
    /// Whether the first prompt came.
    began: bool,
    /// Whether the agent finished a turn on the work.
    spoke: bool,
    /// Whether the last that the agent did was to say something, which ends a turn.
    rests: bool,
    /// Whether it called a tool in a turn that is not over, whoever began the turn.
    works: bool,
    words: Option<Raw>,
    /// Whether those words ask something. It says nothing while a prompt is open or the agent works.
    asks: bool,
    /// What the agent asked the person with a tool, while no answer came.
    asking: Option<Words>,
    /// What came back when it asked, the latest at the end.
    answers: VecDeque<Raw>,
    /// The last calls that were refused, each with what the harness said of it.
    refusals: VecDeque<(String, Raw)>,
    summary: Option<Raw>,
    /// The files, each with whether the session changed it and the place of its last call.
    files: BTreeMap<String, (bool, u64)>,
    commands: VecDeque<(String, ToolOutcome)>,
    tasks: Vec<Task>,
    /// The calls that no result answered yet, in their order.
    waiting: BTreeMap<u64, Waiting>,
    /// The place of each call that was taken, by its id: a transcript can hold one call twice.
    taken: BTreeMap<String, u64>,
    /// How many calls were taken.
    calls: u64,
    /// What the agent began in the background, the latest at the end. How it ended nothing here says.
    begun: VecDeque<String>,
    /// How many lines did not read that may have held a prompt or an answer.
    unread: u64,
    /// How many calls ended, which places each file.
    ended: u64,
    /// How the turn stood before the command that came last, while nothing came after it.
    before_command: Option<Box<Moment>>,
}

/// What a command changes, and nothing else does it change: a command is a prompt.
#[derive(Clone)]
struct Moment {
    prompts: Prompts,
    began: bool,
    asked: bool,
    answer: Option<Raw>,
    asking: Option<Words>,
    rests: bool,
}

#[derive(Clone)]
struct Task {
    id: String,
    title: String,
    status: TaskStatus,
}

#[derive(Clone)]
struct Waiting {
    tool: Raw,
    does: Option<Does>,
}

impl Waiting {
    /// The call in a few words: its tool, and what it is about.
    fn what(&self) -> String {
        let what = match &self.does {
            Some(
                Does::Read(what)
                | Does::Changed(what)
                | Does::Ran { command: what, .. }
                | Does::Started { title: what, .. }
                | Does::Asks(what),
            ) => what.as_str(),
            _ => "",
        };
        format!("{} {what}", self.tool.as_str())
    }
}

/// How much was gathered, and nothing of what it says.
impl core::fmt::Debug for Gather {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Gather")
            .field("files", &self.files.len())
            .field("tasks", &self.tasks.len())
            .field("waiting", &self.waiting.len())
            .field("unread", &self.unread)
            .field("ended", &self.ended)
            .finish_non_exhaustive()
    }
}

impl Gather {
    /// A pack of a transcript of a harness with these tools. `carried` is what the session was launched
    /// with, as its launch in the log says it, and `None` for one that began with nothing or that the
    /// person started.
    pub fn new(tools: Option<&'static Tools>, carried: Option<CarryHow>) -> Self {
        Self {
            tools,
            carried,
            questions: questions(),
            ..Self::default()
        }
    }

    /// Takes the next line of the transcript. `givers` say who gave the prompts that Hive sent: a line that
    /// names nobody is a prompt where they know its text, also where it has the form of the harness's own.
    pub fn line(&mut self, line: Line, givers: &Givers<'_>) {
        let items = match line {
            Line::Items(items) => items,
            Line::Passed => return,
            Line::Unknown { shape } => {
                // A record of the harness's own that the reader does not know yet is no word of anybody.
                let record = match (self.tools, &shape) {
                    (Some(tools), Some(shape)) => !tools.is_spoken(shape),
                    _ => false,
                };
                if !record {
                    self.passed_over();
                }
                return;
            }
            Line::NoJson => {
                self.passed_over();
                return;
            }
        };
        if let Some(before) = self.before_command.take()
            && self.is_printed(&items, givers)
        {
            self.goes_back_to(*before);
            return;
        }
        // What one line holds of a prompt is one prompt.
        let mut prompt: Option<(By, Vec<String>)> = None;
        for said in items {
            let given = match said.by {
                By::Person | By::Caller => true,
                // An answer names the request that it came with and a prompt names none, so these are the
                // words of a worker in the file of its session.
                By::Unstated => said.request.is_none(),
                _ => false,
            };
            match said.what {
                What::Words(words) if given => {
                    let (_, parts) = prompt.get_or_insert_with(|| (said.by, Vec::new()));
                    parts.push(words.as_str().to_owned());
                }
                What::Image { .. } if given => {
                    let (_, parts) = prompt.get_or_insert_with(|| (said.by, Vec::new()));
                    parts.push(IMAGE.to_owned());
                }
                What::Unknown { .. } if given => {
                    let (_, parts) = prompt.get_or_insert_with(|| (said.by, Vec::new()));
                    parts.push(NOT_READ.to_owned());
                }
                _ => self.said(said),
            }
        }
        if let Some((by, parts)) = prompt {
            self.parts(by, &parts, givers);
        }
    }

    /// Takes note of a line that whoever reads the transcript could not read, or of a block of the agent that the reader
    /// does not know. It may have held a prompt, an answer or a call, so no answer stands behind it.
    pub fn passed_over(&mut self) {
        self.answer = None;
        self.before_command = None;
        self.unread += 1;
    }

    /// How the turn stands now.
    fn moment(&self) -> Moment {
        Moment {
            prompts: self.prompts.clone(),
            began: self.began,
            asked: self.asked,
            answer: self.answer.clone(),
            asking: self.asking.clone(),
            rests: self.rests,
        }
    }

    /// The turn stands as it did then.
    fn goes_back_to(&mut self, moment: Moment) {
        let Moment {
            prompts,
            began,
            asked,
            answer,
            asking,
            rests,
        } = moment;
        self.prompts = prompts;
        self.began = began;
        self.asked = asked;
        self.answer = answer;
        self.asking = asking;
        self.rests = rests;
    }

    /// Whether a line is what a command of the harness's own printed. One that names who gave it is not, nor one
    /// whose text the log knows.
    fn is_printed(&self, items: &[Said], givers: &Givers<'_>) -> bool {
        let given =
            |said: &Said, text: &str| names_a_giver(said.by) || is_known(said.by, text, givers);
        let printed = |said: &Said| match (&said.what, self.tools) {
            (What::Words(words), Some(tools)) if !given(said, words.as_str()) => {
                matches!(tools.prompt(words.as_str()), Prompt::Printed)
            }
            _ => false,
        };
        !items.is_empty() && items.iter().all(printed)
    }

    /// What the agent answered to Hive's question for its handoff, or `None` where it was not asked, said
    /// nothing yet, was prompted again since, or went on behind its answer. It goes on in the same turn where that
    /// one ran already as it took the question in, and in a later one where a hook at the end of its turn or a notice
    /// of work in the background sends it on. No answer tells of what was done after it, so any call takes it back, and so
    /// does what the reader does not know, as a tool that the provider runs itself: it may be one.
    pub fn answer(&self) -> Option<&str> {
        self.answer.as_ref().map(Raw::as_str)
    }

    /// How the work stands, for the next session that goes on from here.
    pub fn stands(&self) -> Stands {
        if self.asking.is_some() {
            Stands::Asks
        } else if self.works || self.prompts.open() {
            Stands::Open
        } else if self.asks {
            Stands::Asks
        } else {
            Stands::Rests
        }
    }

    fn said(&mut self, said: Said) {
        match said.what {
            What::Words(words) => match said.by {
                By::Agent => self.words(words),
                By::Harness => match self.tools.map(|tools| tools.prompt(words.as_str())) {
                    Some(Prompt::Stopped) => self.stopped(),
                    _ => self.stirs(),
                },
                _ => {}
            },
            What::Call { call, tool, input } => {
                if let Some(call) = &call
                    && self.taken.contains_key(call)
                {
                    return;
                }
                self.calls += 1;
                if let Some(call) = &call {
                    self.taken.insert(call.clone(), self.calls);
                }
                self.answer = None;
                if !self.asked {
                    self.rests = false;
                    self.works = true;
                    self.prompts.stand(State::Open);
                }
                let does = self
                    .tools
                    .and_then(|tools| tools.does(tool.as_str(), input.json()));
                if let Some(Does::Asks(question)) = &does {
                    let question = Some(question.as_str()).filter(|asked| !asked.is_empty());
                    self.asking = Some(Words::Raw(Raw::new(question.unwrap_or(NOT_READ))));
                }
                self.waiting.insert(self.calls, Waiting { tool, does });
            }
            What::Result {
                call: Some(call),
                outcome,
                text,
            } => {
                if let Some(waiting) = self
                    .taken
                    .get(&call)
                    .and_then(|place| self.waiting.remove(place))
                {
                    self.ended(waiting, outcome, text);
                }
            }
            What::Compaction {
                text: Some(text), ..
            } => self.summary = Some(text),
            What::Unknown { .. } if said.by == By::Agent => self.passed_over(),
            _ => {}
        }
    }

    /// What the agent says. What it says last in a turn ends the turn, and with it the prompts of the turn
    /// are answered, also where it says that without a word. Its answer to Hive's question is a handoff and no
    /// word on the work.
    fn words(&mut self, words: Raw) {
        let silent = words.as_str().trim().is_empty();
        if self.asked {
            if !silent {
                self.answer = Some(words);
            }
            return;
        }
        if !silent {
            self.answer = None;
        }
        self.asks = asks(words.as_str());
        self.asking = None;
        if !silent {
            self.words = Some(words);
        }
        self.rests = true;
        self.works = false;
        self.spoke = true;
        self.prompts.stand(State::Answered);
    }

    /// Begins a turn, where the one before is over.
    fn turns(&mut self) {
        self.asked = false;
        if self.rests {
            self.rests = false;
            self.prompts.turn();
        }
    }

    /// The harness says something, which begins a turn of its own where the agent rests. While the agent
    /// still writes its handoff it begins none.
    fn stirs(&mut self) {
        if !self.asked || self.answer.is_some() {
            self.turns();
        }
    }

    /// The turn was stopped. Its prompts are not gone on with unasked, also where the agent had said
    /// something. Where the agent rested when Hive asked it for a handoff, that turn alone was stopped and
    /// nothing of the work was. Where it worked, the work was stopped with it.
    fn stopped(&mut self) {
        if self.asked {
            self.asked = false;
            self.answer = None;
            if self.rests {
                return;
            }
        }
        self.prompts.stand(State::Stopped);
        self.prompts.turn();
        self.asking = None;
        self.asks = false;
        self.works = false;
        self.rests = true;
    }

    /// The parts of one line that stand as a prompt. What the harness lays beside the words of somebody is
    /// no part of them. It has a part of its own. Where words follow it in one part, nobody can say whether
    /// the harness or whoever typed them laid it there, so it goes and leaves a mark. A line that holds
    /// nothing else stands as it came, since somebody's words may be in it, and so does one whose whole text the
    /// log knows: all of that was sent.
    fn parts(&mut self, by: By, parts: &[String], givers: &Givers<'_>) {
        let whole = parts.join("\n\n");
        let tools = self.tools.filter(|_| givers.gave(&whole).is_none());
        // The words alone, and the same with a mark where something was left out.
        let (mut words, mut shown) = (Vec::new(), Vec::new());
        for part in parts {
            let Some(kept) = tools.map(|tools| tools.words(part)) else {
                break;
            };
            let laid = part.len() - kept.len();
            if kept.trim().is_empty() {
                continue;
            }
            words.push(kept);
            shown.push(if laid > 0 && names_a_giver(by) {
                let kept = kept.trim_start();
                format!("[{laid} bytes left out, in tags as of the harness]\n{kept}")
            } else {
                kept.to_owned()
            });
        }
        if shown.is_empty() {
            self.prompt(by, whole, Vec::new(), givers);
        } else {
            let words = words.join("\n\n");
            self.prompt(by, shown.join("\n\n"), vec![whole, words], givers);
        }
    }

    /// A prompt. The first one is the goal, and the document that the session was launched with is what it
    /// goes on from, with the words that came with it. `sent` is what the log may know it by beside its text.
    fn prompt(&mut self, by: By, text: String, mut sent: Vec<String>, givers: &Givers<'_>) {
        // Each question ends with its line, and the harness may keep it with other white space around it.
        if (self.questions).contains(&reference(&format!("{}\n", text.trim()))) {
            self.asked = true;
            self.answer = None;
            return;
        }
        let read = match self.tools {
            Some(tools) => tools.prompt(&text),
            None if text.trim().is_empty() => Prompt::Nobody,
            None => Prompt::Asked(text.clone()),
        };
        let text = match read {
            Prompt::Asked(asked) => asked,
            Prompt::Command(command) => {
                self.before_command = Some(Box::new(self.moment()));
                sent.extend(self.tools.and_then(|tools| tools.typed(&text)));
                command
            }
            // The line names who gave it, so it is theirs whatever it looks like.
            _ if names_a_giver(by) && !text.trim().is_empty() => text,
            // So it is where the log knows it. Whether the harness wrote the same of a stop nobody can say, and
            // work that may have been stopped is not gone on with.
            read if is_known(by, &text, givers) => {
                if read == Prompt::Stopped {
                    self.stopped();
                }
                text
            }
            Prompt::Stopped => {
                self.stopped();
                return;
            }
            Prompt::Notice | Prompt::Printed | Prompt::Nobody => {
                self.stirs();
                return;
            }
        };
        self.answer = None;
        self.asking = None;
        self.turns();
        let first = !core::mem::replace(&mut self.began, true);
        let document = self
            .carried
            .filter(|_| first)
            .and_then(|how| Some((how, document(&text)?)));
        let text = match document {
            Some((how, given)) => {
                self.goes_on_from(
                    how == CarryHow::Pack && given.title == Title::Pack,
                    given.stands,
                    &given.sections,
                );
                let after = given.after.trim();
                if after.is_empty() {
                    return;
                }
                self.asking = None;
                sent.clear();
                after.to_owned()
            }
            None => text,
        };
        sent.retain(|other| *other != text);
        let asked = Asked {
            by: Named::Line { by, first },
            sent: sent.into_iter().map(Raw::new).collect(),
            words: Words::Raw(Raw::new(text)),
            state: State::Open,
            now: true,
        };
        if self.prompts.goal.is_none() && !self.before.has_goal() {
            self.prompts.goal = Some(asked);
        } else {
            self.prompts.push(asked);
        }
    }

    /// The session goes on from a document: from a pack of Hive's, or from what an agent wrote.
    fn goes_on_from(&mut self, pack: bool, stands: Stands, sections: &Sections) {
        if pack {
            let (before, prompts) = Before::of_pack(sections);
            self.asking = before.asking();
            self.before = before;
            self.prompts = prompts;
        } else {
            self.before = Before::of_an_agent(sections);
        }
        self.asks = stands == Stands::Asks;
        self.prompts.goes_on(stands == Stands::Open);
    }

    /// What a call did, once its result came. A command counts however it ended, and everything else
    /// only where it went well.
    fn ended(&mut self, waiting: Waiting, outcome: ToolOutcome, result: Raw) {
        self.ended += 1;
        let well = outcome == ToolOutcome::Ok;
        if outcome == ToolOutcome::Refused {
            keep(
                &mut self.refusals,
                (waiting.what(), result.clone()),
                REFUSALS,
            );
        }
        match waiting.does {
            Some(
                Does::Ran {
                    background: true, ..
                }
                | Does::Started {
                    background: true, ..
                },
            ) if well => keep(&mut self.begun, waiting.what(), CALLS),
            Some(Does::Ran { command, .. }) => {
                keep(&mut self.commands, (command, outcome), COMMANDS);
            }
            Some(Does::Asks(_)) => {
                self.asking = None;
                if well {
                    keep(&mut self.answers, result, ANSWERS);
                }
            }
            Some(Does::Read(path)) if well => {
                self.files.entry(path).or_insert((false, 0)).1 = self.ended;
            }
            Some(Does::Changed(path)) if well => {
                self.files.insert(path, (true, self.ended));
            }
            Some(Does::Made(title)) if well => {
                let id = named_id(result.as_str()).unwrap_or_else(|| {
                    // The list numbers its tasks from 1 in the order in which they are made.
                    (self.tasks.len() + 1).to_string()
                });
                self.tasks.push(Task {
                    id,
                    title,
                    status: TaskStatus::Todo,
                });
            }
            Some(Does::Moved { id, status, title }) if well => {
                if let Some(task) = self.tasks.iter_mut().find(|task| task.id == id) {
                    task.status = status.unwrap_or(task.status);
                    if let Some(title) = title {
                        task.title = title;
                    }
                }
            }
            Some(Does::Listed(tasks)) if well => {
                self.tasks = tasks
                    .into_iter()
                    .enumerate()
                    .map(|(at, (title, status))| Task {
                        id: (at + 1).to_string(),
                        title,
                        status,
                    })
                    .collect();
            }
            _ => {}
        }
    }
}

/// Puts a thing behind the others, of which `most` are kept.
fn keep<T>(kept: &mut VecDeque<T>, thing: T, most: usize) {
    if kept.len() == most {
        kept.pop_front();
    }
    kept.push_back(thing);
}

/// Whether a line says who gave what stands on it. The marks of the harness are read on the others alone.
fn names_a_giver(by: By) -> bool {
    matches!(by, By::Person | By::Caller)
}

/// Whether the log knows the text of a line that names nobody.
fn is_known(by: By, text: &str, givers: &Givers<'_>) -> bool {
    by == By::Unstated && !text.trim().is_empty() && givers.gave(text).is_some()
}

/// The signs that end a question: that of most scripts, the wide one, the Arabic and the Greek one.
const ASKS: [char; 4] = ['?', '\u{ff1f}', '\u{61f}', '\u{37e}'];

/// What may stand between the end of a question and that of its line, or the blank after it: what closes a
/// bracket, a quotation or a mark of Markdown.
const CLOSES: [char; 13] = [
    ')', ']', '}', '>', '"', '\'', '*', '_', '~', '`', '\u{201d}', '\u{2019}', '\u{bb}',
];

/// Whether what an agent said last asks something: whether its last line holds the end of a question. It
/// decides only that the next session asks again and begins nothing by itself.
fn asks(words: &str) -> bool {
    let line = words.trim_end().lines().next_back().unwrap_or_default();
    line.split(ASKS).skip(1).any(|after| {
        let after = after.trim_start_matches(CLOSES);
        after.is_empty() || after.starts_with(char::is_whitespace)
    })
}

/// The id of a task in the answer of the tool that made it, such as `Task #3 created`.
fn named_id(answer: &str) -> Option<String> {
    let (_, rest) = answer.split_once('#')?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    (!digits.is_empty()).then_some(digits)
}

#[cfg(test)]
mod tests;
