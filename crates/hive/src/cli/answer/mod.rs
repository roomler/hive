//! `hive answer <item> <answer>...`: answers an item of the inbox, or puts it aside with
//! `--defer <until>` (`docs/concepts/needs-you.md`).
//!
//! ```text
//! $ hive answer 3 yes
//! Item 3: permission, waits for 4m
//! Id: 01a24ac8-2380-700a-8001-000000000000
//! Run: shop/export
//! Agent: developer
//! Session: 019af463-8f9b-7101-8203-040506070809
//! State: open, nobody answered it
//! The question:
//! | A session asks for the permission to use the tool Bash.
//! | cargo test --workspace
//! Option 1:
//! | allow
//! What follows option 1:
//! | The call runs.
//! Option 2:
//! | deny
//! What follows option 2:
//! | The call does not run, and the session is told so.
//! Let the call of item 3 run, with option 1? Type yes to send it:
//! ```
//!
//! **Nobody grants what they were not shown.** Before anything is sent, the command shows the item on
//! the standard error ([`show`]) and asks once. `y` or `yes`, in any case, sends the answer; any
//! other line, and an input that ends before the end of a line, sends nothing (code 1). The
//! question needs a terminal, one that shows the item and one that answers, so where the standard
//! input or the standard error is none, nothing is sent and the command says where the item is
//! answered. `--yes` leaves the question out. It takes the item by its id alone, since a number is
//! a place that may name another item later, and it answers only an item whose words were all
//! shown, unless the answer refuses a call or puts the item aside.
//!
//! The person reads the whole before a yes counts ([`ask`]): the item stands screen by screen, laid
//! out for the width of the terminal, and what was typed before the question is dropped. A terminal
//! that does not say how large it is, that is smaller than [`LEAST`], or that changed its width
//! while the item was read, sends nothing. An answer that refuses a call or puts the item aside
//! grants nothing, so none of this holds it back.
//!
//! The item gives the start of each of its texts. Where one of them goes on, the command reads the
//! words of the item whole, `GET /v1/inbox/<item>/words`, and shows and answers those
//! ([`to_the_end`]). A permission whose question or options are missing or cut after that is not
//! granted at all, asked or not: it can be refused, and the person allows it in the session itself
//! ([`says`]).
//!
//! Where the home is not the one that a person has by default, the command names it right before the
//! question, so that a person with two of them sees which Hive takes the answer.
//!
//! `hive answer <item>` with no answer shows the item on the standard output, with every row of its
//! words, and sends nothing. With `--json` it prints the item as the daemon gave it.
//!
//! The item is named by the number that the inbox gives it (`number` of `GET /v1/inbox`), or by its
//! id. The command reads the item first, `GET /v1/inbox/<item>`, and answers it by its id, never by
//! its number, with the answer in force that it read, and showed, as `seen`: where someone answered
//! since, a standing rule among them, the daemon refuses the answer as a conflict, and the person
//! reads the item again. Where the daemon does not serve the inbox there is no item to answer, and
//! the number of a row of `hive inbox` is its place in the list of the sessions: the command says so
//! and ends with 5.
//!
//! An answered item whose session may wait still takes another answer, which goes to the session in the
//! place of the one in force. The command shows how far that one came, and sends no answer that changes
//! nothing: the yes or the no that the person gave already, which the daemon gives to the session by itself,
//! and a yes to a call that takes none ([`no_use`]).
//!
//! A question that an agent asks through its harness is an item of the kind permission whose first option
//! takes an answer. The person's words go with that option, whatever they are, and stand whole before the
//! question of the command. No word is a yes to a tool there, and the refusal is chosen with `--option`.
//!
//! What the words of an answer mean, and what `--defer` takes, says [`says`]. The command reads no
//! clock: a wait counts from the time at which the daemon read the item.
//!
//! The command runs on the daemon's writer as the command `inbox.answer` or `inbox.defer` of the
//! API, with an id that the client makes for it: a lost answer is asked again under the same id,
//! and nothing happens twice. Its actor is the person of the credential, and the daemon refuses
//! an answer from the processes of a session. The answer `202` says that the event is kept and
//! nothing of whether the answer reached the one who asked, so the command says the same, and
//! where the person sees how the item stands. Where no answer came, the event may be kept all the
//! same, and the command says that too.

mod ask;
mod says;
pub(super) mod show;
pub(super) mod terminal;

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};

use hive_api::contract::command::Accepted;
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::inbox::{
    AnswerRequest, DeferRequest, InboxItemView, InboxPage, ItemState, ItemWords, Said, Went,
    Words as Text,
};
use hive_api::contract::query::Paging;
use hive_api::contract::resource::Resource;
use hive_api::contract::views::{One, RunTree};
use hive_core::decider::Decider;
use hive_core::event::permission::PermissionVerdict;
use hive_core::needs::NeedsYouId;
use hive_core::time::Timestamp;
use hive_tui::actions::chat::question::is_one;

use super::client::{Answered, Client, Commanded, NoPort, NotTheDaemon, NothingListens, Silent};
use super::code::Code;
use super::look::{self, Fault, Look};
use super::out::text::printable;
use super::sessions::Names;
use super::steer::session::Daemon;
use super::words::{Call, Command, Kind, Run, Value, Word};
use crate::daemon::home;
use ask::{Asking, LEAST};
use says::{Words, body, refusal, until, verdict};
use show::{Fit, Rows, in_force, set_in, shown};
use terminal::{Own, Terminal};

/// The command.
pub const COMMAND: Command = Command {
    name: "answer",
    phase: 2,
    block: "B33",
    kind: Kind::Local,
    about: "Answers an item of the inbox.",
    words: &[
        Word {
            name: "<item>",
            value: Value::Text("item"),
            many: false,
            required: true,
            about: "The item, by the number that the inbox gives it or by its id.",
        },
        Word {
            name: "<answer>",
            value: Value::Text("answer"),
            many: true,
            required: false,
            about: "yes or no to a permission, or the words of the answer. None shows the item.",
        },
        Word {
            name: "--option",
            value: Value::Count { least: 1, most: 99 },
            many: false,
            required: false,
            about: "Chooses the option of this number.",
        },
        Word {
            name: "--defer",
            value: Value::Text("until"),
            many: false,
            required: false,
            about: "Puts the item aside until a time in UTC, or for a wait such as 30m, 2h or 1d.",
        },
        Word {
            name: "--yes",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Sends the answer without asking, for an item named by its id.",
        },
        Word {
            name: "--json",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Prints the answer of the daemon, or the item, as JSON.",
        },
    ],
    clashes: &[
        ("--defer", "--option"),
        ("--defer", "<answer>"),
        ("--option", "<answer>"),
    ],
    subcommands: &[],
    run: Run::Parsed(run),
};

/// What the command sends.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Asks {
    /// `inbox.answer`.
    Answer(AnswerRequest),
    /// `inbox.defer` until a time.
    Defer(Timestamp),
}

impl Asks {
    /// The id of its route.
    fn route(&self) -> &'static str {
        match self {
            Self::Answer(_) => "inbox.answer",
            Self::Defer(_) => "inbox.defer",
        }
    }

    /// The path of its command on `item`.
    fn target(&self, item: NeedsYouId) -> String {
        let last = match self {
            Self::Answer(_) => "answer",
            Self::Defer(_) => "defer",
        };
        format!("/v1/inbox/{item}/{last}")
    }

    /// Its body.
    fn body(&self) -> Result<Vec<u8>, serde_json::Error> {
        match self {
            Self::Answer(answer) => serde_json::to_vec(answer),
            Self::Defer(until) => serde_json::to_vec(&DeferRequest { until: *until }),
        }
    }

    /// What it does with the call of a permission, where Hive's own words of the option say it.
    fn verdict(&self, item: &InboxItemView) -> Option<PermissionVerdict> {
        match self {
            Self::Answer(answer) => verdict(item, answer.choice?),
            Self::Defer(_) => None,
        }
    }

    /// Whether it lets nothing happen: it refuses a call, or puts the item aside.
    fn grants_nothing(&self, item: &InboxItemView) -> bool {
        matches!(self, Self::Defer(_)) || self.verdict(item) == Some(PermissionVerdict::Deny)
    }

    /// What the person reads right before the question: their own words, and whose answer this takes
    /// the place of.
    fn lead(&self, item: &InboxItemView, fit: Fit) -> String {
        let mut text = String::new();
        if let Self::Answer(answer) = self {
            if let Some(words) = &answer.text {
                text.push_str("Your words:\n");
                let whole = Fit {
                    rows: Rows::All,
                    ..fit
                };
                let _ = set_in(&mut text, words, whole);
            }
            if let Some(given) = in_force(item) {
                let _ = writeln!(text, "This takes the place of the answer by {given}.");
            }
        }
        text
    }

    /// The question before it is sent.
    fn question(&self, item: &InboxItemView) -> String {
        let number = item.number;
        let asks = match self {
            Self::Defer(until) => format!("Put item {number} aside until {until}"),
            Self::Answer(answer) => {
                let chosen = answer.choice.map(|place| place + 1);
                match (self.verdict(item), chosen) {
                    (Some(PermissionVerdict::Deny), Some(option)) if is_one(item) => {
                        format!(
                            "Leave the question of item {number} unanswered, with option {option}"
                        )
                    }
                    (_, Some(_)) if is_one(item) => {
                        format!("Answer the question of item {number} with your words")
                    }
                    (Some(PermissionVerdict::Allow), Some(option)) => {
                        format!("Let the call of item {number} run, with option {option}")
                    }
                    (Some(PermissionVerdict::Deny), Some(option)) => {
                        format!("Refuse the call of item {number}, with option {option}")
                    }
                    (_, Some(option)) => format!("Answer item {number} with option {option}"),
                    (_, None) => format!("Answer item {number} with your words"),
                }
            }
        };
        format!("{asks}? Type yes to send it: ")
    }

    /// What the command says where the daemon took it.
    fn done(&self, item: &InboxItemView, accepted: &Accepted) -> String {
        let (number, id, event) = (item.number, item.item, accepted.event);
        match self {
            Self::Answer(_) => format!(
                "The answer to item {number} is recorded as the event {event}. That does not say that it reached the one who asked: hive answer {id} shows where the item stands.\n"
            ),
            Self::Defer(until) => format!(
                "Item {number} is put aside until {until}, recorded as the event {event}.\n"
            ),
        }
    }
}

/// Where the command runs.
struct Here<'a> {
    /// The terminal of the person.
    terminal: &'a dyn Terminal,
    /// The home that the person has where nothing names another.
    default_home: Option<PathBuf>,
}

impl Here<'_> {
    /// The lines that name `home` where it is not the default one, empty where it is.
    fn names(&self, home: &Path, fit: Fit) -> String {
        if self.default_home.as_deref() == Some(home) {
            return String::new();
        }
        let mut text = "This goes to the Hive of another home than your default one:\n".to_owned();
        let whole = Fit {
            rows: Rows::All,
            ..fit
        };
        let _ = set_in(&mut text, &home.to_string_lossy(), whole);
        text
    }
}

fn run(call: &mut Call<'_, '_>) -> Code {
    let here = Here {
        terminal: &Own,
        default_home: home::home(None, std::env::home_dir()),
    };
    match Client::find(call.home) {
        Ok(client) => act(call, &client, &here),
        Err(error) => call.fault(&look::found(call.home, &error)),
    }
}

/// Says `sentence` on the standard error and ends with `code`.
fn said(call: &mut Call<'_, '_>, code: Code, sentence: &str) -> Code {
    let command = call.command();
    let _ = writeln!(call.errors, "{command}: {sentence}");
    code
}

/// The id of the item that `named` names: an id as it is, or the number of an item that the
/// inbox lists, which may be on a later page. Or the sentence that says that it names none, with the
/// code of the command: the words where it reads as neither.
fn find(look: &Look<'_>, named: &str) -> Result<Result<NeedsYouId, (Code, String)>, Fault> {
    if let Ok(id) = named.parse::<NeedsYouId>() {
        return Ok(Ok(id));
    }
    let digits = named.bytes().all(|byte| byte.is_ascii_digit());
    let Some(number) = named.parse::<u32>().ok().filter(|_| digits) else {
        let sentence = format!(
            "{} is neither the number of an item nor its id.",
            printable(named)
        );
        return Ok(Err((Code::Words, sentence)));
    };
    let mut params = vec![("limit", Paging::MOST.to_string())];
    loop {
        let page = look.get::<InboxPage>("inbox.list", "/v1/inbox", &params)?;
        if let Some(item) = page.typed.items.iter().find(|item| item.number == number) {
            return Ok(Ok(item.item));
        }
        let Some(next) = page.typed.next else {
            let sentence = format!("No item numbered {number} waits in the inbox.");
            return Ok(Err((Code::NotThere, sentence)));
        };
        params = vec![
            ("limit", Paging::MOST.to_string()),
            ("next", next.as_str().to_owned()),
        ];
    }
}

/// The names of the run of `item` and of its agents, or none where the daemon does not have its
/// tree.
fn names(look: &Look<'_>, item: &InboxItemView) -> Result<Names, Fault> {
    let mut names = Names::default();
    if let Some(run) = item.run {
        match look.get::<One<RunTree>>("runs.tree", &format!("/v1/runs/{run}/tree"), &[]) {
            Ok(tree) => names.trees.push(tree.typed.item),
            Err(fault) if fault.code() == Code::NotThere => {}
            Err(fault) => return Err(fault),
        }
    }
    Ok(names)
}

/// Whether `whole` is the text `part` of an item to its end: the same, or going on where that was cut.
fn goes_on(part: Option<&Text>, whole: Option<&Text>) -> bool {
    match (part, whole) {
        (Some(part), Some(whole)) if part.cut => whole.text.starts_with(&part.text),
        (part, whole) => part == whole,
    }
}

/// The texts of the question and of the options of an item, in their places.
fn texts(said: &Said) -> Vec<Option<&Text>> {
    let mut texts = vec![said.question.as_ref()];
    for option in &said.options {
        texts.extend([option.text.as_ref(), option.then.as_ref()]);
    }
    texts
}

/// `item` with its words to their end, where the daemon cut one of them in the item. Words that are
/// not those of the item, only longer, are not taken: the item then keeps its own, which say that
/// they are cut. It keeps them too where the daemon does not give the words, as one of an earlier
/// revision, which has no such route.
fn to_the_end(look: &Look<'_>, mut item: InboxItemView) -> InboxItemView {
    let Some(said) = &mut item.said else {
        return item;
    };
    let mut all = texts(said);
    all.push(said.answer.as_ref());
    if !all.into_iter().flatten().any(|words| words.cut) {
        return item;
    }
    let path = format!("/v1/inbox/{}/words", item.item);
    let Ok(read) = look.get::<One<ItemWords>>("inbox.words", &path, &[]) else {
        return item;
    };
    let Some(mut whole) = read.typed.item.said else {
        return item;
    };
    let same = read.typed.item.item == item.item
        && whole.options.len() == said.options.len()
        && (texts(said).into_iter().zip(texts(&whole))).all(|(part, whole)| goes_on(part, whole));
    if same {
        // The answer in force may be another by now. The item then keeps the words of the one that
        // it names, which the daemon holds the answer of the person against.
        if !goes_on(said.answer.as_ref(), whole.answer.as_ref()) {
            whole.answer = said.answer.take();
        }
        *said = whole;
    }
    item
}

/// Why `item` takes no answer and no deferral any more, or `None` where it waits.
fn closed(item: &InboxItemView) -> Option<String> {
    if item.answerable() {
        return None;
    }
    let why = match item.state {
        ItemState::Answered if item.listed() => {
            return Some(format!(
                "Item {} was answered, and how far that came is not known to this build: look at its session, or run the hive of the daemon's version.",
                item.number
            ));
        }
        ItemState::Open | ItemState::Taken | ItemState::Answered => "it was answered",
        ItemState::Expired => "it expired",
        ItemState::Withdrawn => "what it asked about went away",
        ItemState::Other => {
            return Some(format!(
                "Item {} is in a state that this build does not know: run the hive of the daemon's version.",
                item.number
            ));
        }
    };
    Some(format!(
        "Item {} no longer waits: {why}. hive answer {} shows it.",
        item.number, item.item
    ))
}

/// Why `asks` changes nothing for the call of the answered `item`, or `None` where it may. The call that
/// waits takes no yes, as the answer in force found, whoever gave that: only its refusal goes in. Or the
/// person gave the same yes or no before, and the daemon gives it to the session by itself.
fn no_use(item: &InboxItemView, asks: &Asks) -> Option<String> {
    let (Asks::Answer(answer), ItemState::Answered) = (asks, item.state) else {
        return None;
    };
    let (number, id) = (item.number, item.item);
    let in_force = item.answer.as_ref()?;
    let verdict = asks.verdict(item);
    let why = match in_force.went {
        Some(Went::NeedsWords) => {
            format!("the call of item {number} asks a question, which a yes does not answer")
        }
        Some(Went::AnotherCall) => {
            format!("the call that waits is not the one that item {number} shows")
        }
        _ => {
            let same = answer.choice == in_force.choice && verdict.is_some();
            return (same && matches!(in_force.by, Decider::Person { .. })).then(|| {
                format!(
                    "Nothing was sent: you gave this answer to item {number} already, and Hive gives it to the session by itself while the request waits. hive answer {id} shows how far it came."
                )
            });
        }
    };
    (verdict != Some(PermissionVerdict::Deny)).then(|| {
        format!(
            "Nothing was sent: {why}. hive answer {id} {} refuses it.",
            refusal(item)
        )
    })
}

/// What the words of `call` ask of `item`, which the daemon read at `at`: `None` where they give no
/// answer.
fn asked(call: &Call<'_, '_>, item: &InboxItemView, at: Timestamp) -> Result<Option<Asks>, String> {
    let parsed = call.parsed;
    if let Some(words) = parsed.one("--defer") {
        return until(words, at).map(|until| Some(Asks::Defer(until))).ok_or_else(|| {
            "--defer takes a time in UTC such as 2026-12-06T10:30Z, or a wait such as 30m, 2h or 1d."
                .to_owned()
        });
    }
    let option = parsed
        .one("--option")
        .and_then(|number| number.parse().ok());
    let given = parsed.all("<answer>");
    if option.is_none() && given.is_empty() {
        return Ok(None);
    }
    let text = given.join(" ");
    body(item, &Words { option, text }).map(|body| Some(Asks::Answer(body)))
}

/// Shows the item of the words of `call`, and answers it or puts it aside where they say so, in
/// the order of the module.
fn act(call: &mut Call<'_, '_>, daemon: &dyn Daemon, here: &Here<'_>) -> Code {
    let parsed = call.parsed;
    let named = parsed.one("<item>").unwrap_or_default();
    let yes = parsed.flag("--yes");
    if yes && named.parse::<NeedsYouId>().is_err() {
        return said(
            call,
            Code::Words,
            "--yes takes the item by its id, as a number may name another item later: hive answer <item> shows the id.",
        );
    }
    let look = match Look::open(daemon, None) {
        Ok(look) => look,
        Err(fault) => return call.fault(&fault),
    };
    if let Some(newer) = look.newer() {
        said(call, Code::Done, &newer);
    }
    if !look.serves(Resource::Inbox) {
        return said(
            call,
            Code::Version,
            "The daemon does not serve the inbox, so no item can be answered here. The numbers of hive inbox are places in its list of the sessions that wait.",
        );
    }
    let id = match find(&look, named) {
        Ok(Ok(id)) => id,
        Ok(Err((code, sentence))) => return said(call, code, &sentence),
        Err(fault) => return call.fault(&fault),
    };
    let read = match look.get::<One<InboxItemView>>("inbox.get", &format!("/v1/inbox/{id}"), &[]) {
        Ok(read) => read,
        Err(fault) => return call.fault(&fault),
    };
    let (item, at) = (to_the_end(&look, read.typed.item), read.typed.at);
    let item = &item;
    let names = match names(&look, item) {
        Ok(names) => names,
        Err(fault) => return call.fault(&fault),
    };
    let asks = match asked(call, item, at) {
        Ok(Some(asks)) => asks,
        Ok(None) if yes => {
            return said(
                call,
                Code::Words,
                "--yes sends an answer, and none is given.",
            );
        }
        Ok(None) => {
            let columns = here.terminal.size().map(|size| size.columns);
            let whole = shown(item, &names, at, Fit::of(Rows::All, columns));
            return call.show(&read.raw, |_| whole.text.clone() + &whole.unseen(item));
        }
        Err(sentence) => return said(call, Code::Words, &sentence),
    };
    if let Some(sentence) = closed(item).or_else(|| no_use(item, &asks)) {
        return said(call, Code::Failed, &sentence);
    }
    if !yes && !(here.terminal.answers() && here.terminal.shows()) {
        return said(
            call,
            Code::Failed,
            &format!(
                "Nothing was sent: an answer is asked for once more, and no terminal is here to ask on. Answer item {} in a terminal of your own.",
                item.number
            ),
        );
    }
    let free = asks.grants_nothing(item);
    let size = here.terminal.size();
    // What the person has to have read to its end before a yes counts.
    let screen = size.filter(|size| size.columns >= LEAST.columns && size.rows >= LEAST.rows);
    if !yes && !free && screen.is_none() {
        return said(
            call,
            Code::Failed,
            &format!(
                "Nothing was sent: this terminal does not show the whole of an item, as it does not say how large it is or is smaller than {} columns and {} rows. Answer item {} in a larger one.",
                LEAST.columns, LEAST.rows, item.number
            ),
        );
    }
    let rows = if yes || !free { Rows::All } else { Rows::Most };
    let fit = Fit::of(rows, size.map(|size| size.columns));
    let whole = shown(item, &names, at, fit);
    let before = whole.text.clone() + &whole.unseen(item) + &here.names(call.home, fit);
    if yes {
        let seen = write!(call.errors, "{before}").and_then(|()| call.errors.flush());
        if seen.is_err() {
            return said(call, Code::Failed, ask::Not::Shown.sentence());
        }
        if (whole.missing || whole.cut) && !free {
            return said(
                call,
                Code::Failed,
                "Nothing was sent: --yes answers no item whose words are not all shown. Leave it out to be asked.",
            );
        }
        return send(call, daemon, item, &asks, look.is_newer());
    }
    let mut asking = Asking {
        errors: &mut *call.errors,
        input: &mut *call.input,
        terminal: here.terminal,
    };
    let screen = screen.filter(|_| !free);
    let text = before + &asks.lead(item, fit);
    if let Err(not) = asking.yes(&text, &asks.question(item), screen) {
        return said(call, Code::Failed, not.sentence());
    }
    // A terminal that got another width lays out anew what it shows, and a row then goes on where a
    // line of Hive's begins.
    if !free && here.terminal.size().map(|now| now.columns) != size.map(|then| then.columns) {
        return said(
            call,
            Code::Failed,
            "Nothing was sent: the terminal changed its width while the item was read. Answer it once more.",
        );
    }
    send(call, daemon, item, &asks, look.is_newer())
}

/// Sends `asks` on `item`, and says what became of it. `newer` says whether the daemon is of a
/// later revision.
fn send(
    call: &mut Call<'_, '_>,
    daemon: &dyn Daemon,
    item: &InboxItemView,
    asks: &Asks,
    newer: bool,
) -> Code {
    let Ok(body) = asks.body() else {
        return said(
            call,
            Code::Failed,
            "Nothing was sent: the answer does not write.",
        );
    };
    let id = item.item;
    let (fault, more) = match daemon.command(&asks.target(id), &body) {
        Ok(Commanded::Accepted(accepted)) => {
            let raw = serde_json::to_value(&accepted).unwrap_or_default();
            return call.show(&raw, |_| asks.done(item, &accepted));
        }
        Ok(Commanded::Conflict(problem)) => (
            refused(409, problem),
            Some(format!("hive answer {id} shows the item as it stands now.")),
        ),
        Ok(Commanded::Refused(problem)) => (refused(422, problem), None),
        Ok(Commanded::Other(answered)) => {
            let fault = other(asks.route(), &answered, newer);
            // A problem of the request or of what the daemon serves is said before anything is kept.
            let nothing_kept = matches!(&fault, Fault::Refused { problem, .. }
                if !matches!(problem.error, ErrorCode::Internal | ErrorCode::Other));
            (fault, (!nothing_kept).then(|| may_stand(id)))
        }
        Err(error) => (unanswered(&error), Some(may_stand(id))),
    };
    let code = call.fault(&fault);
    if let Some(more) = more {
        said(call, code, &more);
    }
    code
}

/// What the command says where it sent an answer and does not know whether the daemon took it.
fn may_stand(item: NeedsYouId) -> String {
    format!(
        "What was sent may be recorded all the same: hive answer {item} shows how the item stands."
    )
}

/// The refusal `problem` of the daemon with `status`.
fn refused(status: u16, problem: Problem) -> Fault {
    Fault::Refused { status, problem }
}

/// The fault of an answer that is neither taken, a conflict nor a refusal: its problem where its
/// body reads as one, as `404 not_found` or `501 not_built`, else an answer that does not read,
/// from a daemon of a later revision where `newer` says so.
fn other(route: &'static str, answered: &Answered, newer: bool) -> Fault {
    match serde_json::from_slice::<Problem>(&answered.body) {
        Ok(problem) if answered.status != 202 => refused(answered.status, problem),
        _ => Fault::Unread { route, newer },
    }
}

/// The fault of a command that got no answer, in the words of a look.
fn unanswered(error: &io::Error) -> Fault {
    if let Some(NotTheDaemon { port }) = NotTheDaemon::of(error) {
        return Fault::NotTheDaemon { port };
    }
    if let Some(Silent { port, wait }) = Silent::of(error) {
        return Fault::Silent { port, wait };
    }
    if let Some(NoPort { wait }) = NoPort::of(error) {
        return Fault::NoPort { wait };
    }
    if NothingListens::of(error).is_some() {
        return Fault::NoDaemon {
            home: PathBuf::new(),
        };
    }
    Fault::Io(io::Error::new(error.kind(), error.to_string()))
}

#[cfg(test)]
mod tests;
