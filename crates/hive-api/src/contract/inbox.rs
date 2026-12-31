//! What the routes of the inbox give and take: each needs-you item that waits for the person, in
//! the order of what its wait costs, the answers to those items, and the standing rules in force
//! (`docs/concepts/needs-you.md`).
//!
//! The routes, each of the resource `inbox`, which the server of phase 2 serves:
//!
//! - `GET /v1/inbox`: `inbox.list`, the items that wait, in the order of the inbox at the `at` of
//!   the answer, then those put aside; narrowed by `project` and `run`. An answered item is among
//!   them while its answer is under way to its session ([`Went`]).
//! - `GET /v1/inbox/{item}`: `inbox.get`, one item, waiting or closed, with the answer in force.
//! - `GET /v1/inbox/{item}/words`: `inbox.words`, the words of one item whole
//!   ([`ItemWords`]).
//! - `POST /v1/inbox/{item}/answer`: `inbox.answer`, a command, answered `202` with
//!   [`Accepted`](super::command::Accepted).
//! - `POST /v1/inbox/{item}/defer`: `inbox.defer`, a command that puts the item aside until a time,
//!   answered `202` with [`Accepted`](super::command::Accepted).
//! - `GET /v1/inbox/rules`: `inbox.rules`, the standing rules in force.
//! - `GET /v1/inbox/rules/declared`: `inbox.rules.declared`, the standing rules as the definition
//!   files declare them now, against those that a person confirmed ([`DeclaredRules`]).
//! - `POST /v1/inbox/rules/confirm`: `inbox.rules.confirm`, a command that confirms the declared
//!   rules, answered `202` with [`Accepted`](super::command::Accepted).
//!
//! An answer names no actor: its actor is the person of the credential. An answer that does not
//! fit its question, to an item that is closed, or from the processes of a session is
//! `422 command_refused`; an answer whose `seen` is not the answer in force is
//! `409 command_conflict`.
//!
//! # How far an answer came
//!
//! An answer to a permission is recorded first and given to the session that asked after that, and
//! the way can fail. [`AnswerInForce::went`] says how far it came.
//!
//! - An answer is given to its own request alone. One that did not arrive is given later only to the
//!   very request that it answered, while that request still waits with the same input. It is never
//!   given to another request, to a new call with the same words, or to a session that was started
//!   again without that request. A yes that finds its request gone is `gone`, and it allows nothing
//!   else.
//! - An answered item that did not arrive stays in the list, in the state `answered`, while the
//!   harness has decided nothing and its turn and its session go on ([`InboxItemView::listed`]). The
//!   session still waits, so the item stands where it stood and still blocks its agent, in the list
//!   and by itself. A client shows that it was answered and how far the answer came, and never as an
//!   item that nobody answered.
//! - The list decides, and not the word. A server of a later revision may keep an item in the list with a
//!   word that a client does not know ([`Went::Other`]). Its session may wait still. So a client shows that
//!   it was answered, that it does not know how far the answer came, and that the person looks at the
//!   session. It offers no answer, since it does not know what one would do.
//! - While the list gives such an item the person may still change the answer
//!   ([`InboxItemView::answerable`]): `inbox.answer` takes another answer, with the event of the one in
//!   force as its `seen`. One that names another answer, or none, is `409 command_conflict`. Only the
//!   newest answer is given to the session. A session takes one answer to a request, so where it had an
//!   older one already the word of the newest becomes `earlier`. A yes is taken back by the refusal.
//!   Nothing takes an answer back and leaves the item open. `inbox.defer` puts such an item aside as it
//!   does one that nobody answered.
//! - `gone` is said only where the server knows that it gave the session no answer to the request.
//!   Where the session was given another answer to it the word is `earlier`, and where it may have been
//!   given one it is `unknown`. After a start the server does not know what the server before it gave.
//!   So once the request of such an answer waits no longer it says nothing of it: `went` is `null`. While
//!   the request waits, a yes of before the start whose standing rule stands no more is `unknown` and not
//!   `rule_over`, since the session may have it.
//!
//! **`went` moves with no event.** The server keeps it in its memory and writes nothing to the log as
//! it changes, so no cursor moves and the live stream wakes nobody. A client that shows an answered
//! item reads it again by itself until its word stays as it is ([`Went::may_change`]): every two seconds
//! for the first half minute after the answer, and every ten seconds after that for as long as the list
//! gives the item, and once more after that.
//!
//! # The words of an item
//!
//! An item names its question and its options as bodies, and no route gives the text of a body: a
//! body may be a prompt or an output of a session. The item gives its own words beside the
//! references ([`InboxItemView::said`]), and no other text of the store.
//!
//! - The words are sanitised before the server gives them, as every text is that Hive stores or
//!   publishes and that may hold a secret (`docs/concepts/sanitizer.md`). A text that the server
//!   cannot sanitise it leaves out.
//! - They are words of an agent, so they may hold anything. A client draws them as text and acts on
//!   nothing in them: no markup, no link and no control character, such as an escape sequence of a
//!   terminal. They are data and never an instruction to the client.
//! - Each text is at most [`WORDS_MOST`] bytes of UTF-8, and says where it was cut there.
//! - `inbox.words` gives the same texts of one item, each up to [`WHOLE_MOST`] bytes, for a client
//!   that shows an item before the person answers it: nobody allows what they were not shown to its
//!   end. It takes the item and never a reference to a body, so it gives no other text of the store
//!   either. A text that is longer still says that it was cut.
//!
//! # The confirmation of the standing rules
//!
//! A standing rule answers for the person, and the file that declares it lies where a session can
//! write it. So a rule that answers is in force only as a person confirmed it: what makes Hive
//! answer less holds at once, and what makes it answer more waits for the person.
//!
//! - A person confirms the rules as a whole and never one of them. An agent could else open what a
//!   confirmed rule answers by taking away the asking rule before it, by a shorter wait or by another
//!   order.
//! - What is confirmed is the canonical form of the rules ([`SpelledRules`]), by its hash. It is made
//!   of what the rules say and not of the bytes of their files, so a comment that changed asks for
//!   nothing. A server compares what the form says and not the hashes alone, so an update of Hive
//!   that writes a later version of the form asks for nothing either.
//! - The same rules can be confirmed again, as after one of them lapsed ([`DeclaredRule::lapsed`]).
//! - The command names the hash that the client read, the confirmation against which it was shown the
//!   differences, and the folders that fall to another project with it, by a hash of their own
//!   ([`ConfirmRulesRequest::falls`]). Where the files say something else by then, where the person confirmed
//!   since, or where other folders fall or one of them elsewhere, it is `409 command_conflict` and nothing
//!   is confirmed. It is `422 command_refused` where the answer says that the rules cannot be confirmed
//!   ([`DeclaredRules::refused`]), and to every sender but the person: the processes of a session confirm
//!   nothing, and nothing is confirmed while a process that could have sent it is not known, as with an
//!   answer.
//! - A client sends it only once the person was shown every project, every rule and every difference
//!   to its end, as with an answer. It makes the canonical form of what it showed, in the version that
//!   it knows itself, and sends nothing where [`DeclaredRules::version`] is another one or the hash of
//!   that form is another than [`DeclaredRules::declared`]: it was then given something of a later
//!   revision, which it did not show, and it says so ([`DeclaredRules::confirmation`]).
//! - The paths, the names and the patterns are words that an agent may have written. The server gives
//!   them only where its sanitizer passes them as they are. A client draws them as text and acts on
//!   nothing in them. The form holds a control character, a mark of direction and a character without
//!   width as they are, and a pattern with one looks like another one. So the client shows each as a sign
//!   of its own, and says so beside a rule or a project that holds one ([`DeclaredRule::hidden_signs`]).
//! - A project is known by its id and not by its path. Where another project stands at the path of a
//!   confirmed one now, the one is new and the other is gone, and the client says both.
//!
//! ## Where a rule answers
//!
//! A project is what the files of its folders say, and a session can write those as well. So the
//! form names the projects of the rules, each with the projects above it and with its folders, and
//! a rule answers in those alone, also one that holds everywhere. That holds for a yes to a
//! permission as the session asks, and for a recommendation as it is taken. The form names each
//! project with a folder in or below a folder of a project in which a rule holds as well
//! ([`SpelledRules::projects`]), also where no rule holds in it: once its file goes, the files put
//! its folder to another project that names it or to the one around it, and no rule answers there
//! by that one. A rule answers only where all of this is so, and else the person is asked, also
//! where the server cannot tell:
//!
//! - The folder of the session that asks, as the system of its node resolves it at that moment, lies in
//!   a folder that the form names. The nearest one that the form names at or above it is the same
//!   folder as the nearest one that declares a project now.
//! - Three projects are one: the one of the run, the one to which the server files that folder now, by
//!   all files together, and the one that the form names for it. The projects above it are those of the
//!   form as well, to the top.
//! - The folder is compared by its exact path. One that did not stand at the confirmation is shown and
//!   is not covered when it comes to stand, and neither is a link or a junction in the place of one.
//! - Each folder of that project, and of those above it, that stood at the confirmation loads now, and
//!   so does each file of theirs. Where one does not, whatever the reason, no rule answers in its
//!   project or in one under it ([`DeclaredProject::not_loaded`]), since a rule that asks may stand in
//!   it.
//!
//! An item with no session or no folder, a run of no project, a folder of no project and one whose
//! project file does not load ask always. A new clone of a repository is a new folder, so it waits
//! for the next confirmation. A folder in a git worktree stands with the same place in another
//! checkout of the repository, where the worktree names the repository and the repository names the
//! worktree. It is covered where the form names the folder at that place, where that folder lies at
//! that moment in the repository that the form gives for it, and where its own project file passes
//! the same. Where the form names a project at that place or further down there that the worktree
//! does not declare, the person is asked in that place of the worktree too. A rule that the
//! worktree declares in the words of the folder with which it stands is the same rule. So a new
//! worktree changes nothing in the form, unless it brings a project that was not there into a
//! folder of a project in which a rule holds, or is the first with another project at the place of one,
//! and one that is removed stops nothing. A worktree with another project than the checkout stands beside
//! the project in the form ([`RuleProject::others`]), so that the person is shown both.
//!
//! A rule that asks holds in every folder of its projects, whichever checkout declares it, so a
//! checkout that drops one from its own copy still asks.
//!
//! Three limits stay. Who can write in the repository of a folder that was confirmed can add a worktree
//! to it. The form names places: another folder that is put at the same path with the same project file
//! is not noticed. And a project that comes to stand in a folder that was confirmed is held apart from
//! the one around it only while its file stands, until the rules are confirmed again.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use hive_core::body::BodyRef;
use hive_core::cost::Money;
use hive_core::decider::Decider;
use hive_core::event::EventId;
use hive_core::event::tool::ToolClass;
use hive_core::id::{AgentId, ProjectId, RunId, SessionId};
use hive_core::name::{LandscapeName, RuleName};
use hive_core::needs::{NeedsYouId, NeedsYouKind, NeedsYouOption};
use hive_core::time::{Duration, Timestamp};

use super::proof::digits;
use super::views::Page;

/// Where an item stands. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ItemState {
    /// Nobody answered it.
    Open,
    /// A standing rule took its recommendation, and it waits for the person to overturn or close.
    Taken,
    /// Answered.
    Answered,
    /// Its deadline passed.
    Expired,
    /// What it asked about went away.
    Withdrawn,
    /// A state that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// How an answer goes back to whoever asked. Serialised with its `kind`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WayView {
    /// Straight into the session.
    Session,
    /// To the hook that holds the request.
    Hook,
    /// To Hive's own part that asked.
    Hive,
    /// Nowhere: the person attaches to the terminal, with the command where one is known.
    Attach {
        /// The harness's id of the session, where it is known.
        harness_session: Option<String>,
        /// The command that attaches, where it is known.
        command: Option<String>,
    },
    /// A way that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// How far an answer came on its way to the session that asked. Serialised with its `kind`. It changes
/// with no event of the log, so no cursor moves and the live stream wakes nobody. A client that shows the
/// item reads it again by itself, unless the word is `reached`, `earlier` or `gone`: every two seconds for
/// the first half minute after the answer, then every ten seconds for as long as `inbox.list` gives the
/// item, and once more after that. While `inbox.list` gives an item with a word that a client does not
/// know, the client shows that the answer may not have arrived and that the person looks at the session,
/// and offers no other answer.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Went {
    /// The server holds the answer and gives it to the session. Nothing says yet that the session
    /// has it.
    OnItsWay,
    /// The session was given it.
    Reached,
    /// The session was given an earlier answer to the same request, and that one stands.
    Earlier {
        /// The event of that answer.
        event: EventId,
    },
    /// The request waits no longer, and the server gave the session no answer to it. What became of the call
    /// the word does not say: the session may have been answered in another way.
    Gone,
    /// The session was not given it, as far as the server knows. The answer stays in force, and the server
    /// gives it again while its request waits. After a start it may be one that the server before gave: the
    /// session then says which answer it has once it is given one again.
    NotReached,
    /// The call asks the person a question, and a yes answers none, so the yes was not given. It waits on, and
    /// the person refuses it, or answers in the session where that has a terminal of its own.
    NeedsWords,
    /// The call that waits is not the one that the item showed, or the item showed none, so the answer was
    /// not given. It waits on, and the person refuses it, or answers in the session where that has a terminal
    /// of its own.
    AnotherCall,
    /// A standing rule said yes, and it stood no more as the person had confirmed it before the yes was
    /// given, so the session was not given it. The call waits on, and the person answers the item. Only the
    /// server that recorded the yes says so: one of before its start is `unknown`, since the server before
    /// may have given it.
    RuleOver,
    /// The session may have it and may not, or it may have an earlier answer to the same request in its
    /// place. The person looks at the session, or answers the item anew while its request waits: a session
    /// that has an answer keeps it, and the word of the newer one then becomes `earlier`.
    Unknown,
    /// A word that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

impl Went {
    /// Whether it may still become another word: the session may yet be given the answer, or say that it has
    /// one. The list gives an item with [`Went::Unknown`] no more once its request waits no longer. For a
    /// moment after that the word may still become `reached`, `earlier` or `gone`, and with a start of the
    /// server `null`. A word of a later revision may change.
    pub fn may_change(&self) -> bool {
        !matches!(self, Self::Reached | Self::Earlier { .. } | Self::Gone)
    }
}

/// The answer in force of an item.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AnswerInForce {
    /// The event that records it, which an answer names as `seen`.
    pub event: EventId,
    /// Who gave it: the person, or a standing rule.
    pub by: Decider,
    /// When.
    pub at: Timestamp,
    /// The option chosen, by its place from 0, or `null` for an answer in words alone.
    pub choice: Option<u32>,
    /// How far it came on its way to the session that asked. `null` where no way carries an answer
    /// into the session, and where the server does not know it any more, as after a start once the
    /// request waits no longer. An answer leaves out a member that is `null`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub went: Option<Went>,
}

impl AnswerInForce {
    /// The answer that `event` records, given `by` the person or a standing rule, with nothing said
    /// of how far it came. A later revision adds what more it says, so whoever makes one makes it
    /// here.
    pub fn new(event: EventId, by: Decider, at: Timestamp, choice: Option<u32>) -> Self {
        Self {
            event,
            by,
            at,
            choice,
            went: None,
        }
    }
}

/// A standing rule that will take the recommendation of an item, and when.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RuleTakes {
    /// The rule.
    pub rule: RuleName,
    /// When it takes the recommendation, unless the person answers first.
    pub at: Timestamp,
}

/// The most bytes of UTF-8 of one text of an item, [`Words::text`].
pub const WORDS_MOST: usize = 2_048;

/// The most bytes of UTF-8 of one text of `inbox.words`.
pub const WHOLE_MOST: usize = 65_536;

/// One text of an item, as words to read: at most [`WORDS_MOST`] bytes of it, and at most
/// [`WHOLE_MOST`] where `inbox.words` or a proposal gives it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Words {
    /// The text, sanitised. A client draws it as text and acts on no markup and no control
    /// character in it.
    pub text: String,
    /// Whether the text goes on past what is given here.
    pub cut: bool,
}

impl Words {
    /// The words of `text`, cut after the last whole character within [`WORDS_MOST`] bytes. The text
    /// was sanitised before.
    pub fn of(text: &str) -> Self {
        Self::within(text, WORDS_MOST)
    }

    /// The words of `text` as `inbox.words` gives them: as [`Words::of`], within [`WHOLE_MOST`]
    /// bytes.
    pub fn whole(text: &str) -> Self {
        Self::within(text, WHOLE_MOST)
    }

    /// The words of `text`, cut after the last whole character within `most` bytes.
    fn within(text: &str, most: usize) -> Self {
        let within = text.floor_char_boundary(most);
        Self {
            text: text[..within].to_owned(),
            cut: within < text.len(),
        }
    }
}

/// The words of an option, each `null` where the server does not hold them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct OptionSaid {
    /// What the option says.
    pub text: Option<Words>,
    /// What the agent does where it is chosen.
    pub then: Option<Words>,
}

/// The words of an item, each `null` where the server does not hold them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Said {
    /// The question.
    pub question: Option<Words>,
    /// The options, one for each of the item's, in their places from 0.
    pub options: Vec<OptionSaid>,
    /// The answer in force, where it was given in words, alone or beside an option.
    pub answer: Option<Words>,
}

/// One item: `GET /v1/inbox/{item}`, and each entry of `GET /v1/inbox`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct InboxItemView {
    /// The item.
    pub item: NeedsYouId,
    /// Its number, from 1 in the order of the raises, which the command line takes.
    pub number: u32,
    /// Its kind, with its facts.
    pub kind: NeedsYouKind,
    /// The question.
    pub question: BodyRef,
    /// The options, in their places from 0.
    pub options: Vec<NeedsYouOption>,
    /// The place of the recommended option, or `null`.
    pub recommended: Option<u32>,
    /// Its deadline, or `null`.
    pub deadline: Option<Timestamp>,
    /// When it was raised.
    pub raised_at: Timestamp,
    /// The project of its run, or `null` for an item of no project.
    pub project: Option<ProjectId>,
    /// Its run, or `null`.
    pub run: Option<RunId>,
    /// The agent that asked, or `null`.
    pub agent: Option<AgentId>,
    /// The session that asked, or `null`.
    pub session: Option<SessionId>,
    /// Where it stands.
    pub state: ItemState,
    /// The answer in force, or `null`.
    pub answer: Option<AnswerInForce>,
    /// Until when the person put it aside, or `null`. An item that was put aside and then answered keeps it
    /// while it stands in the list.
    pub aside_until: Option<Timestamp>,
    /// The agents it blocks, at the `at` of the answer.
    pub blocked: u32,
    /// When the first cache that it holds up goes cold, or `null` where none does.
    pub cold_at: Option<Timestamp>,
    /// What an answer given then costs beyond one given now, or `null` where nothing is priced.
    pub late_costs: Option<Money>,
    /// Whether a cache at risk has no price, so that `late_costs` counts less than it costs.
    pub unpriced: bool,
    /// How an answer goes back.
    pub way: WayView,
    /// The standing rule that will take its recommendation, and when, or `null`.
    pub rule_takes: Option<RuleTakes>,
    /// Its words: of the question, of the options and of the answer in force. `null` where the
    /// server holds none of them. An answer leaves out a member that is `null`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<Said>,
}

impl InboxItemView {
    /// Whether `inbox.list` may give it: it waits for the person, or its answer is under way or may not have
    /// arrived, also with a word that this build does not know ([`Went::may_change`]). Of two the item alone
    /// does not say it, and the list decides: one with the word [`Went::Unknown`] whose request waits no
    /// longer is not in the list, nor is one with a word of a later revision that is final.
    pub fn listed(&self) -> bool {
        match self.state {
            ItemState::Open | ItemState::Taken => true,
            ItemState::Answered => self.went().is_some_and(Went::may_change),
            _ => false,
        }
    }

    /// Whether `inbox.answer` takes an answer of the person to it, and `inbox.defer` puts it aside: each
    /// item that the list gives ([`InboxItemView::listed`]), as far as this build knows. It offers no answer
    /// to an answered one whose answer came as far as a word that it does not know. One that a rule took waits
    /// for the person whatever the word. A permission whose session Hive did not launch takes no answer all the
    /// same, since nothing carries one there ([`WayView::Attach`]).
    pub fn answerable(&self) -> bool {
        let answered = self.state == ItemState::Answered;
        self.listed() && !(answered && self.went() == Some(&Went::Other))
    }

    /// How far its answer came, where the server says so.
    fn went(&self) -> Option<&Went> {
        self.answer.as_ref()?.went.as_ref()
    }
}

/// The words of one item whole: `GET /v1/inbox/{item}/words`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ItemWords {
    /// The item.
    pub item: NeedsYouId,
    /// Its words, in the places of [`InboxItemView::said`], each text up to 65,536 bytes. `null`
    /// where the server holds none of them.
    pub said: Option<Said>,
}

/// A page of items.
pub type InboxPage = Page<InboxItemView>;

/// The body of `POST /v1/inbox/{item}/answer`: an option, words, or both.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnswerRequest {
    /// The option chosen, by its place from 0, or `null` for an answer in words alone.
    #[serde(default)]
    pub choice: Option<u32>,
    /// The person's own words, or `null`.
    #[serde(default)]
    pub text: Option<String>,
    /// The event of the answer in force that the client read, or `null` where it read none: an
    /// answer written since is `409 command_conflict`.
    #[serde(default)]
    pub seen: Option<EventId>,
}

/// The body of `POST /v1/inbox/{item}/defer`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeferRequest {
    /// Until when the item is put aside. A time that has passed is `422 command_refused`.
    pub until: Timestamp,
}

/// A standing rule in force: each entry of `GET /v1/inbox/rules`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RuleView {
    /// Its name.
    pub rule: RuleName,
    /// The project whose file declares it, or `null` for a rule of the installation's file.
    pub project: Option<ProjectId>,
    /// The file that declares it, as the registry shows it.
    pub file: String,
    /// The line of the file at which it stands, from 1.
    pub line: u32,
    /// Its form, in the words of its file: `yes`, `recommended` or `ask`, and what it names.
    pub says: String,
    /// The items it answered or will take, by their ids.
    pub answered: Vec<NeedsYouId>,
}

/// The standing rules in force.
pub type RulePage = Page<RuleView>;

/// The most bytes of the canonical form of the standing rules that a person can confirm: what is
/// longer the API does not give whole, and nobody confirms what they were not shown to its end.
pub const RULES_MOST: usize = WHOLE_MOST;

/// The standing rules in their canonical form, which a person confirms: every rule that a
/// definition file declares, in the order in which the server asks them, and the projects in which
/// they hold.
///
/// The form is one line of JSON in UTF-8 with no whitespace outside its texts, and no member left out.
/// The members stand in the order of the types here, which [`DeclaredRules::declared`] says with an
/// example. It holds what decides an answer and what the person has to see to judge it, so a file is
/// named and its lines and comments are not.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SpelledRules {
    /// What this text is, so that its hash is the hash of nothing else.
    pub form: RulesMark,
    /// The version of the form, [`SpelledRules::VERSION`] where this build makes it. A change of the
    /// form is a new version, and each build reads the versions before its own from the second on:
    /// no server gave a person the first to confirm.
    pub version: u32,
    /// Each project in which one of the rules holds, each project with a folder in or below a
    /// folder of one of those, and each project above any of these, in the order of their paths by
    /// their bytes. In one of the second and of the third kind no rule may hold: it stands here so
    /// that its place is known. A rule that holds everywhere holds in every project that the server
    /// knows, so with one all of them stand here.
    ///
    /// The folders of a project are here all that its files give: each in which its project file
    /// stands, and each that such a file names, also one that is not listed with it
    /// ([`RuleProject::folders`]), since it lies in a worktree or since it stands with another
    /// project. Those of another node count among themselves.
    pub projects: Vec<RuleProject>,
    /// The rules, in their order.
    pub rules: Vec<SpelledRule>,
}

/// The mark at the start of the canonical form of the standing rules.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub enum RulesMark {
    /// The standing rules of Hive.
    #[serde(rename = "hive.standing_rules")]
    StandingRules,
}

/// The reference to `text`: `sha256:` and its hash.
pub(super) fn reference_to(text: &str) -> BodyRef {
    let text = format!("sha256:{}", digits(&Sha256::digest(text)));
    BodyRef::try_from(text).unwrap_or_else(|_| unreachable!("a hash is a reference"))
}

impl SpelledRules {
    /// The version of the canonical form that this build makes. The first had no
    /// [`RuleProject::others`].
    pub const VERSION: u32 = 2;

    /// These rules over these projects, in the form that this build makes.
    pub fn new(projects: Vec<RuleProject>, rules: Vec<SpelledRule>) -> Self {
        Self {
            form: RulesMark::StandingRules,
            version: Self::VERSION,
            projects,
            rules,
        }
    }

    /// The canonical form.
    pub fn text(&self) -> String {
        serde_json::to_string(self)
            .unwrap_or_else(|_| unreachable!("the rules are written as JSON"))
    }

    /// The reference to the canonical form: `sha256:` and its hash, by which it is confirmed.
    pub fn reference(&self) -> BodyRef {
        reference_to(&self.text())
    }

    /// The rules that `text` spells, or `None` where it is no canonical form that this build knows
    /// whole: where it is of a later version, where a form, a member or a consequence of a later
    /// revision stands in it, or where its projects are not in order ([`Self::is_whole`]).
    pub fn read(text: &str) -> Option<Self> {
        let rules: Self = serde_json::from_str(text).ok()?;
        (rules.is_whole() && rules.text() == text).then_some(rules)
    }

    /// Whether this build knows every part of these rules, and whether they are written in the one way
    /// in which the form writes them. The projects are ([`are_whole`]), and every project that a rule
    /// names is there, also the one whose file declares it. Each path that a file names stands once and
    /// in its order.
    fn is_whole(&self) -> bool {
        let path_of = |id: ProjectId| {
            let project = self.projects.iter().find(|one| one.project == id);
            project.map(|one| one.path.as_str())
        };
        let named = self.rules.iter().all(|rule| match &rule.holds_in {
            RuleReach::Everywhere {} => true,
            RuleReach::Projects { projects } => {
                let places: Option<Vec<&str>> = projects.iter().map(|id| path_of(*id)).collect();
                places.is_some_and(|paths| paths.windows(2).all(|two| two[0] < two[1]))
            }
            RuleReach::Other => false,
        });
        let declared = (self.rules.iter().filter_map(|rule| rule.project))
            .all(|project| path_of(project).is_some());
        let names =
            (self.rules.iter()).all(|rule| (rule.names.windows(2)).all(|two| two[0] < two[1]));
        let known = self.rules.iter().all(|rule| rule.does.is_known());
        let projects = are_whole(&self.projects);
        self.version == Self::VERSION && projects && named && declared && names && known
    }
}

/// Whether these projects of a canonical form are written in the one way in which a form writes them:
/// each once, in the order of their paths, each after the one above it and with that one's path before
/// its own name. The folders of each stand in their order, and no folder stands with two projects. A
/// folder that stands beside a project holds another one, and stands there once and in its order.
pub(super) fn are_whole(projects: &[RuleProject]) -> bool {
    let path_of = |id: ProjectId| {
        let project = projects.iter().find(|one| one.project == id);
        project.map(|one| one.path.as_str())
    };
    let in_order = (projects.windows(2)).all(|two| two[0].path < two[1].path);
    let once = (projects.iter().enumerate()).all(|(at, one)| {
        projects[..at]
            .iter()
            .all(|before| before.project != one.project)
    });
    let placed = projects.iter().all(|one| {
        let above = one.path.rsplit_once('/').map(|(above, _)| above);
        one.parent.map(path_of) == above.map(Some)
    });
    let place = |folder: &RuleFolder| {
        let node = folder.node.as_ref().map(ToString::to_string);
        (node, folder.folder.clone())
    };
    let filed = (projects.iter())
        .all(|one| (one.folders.windows(2)).all(|two| place(&two[0]) <= place(&two[1])));
    let mut stands = BTreeSet::new();
    let folders = projects.iter().flat_map(|one| &one.folders);
    let apart = folders.map(place).all(|at| stands.insert(at));
    let beside = projects.iter().all(|one| {
        let another = |other: &RuleOther| {
            let own = |folder: &RuleFolder| folder.node.is_none() && folder.folder == other.folder;
            (other.project, &other.path) != (one.project, &one.path) && !one.folders.iter().any(own)
        };
        one.others.iter().all(another)
            && (one.others.windows(2)).all(|two| two[0].folder < two[1].folder)
    });
    in_order && once && placed && filed && apart && beside
}

/// One standing rule, as [`SpelledRules`] spells it. A rule is known by its file and its name: two
/// checkouts of one project may each declare a rule of one name.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SpelledRule {
    /// Its name.
    pub rule: RuleName,
    /// The file that declares it, by its path on the node of the server.
    pub file: String,
    /// The project whose file declares it, one of the list that stands beside the rules, or `null` for a
    /// rule of the installation's file.
    pub project: Option<ProjectId>,
    /// The paths of the projects that its file names, each once and in the order of their bytes. None
    /// for a rule that names no project. One at which no project stands is among them, and a surface
    /// shows it as one: the rule holds in no project there, and in one that comes to stand there only
    /// once the person confirms it.
    pub names: Vec<String>,
    /// Where it holds.
    pub holds_in: RuleReach,
    /// What it does. Its classes and its kinds stand each once, in the order in which its file first
    /// gives them, and its patterns as its file gives them. Its consequences stand each once, in the
    /// order `publishes`, `merges`, `deletes`.
    pub does: RuleDoes,
}

/// Where a standing rule holds. Every rule says it, also one of a project's own file.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RuleReach {
    /// In every project of the list that stands beside the rules. A rule that answers does so there and
    /// nowhere else; one that asks holds in every other project and folder as well.
    Everywhere {},
    /// In these projects: each that the rule names, or whose file declares it, and each under one of
    /// them.
    Projects {
        /// Their ids, in the order of that list.
        projects: Vec<ProjectId>,
    },
    /// Something that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// A project of the list that stands beside the standing rules.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RuleProject {
    /// The project.
    pub project: ProjectId,
    /// Its names from the root down, joined by `/`. The last is its own.
    pub path: String,
    /// The project under which it stands, or `null` at the top. It stands in the same list.
    pub parent: Option<ProjectId>,
    /// Its folders: those in which its project file stands, and those that such a file names. One
    /// in a git worktree that stands with another of them is not listed. They stand in the order of
    /// their paths by their bytes, those of this node first and those of another by its name. A
    /// folder stands with one project alone: with the one whose project file stands in it, and
    /// where none does, with the one to which the server files it, by all files together. Another
    /// one whose file names it too stands in the list without it, if need be with no folder, and
    /// claims it ([`DeclaredProject::claimed_by`]). A folder that is not listed, since it lies in a
    /// worktree and stands with another of its project, is listed with no other project either.
    pub folders: Vec<RuleFolder>,
    /// The folders at the place of one of its folders in another checkout of the same repository, whose
    /// own project file says another project: two branches may each hold a project file of their own.
    /// Each stands here also where the server knows no project of that id, and where the worktree alone
    /// names the repository, which then stands as `null`. One that stands in no list of folders, that its
    /// repository names back, and that says what the form gives for its place already, is not named: a
    /// second worktree of a branch is nothing new to the person. They stand in the order of their paths
    /// by their bytes. A client shows them with the project: what the person was shown so is no move of
    /// it, and what one of them says later is.
    pub others: Vec<RuleOther>,
}

/// A folder at the place of a project, whose own project file says another one. It stands on the node of
/// the server.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RuleOther {
    /// Its path as the system of the node resolves it.
    pub folder: String,
    /// The git repository of which it lies in a checkout. `null` for a folder that holds its repository
    /// itself, and for one that its repository does not name back. The first is the checkout of the
    /// others, and the second counts for itself alone.
    pub repository: Option<RuleRepository>,
    /// The id of the project in its file. It may be one that the list does not hold.
    pub project: ProjectId,
    /// The path of the project in its file: its names from the root down, joined by `/`.
    pub path: String,
}

/// A folder of a project in which standing rules answer once they are confirmed for it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RuleFolder {
    /// The node, by the name that the project file gives, or `null` for the node of the server.
    pub node: Option<LandscapeName>,
    /// Its path as the system of the node resolves it, through every link, junction and short name. Of
    /// one that does not stand, and of one on another node, it is the path that the file gives.
    pub folder: String,
    /// Whether a folder stands there, as far as the server can tell: `false` for one on another node.
    /// No rule answers in one that did not stand as the rules were confirmed.
    pub stands: bool,
    /// The git repository of which it lies in a checkout. `null` for a folder that holds its repository
    /// itself, as most do, and for one in none, one that does not stand and one on another node.
    pub repository: Option<RuleRepository>,
}

/// The git repository of a folder that does not hold it itself: a folder in a worktree, or one further
/// down in a checkout. By it the server knows the same place in the other worktrees. Both paths are as
/// the system resolves them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RuleRepository {
    /// The folder in which git keeps the repository, which all its worktrees have in common.
    pub common: String,
    /// The checkout in which the folder lies: the one that holds the repository, or a worktree where the
    /// worktree names the repository and the repository names the worktree.
    pub checkout: String,
}

/// What a standing rule does. Two forms answer for the person, and one asks.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RuleDoes {
    /// Says yes to a permission.
    Yes {
        /// The classes of the tools whose calls it allows.
        classes: Vec<ToolClass>,
        /// The patterns of what a call asks that it allows. A list with none allows every call of its
        /// classes.
        patterns: Vec<String>,
        /// The consequences that it allows, which no rule allows without naming them.
        also: Vec<RuleConsequence>,
    },
    /// Takes the recommendation of an item after a wait.
    Recommended {
        /// The kinds of the items, by their names.
        kinds: Vec<String>,
        /// The wait from the raise.
        after: Duration,
    },
    /// Always asks the person, whatever another rule says.
    Ask {
        /// The classes of the tools, or none for every class.
        classes: Vec<ToolClass>,
        /// The patterns of what a call asks, or none for every call.
        patterns: Vec<String>,
        /// The consequences.
        consequences: Vec<RuleConsequence>,
    },
    /// Something that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

impl RuleDoes {
    /// Whether it answers for the person. What this build does not know may, so it counts as one that
    /// does: nobody takes it for a rule that only asks.
    pub fn answers(&self) -> bool {
        !matches!(self, Self::Ask { .. })
    }

    /// Whether this build knows the whole of it.
    fn is_known(&self) -> bool {
        match self {
            Self::Yes {
                also: consequences, ..
            }
            | Self::Ask { consequences, .. } => !consequences.contains(&RuleConsequence::Other),
            Self::Recommended { .. } => true,
            Self::Other => false,
        }
    }
}

/// What a call may do that no standing rule allows unless it names it. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RuleConsequence {
    /// It sends work out: a push, a publish of a package, a release.
    Publishes,
    /// It merges a branch or a pull request.
    Merges,
    /// It deletes files, branches or anything else.
    Deletes,
    /// A consequence that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// The standing rules as the definition files declare them now, against those that a person
/// confirmed last: `GET /v1/inbox/rules/declared`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct DeclaredRules {
    /// What `inbox.rules.confirm` takes: `sha256:` and the hash of the canonical form of the rules.
    /// `null` where `refused` says why nobody can confirm them.
    ///
    /// The form is one line of JSON in UTF-8 with no whitespace outside its texts, in which only a
    /// quotation mark, a backslash and the control characters below U+0020 are escaped, as
    /// `JSON.stringify` of ECMAScript writes them. It holds `form`, `version`, `projects` and `rules`, in
    /// this order: the mark `hive.standing_rules`, the version of the form, and the member `says` of each
    /// entry of `projects` and of `rules` of this answer, in its order. No member is left out, and one
    /// that is `null` is written so. Their order is:
    ///
    /// - a project: `project`, `path`, `parent`, `folders`, `others`; a folder: `node`, `folder`,
    ///   `stands`, `repository`; one of `others`: `folder`, `repository`, `project`, `path`; in
    ///   `repository` `common` and then `checkout`;
    /// - a rule: `rule`, `file`, `project`, `names`, `holds_in`, `does`; in `holds_in` `kind` and then
    ///   `projects`; in `does` `kind` and then `classes`, `patterns`, `also` of `yes`, `kinds`, `after` of
    ///   `recommended`, and `classes`, `patterns`, `consequences` of `ask`.
    ///
    /// The hash of this form, with one rule of each kind, is
    /// `sha256:d3160fc952a30f9639dc0fc3cb2f2bd8b0b4f1da40a8026922399ed71c870bbc`:
    ///
    /// `{"form":"hive.standing_rules","version":2,"projects":[{"project":"019af463-8f9b-7003-8203-040506070809","path":"clients","parent":null,"folders":[],"others":[]},{"project":"019af463-8f9b-7001-8203-040506070809","path":"clients/acme","parent":"019af463-8f9b-7003-8203-040506070809","folders":[{"node":null,"folder":"/srv/work/acme","stands":true,"repository":null},{"node":"laptop","folder":"C:\\work\\acme","stands":false,"repository":null}],"others":[]},{"project":"019af463-8f9b-7002-8203-040506070809","path":"clients/acme/shop","parent":"019af463-8f9b-7001-8203-040506070809","folders":[{"node":null,"folder":"/srv/work/shop","stands":true,"repository":{"common":"/srv/work/shop.git","checkout":"/srv/work/shop"}}],"others":[{"folder":"/srv/work/till","repository":{"common":"/srv/work/shop.git","checkout":"/srv/work/till"},"project":"019af463-8f9b-7004-8203-040506070809","path":"clients/acme/till"}]}],"rules":[{"rule":"tests","file":"/srv/hive/inbox.toml","project":null,"names":["clients/acme","clients/new"],"holds_in":{"kind":"projects","projects":["019af463-8f9b-7001-8203-040506070809","019af463-8f9b-7002-8203-040506070809"]},"does":{"kind":"yes","classes":["execute"],"patterns":["cargo test*"],"also":["publishes"]}},{"rule":"after-half-an-hour","file":"/srv/hive/inbox.toml","project":null,"names":[],"holds_in":{"kind":"everywhere"},"does":{"kind":"recommended","kinds":["question","limit"],"after":1800000}},{"rule":"never-quietly","file":"/srv/work/shop/.hive/inbox.toml","project":"019af463-8f9b-7002-8203-040506070809","names":[],"holds_in":{"kind":"projects","projects":["019af463-8f9b-7002-8203-040506070809"]},"does":{"kind":"ask","classes":["connector:tracker"],"patterns":["*--force*"],"consequences":["merges","deletes"]}}]}`
    pub declared: Option<BodyRef>,
    /// The version of the canonical form, 2 today. A client makes the form in the version that it
    /// knows. Where this is another one it sends no confirmation, and says that it is too old for these
    /// rules.
    pub version: u32,
    /// The confirmation in force, or `null` where nobody confirmed any rules.
    pub confirmed: Option<RulesConfirmation>,
    /// Why nobody can confirm the declared rules as they stand, or `null` where a person can.
    pub refused: Option<RulesRefused>,
    /// Each project in which one of the declared rules holds, each with a folder in or below a
    /// folder of one of those, and each above any of these, in the order of their paths by their
    /// bytes, as [`SpelledRules::projects`] says. None where `refused` says that the server does
    /// not give them.
    pub projects: Vec<DeclaredProject>,
    /// Every declared rule, in the order in which the server asks them. A rule of a file whose
    /// project the server leaves out, as one that two files claim, is not among them: it holds in
    /// no project, and every folder of that project asks. None where `refused` says that the server
    /// does not give them.
    pub rules: Vec<DeclaredRule>,
    /// Each project of the confirmation in force that `projects` does not hold any more, in the order
    /// of its form: one that no declared rule brings into it now, and one that the server does not know
    /// any more. No rule answers in one.
    pub gone_projects: Vec<GoneProject>,
    /// Each rule that the confirmation in force holds and that stands among the rules no more, in
    /// the order in which it was confirmed. One that answered is out of force already, and one that
    /// asks stays in force until the next confirmation.
    pub gone: Vec<SpelledRule>,
    /// Each folder of the node of the server that the confirmation in force gives a project and that the
    /// declared rules no longer give it, in the order of the form of that confirmation: the next one takes
    /// the folder from the project, and the rules of another one may answer there from then on. An agent can
    /// delete a project file, so a client shows each before it asks the person.
    ///
    /// None where no folder falls, where nobody confirmed any rules, and where `refused` says that the
    /// server does not give the rules. It is no part of the canonical form, so the confirmation names it by
    /// a hash of its own ([`ConfirmRulesRequest::falls`]). A server of an earlier revision leaves the member
    /// out, so a client that finds such a folder by `was` and by `gone_projects`, and not here, says that it
    /// does not know to whom the folder falls.
    #[serde(default)]
    pub falls: Vec<FallingFolder>,
}

/// A folder that the next confirmation of the standing rules takes from the project for which it was
/// confirmed: each entry of [`DeclaredRules::falls`]. Its texts may hold signs that a screen does not show,
/// as [`DeclaredRule::hidden_signs`] says of a rule, and a client looks through them itself.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct FallingFolder {
    /// Its path, as the confirmation in force names it.
    pub folder: String,
    /// The project for which it was confirmed, as the confirmation in force holds it.
    pub from: PlacedProject,
    /// The project whose rules answer in the folder once the declared rules are confirmed: the one around
    /// it, or the one at its place in another checkout of its repository. It may be the project of `from`
    /// itself: the declared rules name the folder no more, and those of that project answer there by the folder of
    /// it around this one, or by another checkout. `null` where no rule answers there then. For a folder that is
    /// gone it is the one whose rules would answer if somebody made it again, since an agent can do so after the
    /// person confirmed.
    pub to: Option<PlacedProject>,
}

impl FallingFolder {
    /// The reference to `falls` by which a confirmation names them, or `None` where no folder falls
    /// ([`ConfirmRulesRequest::falls`]).
    pub fn reference(falls: &[Self]) -> Option<BodyRef> {
        let text = || {
            serde_json::to_string(falls)
                .unwrap_or_else(|_| unreachable!("the folders are written as JSON"))
        };
        (!falls.is_empty()).then(|| reference_to(&text()))
    }
}

/// A project with its place among the others.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PlacedProject {
    /// The project.
    pub project: ProjectId,
    /// Its names from the root down, joined by `/`. The last is its own.
    pub path: String,
}

impl DeclaredRules {
    /// The canonical form of what this answer shows, in the version that this build makes.
    pub fn spelled(&self) -> SpelledRules {
        let projects = self.projects.iter().map(|project| project.says.clone());
        let rules = self.rules.iter().map(|rule| rule.says.clone());
        SpelledRules::new(projects.collect(), rules.collect())
    }

    /// The command that confirms what this answer shows, or `None` where none is sent: where nobody can
    /// confirm the rules, where the form is of a version that this build does not know, where something
    /// of a later revision stands in a rule, and where the hash is not that of what the answer shows.
    pub fn confirmation(&self) -> Option<ConfirmRulesRequest> {
        let spelled = self.spelled();
        let rules = spelled.reference();
        let shown = self.refused.is_none()
            && self.version == SpelledRules::VERSION
            && spelled.is_whole()
            && self.declared.as_ref() == Some(&rules);
        shown.then(|| ConfirmRulesRequest {
            rules,
            seen: self.confirmed.as_ref().map(|given| given.event),
            falls: FallingFolder::reference(&self.falls),
        })
    }
}

/// A confirmation of the standing rules by a person.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RulesConfirmation {
    /// The event that records it.
    pub event: EventId,
    /// When it was given.
    pub at: Timestamp,
    /// What was confirmed: the hash of the canonical form of the rules then. It may be of an earlier
    /// version of the form, so what differs is said by the projects and the rules and never by this
    /// hash alone.
    pub rules: BodyRef,
}

/// Why nobody can confirm the declared rules as they stand. Serialised with its `kind`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RulesRefused {
    /// Their canonical form is longer than 65,536 bytes, so the server gives neither the rules nor the
    /// projects.
    TooLong {
        /// How many bytes the form has.
        bytes: u32,
        /// The file whose rules take the most of them.
        file: String,
    },
    /// The sanitizer of the server does not pass them as they are, as where a pattern holds a
    /// secret, or the server has none that passes a text. It gives neither the rules nor the projects.
    NotPassed {},
    /// A file that may declare rules or a project does not load, so nobody knows all of them. The person
    /// mends it, or takes it away, before they can confirm.
    Unread {
        /// The files, in the order of their paths.
        files: Vec<String>,
    },
    /// A reason that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// A project of the declared rules, against the confirmation in force: each entry of
/// [`DeclaredRules::projects`].
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct DeclaredProject {
    /// What it is, as the canonical form spells it.
    pub says: RuleProject,
    /// What the project of this id was in the confirmation in force, where it was something else, and
    /// `null` where it was the same or stands in none.
    pub was: Option<RuleProject>,
    /// Whether the confirmation in force holds no project of this id.
    pub new: bool,
    /// A file from elsewhere that claims the id, the path or a folder of this project, or `null` where
    /// none does. The server cannot tell then whose the project is, so no rule answers in it or in one
    /// under it until the person takes the claim out of that file. It is no part of what is confirmed,
    /// so it does not change the hash.
    pub claimed_by: Option<String>,
    /// A folder of the project that stood as the rules were confirmed and that does not load now, as
    /// one that is gone, whose disk is not there or whose project file does not read. Or a file of the
    /// project that does not read, as that of a project that the server's home keeps, which has no folder
    /// here. `null` where each loads, and where nobody confirmed any rules. No rule answers in the project
    /// or in one under it until the folder or the file loads again. The person brings back a folder that
    /// is gone, or confirms the rules again, which leaves it out. A file that does not read has to be
    /// mended first: until then the rules cannot be confirmed either ([`RulesRefused::Unread`]). It is no
    /// part of what is confirmed.
    pub not_loaded: Option<String>,
    /// Whether one of the texts of `says` holds a sign that a screen does not show, as
    /// [`DeclaredRule::hidden_signs`] says it of a rule: its path, the path or the node of one of its
    /// folders, the path of one of its `others` or of the project there, or the repository or the
    /// checkout of one. It says nothing of `was`, nor does a
    /// [`GoneProject`] of its own, so a client looks through those texts itself.
    pub hidden_signs: bool,
}

/// A project that was confirmed and in which no declared rule holds now, or that the server does not
/// know any more: each entry of [`DeclaredRules::gone_projects`].
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct GoneProject {
    /// What it was in the confirmation in force.
    pub was: RuleProject,
    /// The file that claims it, as [`DeclaredProject::claimed_by`] says.
    pub claimed_by: Option<String>,
    /// A folder or a file of it that does not load, as [`DeclaredProject::not_loaded`] says.
    pub not_loaded: Option<String>,
}

/// A standing rule that a definition file declares: each entry of [`DeclaredRules::rules`].
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct DeclaredRule {
    /// What it says, as the canonical form spells it.
    pub says: SpelledRule,
    /// The line of its file at which it stands, from 1, or `null` for a confirmed rule whose file the
    /// server did not read since its start.
    pub line: Option<u32>,
    /// Whether it is in force: a rule that asks as soon as it is declared, and one that answers as far
    /// as the confirmation in force holds it, and in no project that [`DeclaredProject::claimed_by`] or
    /// [`DeclaredProject::not_loaded`] stops.
    pub in_force: bool,
    /// Why a rule that answers and that was confirmed waits for the next confirmation, also where
    /// it says again what was confirmed, and `null` for every other one.
    pub lapsed: Option<RuleLapse>,
    /// What the rule of this file and this name says in the confirmation in force, where it says
    /// something else there, and `null` where it says the same or stands in none.
    pub was: Option<SpelledRule>,
    /// Whether the confirmation in force holds no rule of this file and this name.
    pub new: bool,
    /// Whether it stands at another place among the rules that were confirmed: one of the fewest
    /// that leave the others in their order.
    pub moved: bool,
    /// Whether one of the texts of `says` holds a control character, a mark of direction or a character
    /// without width: its file, a path that it names, a class, a pattern or a kind. Such a text looks
    /// like another one where a screen acts on the sign or shows nothing, so a client shows the sign and
    /// says that there is one. It says nothing of `was` or of a rule of [`DeclaredRules::gone`], so a
    /// client looks through those texts itself. It is no part of what is confirmed.
    pub hidden_signs: bool,
}

/// Why a confirmed standing rule that answers waits for the next confirmation. It lapsed, so that
/// nobody brings back what the person took out by writing it again.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RuleLapse {
    /// Its file declared it no more.
    TakenOut,
    /// Its file declared it with other words.
    Changed,
    /// A project in which it was confirmed left the tree of the projects, or its place there.
    ProjectLeft {
        /// The project.
        project: ProjectId,
        /// The path that it had when the rule was confirmed.
        path: String,
    },
    /// The installation's file lost a rule that asks and that nobody had confirmed yet, or holds it
    /// with other words. It had taken from this one what it asks.
    AskingRuleWent {
        /// The rule that went.
        rule: RuleName,
    },
    /// A cause that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// The body of `POST /v1/inbox/rules/confirm`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfirmRulesRequest {
    /// The hash of what the person was shown, [`DeclaredRules::declared`]. Where the files declare
    /// something else by now it is `409 command_conflict`.
    pub rules: BodyRef,
    /// The event of the confirmation against which the person was shown the differences, the one in
    /// force as the client read them, or `null` where nobody had confirmed any rules. A confirmation
    /// given since is `409 command_conflict`.
    #[serde(default)]
    pub seen: Option<EventId>,
    /// The folders that fall with this confirmation, as the person was shown them: `sha256:` and the hash of
    /// [`DeclaredRules::falls`], or left out where none falls, so that a server of an earlier revision takes the
    /// command.
    ///
    /// What is hashed is the list as one line of JSON, written as the canonical form of the rules is: each entry
    /// with `folder`, `from` and `to`, in this order, and each project with `project` and then `path`. A
    /// client makes it of what it showed. The hash of this list is
    /// `sha256:508383c6e7033ddfc4a221868d4df6628fb652586157dc522e67c6983ef629e4`:
    ///
    /// `[{"folder":"/srv/work/the \"old\" café","from":{"project":"019af463-8f9b-7002-8203-040506070809","path":"clients/acme/café"},"to":{"project":"019af463-8f9b-7001-8203-040506070809","path":"clients/acme"}},{"folder":"C:\\work\\till","from":{"project":"019af463-8f9b-7004-8203-040506070809","path":"clients/acme/till"},"to":null}]`
    ///
    /// The disk says to which project a folder falls, and the hash of the rules does not hold it. So the server
    /// asks the disk again as it confirms. Where other folders fall by then, or one of them to another project,
    /// it is `409 command_conflict`. So it is where a folder falls and none is named here, as by a client that
    /// does not know this member and showed none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub falls: Option<BodyRef>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const EVENT: &str = "019af463-8f9b-7007-8203-040506070809";

    /// The golden example of the canonical form of the standing rules, one of each form.
    const SPELLED: &str = r#"{"form":"hive.standing_rules","version":2,"projects":[{"project":"019af463-8f9b-7003-8203-040506070809","path":"clients","parent":null,"folders":[],"others":[]},{"project":"019af463-8f9b-7001-8203-040506070809","path":"clients/acme","parent":"019af463-8f9b-7003-8203-040506070809","folders":[{"node":null,"folder":"/srv/work/acme","stands":true,"repository":null},{"node":"laptop","folder":"C:\\work\\acme","stands":false,"repository":null}],"others":[]},{"project":"019af463-8f9b-7002-8203-040506070809","path":"clients/acme/shop","parent":"019af463-8f9b-7001-8203-040506070809","folders":[{"node":null,"folder":"/srv/work/shop","stands":true,"repository":{"common":"/srv/work/shop.git","checkout":"/srv/work/shop"}}],"others":[{"folder":"/srv/work/till","repository":{"common":"/srv/work/shop.git","checkout":"/srv/work/till"},"project":"019af463-8f9b-7004-8203-040506070809","path":"clients/acme/till"}]}],"rules":[{"rule":"tests","file":"/srv/hive/inbox.toml","project":null,"names":["clients/acme","clients/new"],"holds_in":{"kind":"projects","projects":["019af463-8f9b-7001-8203-040506070809","019af463-8f9b-7002-8203-040506070809"]},"does":{"kind":"yes","classes":["execute"],"patterns":["cargo test*"],"also":["publishes"]}},{"rule":"after-half-an-hour","file":"/srv/hive/inbox.toml","project":null,"names":[],"holds_in":{"kind":"everywhere"},"does":{"kind":"recommended","kinds":["question","limit"],"after":1800000}},{"rule":"never-quietly","file":"/srv/work/shop/.hive/inbox.toml","project":"019af463-8f9b-7002-8203-040506070809","names":[],"holds_in":{"kind":"projects","projects":["019af463-8f9b-7002-8203-040506070809"]},"does":{"kind":"ask","classes":["connector:tracker"],"patterns":["*--force*"],"consequences":["merges","deletes"]}}]}"#;
    /// Its hash, computed apart from this crate.
    const SPELLED_HASH: &str =
        "sha256:d3160fc952a30f9639dc0fc3cb2f2bd8b0b4f1da40a8026922399ed71c870bbc";

    #[test]
    fn an_answer_says_how_far_it_came_and_which_item_it_keeps_in_the_list() {
        let item = |state: &str, answer: serde_json::Value| -> InboxItemView {
            serde_json::from_value(json!({
                "item": "019af463-8f9b-7001-8203-040506070809", "number": 1,
                "kind": { "kind": "permission", "request": EVENT },
                "question": format!("sha256:{}", "a".repeat(64)), "options": [],
                "recommended": null, "deadline": null, "raised_at": "2026-12-06T10:00:00.000Z",
                "project": null, "run": null, "agent": null, "session": null, "state": state,
                "answer": answer, "aside_until": null, "blocked": 0, "cold_at": null,
                "late_costs": null, "unpriced": false, "way": { "kind": "session" },
                "rule_takes": null,
            }))
            .expect("an item")
        };
        let by = json!({ "kind": "person", "person": "019af463-8f9b-7004-8203-040506070809" });
        let answer = |went: serde_json::Value| {
            let mut answer = json!({
                "event": EVENT, "by": by, "at": "2026-12-06T10:01:00.000Z", "choice": 0,
            });
            if !went.is_null() {
                answer["went"] = went;
            }
            answer
        };
        // Each word, with whether an item so answered is listed and takes another answer.
        let words = [
            (json!({ "kind": "on_its_way" }), Went::OnItsWay, true, true),
            (json!({ "kind": "reached" }), Went::Reached, false, false),
            (
                json!({ "kind": "earlier", "event": EVENT }),
                Went::Earlier {
                    event: EVENT.parse().expect("an event"),
                },
                false,
                false,
            ),
            (json!({ "kind": "gone" }), Went::Gone, false, false),
            (
                json!({ "kind": "not_reached" }),
                Went::NotReached,
                true,
                true,
            ),
            (
                json!({ "kind": "needs_words" }),
                Went::NeedsWords,
                true,
                true,
            ),
            (
                json!({ "kind": "another_call" }),
                Went::AnotherCall,
                true,
                true,
            ),
            (json!({ "kind": "rule_over" }), Went::RuleOver, true, true),
            (json!({ "kind": "unknown" }), Went::Unknown, true, true),
        ];
        for (text, went, listed, answerable) in words {
            assert_eq!(serde_json::to_value(&went).expect("JSON"), text);
            let read = item("answered", answer(text.clone()));
            assert_eq!(read.went(), Some(&went), "{text}");
            assert_eq!(read.listed(), listed, "{text}");
            assert_eq!(read.answerable(), answerable, "{text}");
            let is_read_again = went.may_change();
            assert_eq!(is_read_again, listed, "{text}: a client that shows it");
            for closed in ["expired", "withdrawn", "of_a_later_revision"] {
                let read = item(closed, answer(text.clone()));
                assert!(!read.listed() && !read.answerable(), "{closed}, {text}");
            }
            for waits in ["open", "taken"] {
                let read = item(waits, answer(text.clone()));
                assert!(read.listed() && read.answerable(), "{waits}, {text}");
            }
        }
        // A word of a later revision says that the item may wait still, and nothing that this build may act on.
        let later = item("answered", answer(json!({ "kind": "put_off", "until": 3 })));
        assert_eq!(later.went(), Some(&Went::Other));
        assert!(Went::Other.may_change(), "nor that it stays as it is");
        assert!(
            later.listed() && !later.answerable(),
            "the list of a later build decides, and this one offers no answer"
        );
        for waits in ["open", "taken"] {
            let read = item(waits, answer(json!({ "kind": "put_off" })));
            assert!(
                read.listed() && read.answerable(),
                "{waits}: it waits for the person, whatever the word"
            );
        }
        let closed = item("expired", answer(json!({ "kind": "put_off" })));
        assert!(
            !closed.listed() && !closed.answerable(),
            "an item that expired is over, whatever the word"
        );
        // A server that says nothing of it writes the answer as before this revision.
        let silent = item("answered", answer(serde_json::Value::Null));
        assert_eq!(silent.went(), None);
        assert!(
            !silent.listed() && !silent.answerable(),
            "an answer that says nothing of where it went keeps no item in the list"
        );
        let written = serde_json::to_value(silent.answer).expect("JSON");
        assert_eq!(written, answer(serde_json::Value::Null));
    }

    #[test]
    fn the_canonical_form_of_the_rules_and_its_hash_are_those_of_the_golden_example() {
        let read = SpelledRules::read(SPELLED).expect("the golden example is a canonical form");
        assert_eq!(read.text(), SPELLED);
        assert_eq!(read.reference().as_str(), SPELLED_HASH);
        assert_eq!(
            SpelledRules::new(Vec::new(), Vec::new())
                .reference()
                .as_str(),
            "sha256:bd76b4d5baea711dfe8d4aed36bf6ff9c0acd7496927d8c9ffe089bdda1c86f9",
            "no rule at all has a canonical form as well"
        );
        let answers: Vec<bool> = read.rules.iter().map(|rule| rule.does.answers()).collect();
        assert_eq!(answers, [true, true, false]);
        let later: RuleDoes =
            serde_json::from_value(json!({"kind": "shrugs"})).expect("a form of a later revision");
        assert!(
            later.answers(),
            "a form that this build does not know is taken for one that only asks"
        );
        // A client that is no Rust program reads the form where the document of the API says it.
        let document = schemars::schema_for!(DeclaredRules).to_value();
        let said = document["properties"]["declared"]["description"].as_str();
        let said = said.expect("the hash has words");
        assert!(
            said.contains(SPELLED) && said.contains(SPELLED_HASH),
            "{said}"
        );
    }

    /// A list that a person can confirm holds as many projects as a person has: a hundred, each with
    /// two folders, under a dozen rules that each name ten of them.
    /// The golden example of the folders that fall, one to another project and one to none.
    const FALLS: &str = r#"[{"folder":"/srv/work/the \"old\" café","from":{"project":"019af463-8f9b-7002-8203-040506070809","path":"clients/acme/café"},"to":{"project":"019af463-8f9b-7001-8203-040506070809","path":"clients/acme"}},{"folder":"C:\\work\\till","from":{"project":"019af463-8f9b-7004-8203-040506070809","path":"clients/acme/till"},"to":null}]"#;
    /// Its hash, computed apart from this crate.
    const FALLS_HASH: &str =
        "sha256:508383c6e7033ddfc4a221868d4df6628fb652586157dc522e67c6983ef629e4";

    /// The words of the member hold the same example, so whoever writes it anew can hold itself against it.
    #[test]
    fn the_folders_that_fall_are_named_by_the_hash_of_the_golden_example() {
        let falls: Vec<FallingFolder> = serde_json::from_str(FALLS).expect("the golden example");
        let hash = FallingFolder::reference(&falls).expect("two folders");
        assert_eq!(hash.as_str(), FALLS_HASH);
        assert_eq!(FallingFolder::reference(&[]), None);
        let schema = schemars::schema_for!(ConfirmRulesRequest).to_value();
        let words = schema["properties"]["falls"]["description"].as_str();
        let words = words.expect("the member is described");
        assert!(
            words.contains(FALLS) && words.contains(FALLS_HASH),
            "{words}"
        );
        // Each part counts, and so do the order and their number.
        let changed: [fn(&mut Vec<FallingFolder>); 7] = [
            |falls| falls[0].folder.push('2'),
            |falls| falls[0].from.path.push('2'),
            |falls| falls[0].from.project = falls[1].from.project,
            |falls| falls[0].to = None,
            |falls| falls[1].to = Some(falls[0].from.clone()),
            |falls| falls.reverse(),
            |falls| falls.truncate(1),
        ];
        for (at, change) in changed.iter().enumerate() {
            let mut other = falls.clone();
            change(&mut other);
            assert_ne!(FallingFolder::reference(&other), Some(hash.clone()), "{at}");
        }
    }

    #[test]
    fn a_hundred_projects_under_a_dozen_rules_fit_into_what_a_person_can_confirm() {
        let whole = SpelledRules::read(SPELLED).expect("the golden example");
        let id = |n: usize| {
            let text = format!("019af463-8f9b-7{n:03x}-8203-040506070809");
            text.parse::<ProjectId>().expect("an id")
        };
        let projects: Vec<RuleProject> = (0..100)
            .map(|n| RuleProject {
                project: id(n),
                path: format!("client-{:02}/a-service-{n:03}", n / 10),
                parent: Some(id(n)),
                folders: ["shopfront", "shopfront-of-a-colleague"]
                    .map(|name| RuleFolder {
                        node: None,
                        folder: format!(
                            "C:\\Users\\somebody\\work\\client-{:02}\\{name}-{n:03}",
                            n / 10
                        ),
                        stands: true,
                        repository: None,
                    })
                    .to_vec(),
                others: Vec::new(),
            })
            .collect();
        let rules = (0..12).map(|n| SpelledRule {
            holds_in: RuleReach::Projects {
                projects: (0..10).map(|at| id(n + at)).collect(),
            },
            ..whole.rules[0].clone()
        });
        let form = SpelledRules::new(projects, rules.collect()).text();
        assert!(form.len() < RULES_MOST * 3 / 4, "{} bytes", form.len());
        // The bound is said in words, and is the one of the words of an item.
        let document = schemars::schema_for!(RulesRefused).to_value().to_string();
        let said = format!(
            "longer than {},{:03} bytes",
            RULES_MOST / 1000,
            RULES_MOST % 1000
        );
        assert!(document.contains(&said), "{said}: {document}");
    }

    #[test]
    fn what_changes_an_answer_changes_the_hash() {
        let whole = SpelledRules::read(SPELLED).expect("the golden example");
        let mut others = vec![whole.reference()];
        let changed: [fn(&mut SpelledRules); 24] = [
            |rules| rules.rules.swap(0, 1),
            |rules| {
                rules.rules.pop();
            },
            |rules| rules.rules[0].holds_in = RuleReach::Everywhere {},
            |rules| {
                rules.rules[0].holds_in = RuleReach::Projects {
                    projects: Vec::new(),
                };
            },
            // The person was shown that a path names no project yet, and which file says all this.
            |rules| rules.rules[0].names.truncate(1),
            |rules| rules.rules[0].file.push('~'),
            // What a project is: its place, its folders, and where each of them is.
            |rules| rules.projects[1].parent = None,
            |rules| rules.projects[1].path.push('s'),
            |rules| {
                rules.projects.pop();
            },
            |rules| {
                rules.projects[1].folders.pop();
            },
            |rules| rules.projects[1].folders[0].folder.push('s'),
            |rules| rules.projects[1].folders[1].node = None,
            |rules| rules.projects[1].folders[1].stands = true,
            |rules| rules.projects[2].folders[0].repository = None,
            |rules| {
                let of = rules.projects[2].folders[0].repository.as_mut();
                of.expect("a repository").common.push('s');
            },
            |rules| {
                let of = rules.projects[2].folders[0].repository.as_mut();
                of.expect("a repository").checkout.push('s');
            },
            // And which folder at its place says another one.
            |rules| rules.projects[2].others.clear(),
            |rules| rules.projects[2].others[0].folder.push('s'),
            |rules| rules.projects[2].others[0].repository = None,
            |rules| rules.projects[2].others[0].project = unknown_project(),
            |rules| rules.projects[2].others[0].path.push('s'),
            |rules| rules.rules[2].project = None,
            |rules| {
                rules.rules[1].does = RuleDoes::Recommended {
                    kinds: vec!["question".into(), "limit".into()],
                    after: Duration::from_millis(1_799_999).expect("a wait"),
                };
            },
            |rules| {
                rules.rules[0].does = RuleDoes::Yes {
                    classes: vec![ToolClass::Execute],
                    patterns: vec!["cargo test*".into()],
                    also: Vec::new(),
                };
            },
        ];
        for change in changed {
            let mut rules = whole.clone();
            change(&mut rules);
            let reference = rules.reference();
            assert!(!others.contains(&reference), "{}", rules.text());
            others.push(reference);
        }
    }

    /// The one is the checkout that holds the repository, and the other a worktree that its repository
    /// does not name back. The person is shown each of them.
    #[test]
    fn a_folder_beside_a_project_stands_in_the_form_without_a_repository() {
        let mut rules = SpelledRules::read(SPELLED).expect("the golden example");
        rules.projects[2].others[0].repository = None;
        let text = rules.text();
        let beside = r#"{"folder":"/srv/work/till","repository":null,"#;
        assert!(
            text.contains(beside),
            "the form says that no repository names the folder: {text}"
        );
        assert_eq!(SpelledRules::read(&text), Some(rules));
    }

    #[test]
    fn a_text_that_is_not_known_whole_spells_no_rules() {
        for (why, text) in [
            (
                "a member of a later revision",
                SPELLED.replace(r#""also":"#, r#""unless":[],"also":"#),
            ),
            (
                "a later version",
                SPELLED.replace(r#""version":2"#, r#""version":3"#),
            ),
            (
                "the first version, which no server gave a person",
                SPELLED.replace(r#""version":2"#, r#""version":1"#),
            ),
            ("no version", SPELLED.replace(r#""version":2,"#, "")),
            (
                "a project that does not say what stands beside it",
                SPELLED.replacen(r#","others":[]"#, "", 1),
            ),
            (
                "a form of a later revision",
                SPELLED.replace(r#""kind":"ask""#, r#""kind":"tell""#),
            ),
            (
                "a consequence of a later revision",
                SPELLED.replace("merges", "deploys"),
            ),
            (
                "the name that stands for a consequence which a build does not know",
                SPELLED.replace("merges", "other"),
            ),
            (
                "a member that is left out",
                SPELLED.replace(r#""names":[],"#, ""),
            ),
            (
                "no mark",
                SPELLED.replace(r#""form":"hive.standing_rules","#, ""),
            ),
            (
                "the mark of something else",
                SPELLED.replace("hive.standing_rules", "hive.definition"),
            ),
            (
                "a reach of a later revision",
                SPELLED.replace("everywhere", "tagged"),
            ),
            (
                "a project above that the list does not hold",
                SPELLED.replacen(
                    r#""parent":"019af463-8f9b-7003"#,
                    r#""parent":"019af463-8f9b-7009"#,
                    1,
                ),
            ),
            (
                "a project that stands at another path than under the one above it",
                SPELLED.replace("clients/acme/shop", "clients/acme-shop"),
            ),
            ("no JSON", "rules".to_owned()),
        ] {
            assert_ne!(text, SPELLED, "{why}");
            assert_eq!(SpelledRules::read(&text), None, "{why}: {text}");
        }
        let whole = SpelledRules::read(SPELLED).expect("the golden example");
        let (first, second) = (whole.projects[1].project, whole.projects[2].project);
        let reaches = |rules: &mut SpelledRules, rule: usize, projects: &[ProjectId]| {
            rules.rules[rule].holds_in = RuleReach::Projects {
                projects: projects.to_vec(),
            };
        };
        let mut swapped = whole.clone();
        swapped.projects.swap(1, 2);
        reaches(&mut swapped, 0, &[second, first]);
        let mut twice = whole.clone();
        twice.projects[2].project = first;
        reaches(&mut twice, 0, &[first]);
        reaches(&mut twice, 2, &[first]);
        let mut folders = whole.clone();
        folders.projects[1].folders.reverse();
        let mut unknown = whole.clone();
        reaches(&mut unknown, 0, &[first, unknown_project()]);
        let mut reached = whole.clone();
        reaches(&mut reached, 0, &[second, first]);
        let mut again = whole.clone();
        reaches(&mut again, 0, &[first, first]);
        let mut names = whole.clone();
        names.rules[0].names.reverse();
        let mut named = whole.clone();
        named.rules[0].names[1] = named.rules[0].names[0].clone();
        let mut elsewhere = whole.clone();
        elsewhere.rules[0].project = Some(unknown_project());
        let folder = whole.projects[1].folders[0].clone();
        let mut doubled = whole.clone();
        doubled.projects[1].folders.insert(0, folder.clone());
        let mut shared = whole.clone();
        shared.projects[2].folders.insert(0, folder);
        let mut beside = whole.clone();
        let other = beside.projects[2].others[0].clone();
        beside.projects[2].others.push(other.clone());
        let mut itself = whole.clone();
        itself.projects[2].others[0].project = second;
        itself.projects[2].others[0].path = itself.projects[2].path.clone();
        let mut own = whole;
        own.projects[2].others[0].folder = own.projects[2].folders[0].folder.clone();
        for (why, rules) in [
            (
                "projects in another order than that of their paths",
                swapped,
            ),
            ("one project twice", twice),
            ("the folders of a project in another order", folders),
            ("a project of a rule that the list does not hold", unknown),
            ("the projects of a rule in another order", reached),
            ("a project of a rule twice", again),
            ("the paths that a file names in another order", names),
            ("a path that a file names twice", named),
            (
                "a rule of the file of a project that the list does not hold",
                elsewhere,
            ),
            ("a folder of a project twice", doubled),
            ("one folder with two projects", shared),
            ("a folder beside a project twice", beside),
            ("a folder beside a project that says the same one", itself),
            ("a folder of a project that stands beside it too", own),
        ] {
            assert_eq!(SpelledRules::read(&rules.text()), None, "{why}");
        }
    }

    /// A project that the golden example does not hold.
    fn unknown_project() -> ProjectId {
        let id = "019af463-8f9b-7009-8203-040506070809";
        id.parse().expect("an id")
    }

    /// An answer that declares the rules of the golden example, confirmed before by the event `EVENT`.
    fn declared() -> DeclaredRules {
        let whole = SpelledRules::read(SPELLED).expect("the golden example");
        DeclaredRules {
            declared: Some(whole.reference()),
            version: whole.version,
            confirmed: Some(RulesConfirmation {
                event: EVENT.parse().expect("an id"),
                at: Timestamp::MIN,
                rules: BodyRef::try_from(SPELLED_HASH.replace("1b", "2b")).expect("a reference"),
            }),
            refused: None,
            projects: (whole.projects.into_iter())
                .map(|says| DeclaredProject {
                    says,
                    was: None,
                    new: false,
                    claimed_by: None,
                    not_loaded: None,
                    hidden_signs: false,
                })
                .collect(),
            rules: (whole.rules.into_iter().zip(1..))
                .map(|(says, line)| DeclaredRule {
                    says,
                    line: Some(line),
                    in_force: true,
                    lapsed: None,
                    was: None,
                    new: false,
                    moved: false,
                    hidden_signs: false,
                })
                .collect(),
            gone_projects: Vec::new(),
            gone: Vec::new(),
            falls: Vec::new(),
        }
    }

    /// A client confirms what it showed and nothing that it does not know: where the server says more
    /// than this build reads, the command is not made.
    #[test]
    fn a_client_confirms_only_what_it_showed_whole() {
        let whole = declared();
        let made = whole.confirmation().expect("what was shown is confirmed");
        assert_eq!(made.rules.as_str(), SPELLED_HASH);
        assert_eq!(made.seen, whole.confirmed.as_ref().map(|given| given.event));
        let mut first = declared();
        first.confirmed = None;
        assert_eq!(first.confirmation().expect("the first one").seen, None);
        // What stops the answers of a project is said beside it and is no part of what is confirmed.
        let mut stopped = declared();
        stopped.projects[1].claimed_by = Some("/srv/work/other/.hive/project.toml".to_owned());
        stopped.projects[2].not_loaded = Some("/srv/work/shop".to_owned());
        assert_eq!(stopped.confirmation().as_ref(), Some(&made));
        // The folders that fall are named beside it, and an answer of an earlier revision says none.
        assert_eq!(made.falls, None);
        let mut falls = declared();
        falls.falls = serde_json::from_str(FALLS).expect("the golden example");
        let named = falls.confirmation().expect("what was shown is confirmed");
        assert_eq!(named.falls.as_ref().map(BodyRef::as_str), Some(FALLS_HASH));
        let but_for_them = ConfirmRulesRequest {
            falls: None,
            ..named
        };
        assert_eq!(but_for_them, made);
        let mut says = serde_json::to_value(&falls).expect("the answer is written");
        assert_eq!(says["falls"][1]["to"], serde_json::Value::Null);
        let read: DeclaredRules = serde_json::from_value(says.clone()).expect("the answer reads");
        assert_eq!(read, falls);
        says.as_object_mut().expect("an object").remove("falls");
        let earlier: DeclaredRules = serde_json::from_value(says).expect("an earlier answer reads");
        assert_eq!(earlier, whole);

        let named = |rules: &mut DeclaredRules| {
            rules.declared = Some(rules.spelled().reference());
        };
        let refused = |refused| {
            let mut rules = declared();
            rules.refused = Some(refused);
            rules
        };
        let mut later = declared();
        later.version += 1;
        let mut other = declared();
        other.rules[0].says.names.pop();
        let mut unknown = declared();
        unknown.rules[1].says.does = RuleDoes::Other;
        named(&mut unknown);
        let mut reaches = declared();
        reaches.rules[1].says.holds_in = RuleReach::Other;
        named(&mut reaches);
        let mut does_more = declared();
        let RuleDoes::Yes { also, .. } = &mut does_more.rules[0].says.does else {
            panic!("the first rule of the example says yes");
        };
        *also = vec![RuleConsequence::Other];
        named(&mut does_more);
        let mut none = declared();
        none.declared = None;
        for (why, rules) in [
            ("a version that this build does not know", later),
            ("other rules than those of the hash", other),
            ("a form of a later revision", unknown),
            ("a reach of a later revision", reaches),
            ("a consequence of a later revision", does_more),
            ("no hash", none),
            ("a refusal", refused(RulesRefused::NotPassed {})),
            (
                "a refusal of a later revision",
                refused(RulesRefused::Other),
            ),
        ] {
            assert_eq!(rules.confirmation(), None, "{why}");
        }
    }

    #[test]
    fn a_refusal_names_the_file_that_the_person_looks_at() {
        let file = "/srv/hive/inbox.toml";
        for (refused, written) in [
            (
                RulesRefused::TooLong {
                    bytes: 65_537,
                    file: file.to_owned(),
                },
                json!({"kind": "too_long", "bytes": 65_537, "file": file}),
            ),
            (RulesRefused::NotPassed {}, json!({"kind": "not_passed"})),
            (
                RulesRefused::Unread {
                    files: vec![file.to_owned()],
                },
                json!({"kind": "unread", "files": [file]}),
            ),
        ] {
            assert_eq!(serde_json::to_value(&refused).expect("it writes"), written);
            let read: RulesRefused = serde_json::from_value(written).expect("it reads");
            assert_eq!(read, refused);
        }
        let later = json!({"kind": "paused", "until": 3});
        let read: RulesRefused = serde_json::from_value(later).expect("a later one reads");
        assert_eq!(read, RulesRefused::Other);
    }

    #[test]
    fn a_rule_says_why_it_lapsed_and_a_cause_of_a_later_revision_reads_as_other() {
        let project = "019af463-8f9b-7001-8203-040506070809";
        let left = RuleLapse::ProjectLeft {
            project: project.parse().expect("an id"),
            path: "clients/acme".to_owned(),
        };
        let went = RuleLapse::AskingRuleWent {
            rule: "never-quietly".parse().expect("a name"),
        };
        for (cause, written) in [
            (RuleLapse::TakenOut, json!({"kind": "taken_out"})),
            (RuleLapse::Changed, json!({"kind": "changed"})),
            (
                left,
                json!({"kind": "project_left", "project": project, "path": "clients/acme"}),
            ),
            (
                went,
                json!({"kind": "asking_rule_went", "rule": "never-quietly"}),
            ),
        ] {
            assert_eq!(
                serde_json::to_value(&cause).expect("a cause writes"),
                written
            );
            let read: RuleLapse = serde_json::from_value(written).expect("a cause reads");
            assert_eq!(read, cause);
        }
        let later = json!({"kind": "expired", "after": 3});
        let read: RuleLapse = serde_json::from_value(later).expect("a later cause reads");
        assert_eq!(read, RuleLapse::Other);
    }

    #[test]
    fn a_confirmation_names_the_hash_the_confirmation_before_it_and_what_falls_and_nothing_else() {
        for seen in [None, Some(EVENT)] {
            let body = json!({ "rules": SPELLED_HASH, "seen": seen });
            let read: ConfirmRulesRequest =
                serde_json::from_value(body).expect("the JSON of the test reads as its type");
            assert_eq!(read.rules.as_str(), SPELLED_HASH);
            assert_eq!(read.seen.map(|event| event.to_string()).as_deref(), seen);
            assert_eq!(read.falls, None);
            // A server of an earlier revision refuses a member that it does not know.
            let sent = serde_json::to_value(&read).expect("the command is written");
            assert_eq!(sent, json!({ "rules": SPELLED_HASH, "seen": seen }));
        }
        let falls = json!({ "rules": SPELLED_HASH, "seen": EVENT, "falls": FALLS_HASH });
        let read: ConfirmRulesRequest =
            serde_json::from_value(falls.clone()).expect("the JSON of the test reads as its type");
        assert_eq!(serde_json::to_value(&read).expect("it is written"), falls);
        for wrong in [
            json!({}),
            json!({ "rules": null }),
            json!({ "rules": "take-recommendation" }),
            json!({ "rules": SPELLED_HASH, "seen": "x" }),
            json!({ "rules": SPELLED_HASH, "actor": "x" }),
            json!({ "rules": SPELLED_HASH, "falls": [] }),
        ] {
            assert!(
                serde_json::from_value::<ConfirmRulesRequest>(wrong.clone()).is_err(),
                "{wrong}"
            );
        }
    }

    #[test]
    fn an_answer_takes_an_option_words_and_what_it_saw_and_nothing_else() {
        let read: AnswerRequest = serde_json::from_value(json!({"choice": 1, "seen": EVENT}))
            .expect("the JSON of the test reads as its type");
        assert_eq!(read.choice, Some(1));
        assert_eq!(read.text, None);
        assert_eq!(
            read.seen.map(|event| event.to_string()).as_deref(),
            Some(EVENT)
        );
        assert!(
            serde_json::from_value::<AnswerRequest>(json!({"choice": 0, "actor": "x"})).is_err(),
            "a command names no actor, and its body takes no other field"
        );
        assert!(
            serde_json::from_value::<DeferRequest>(json!({})).is_err(),
            "a defer names its time"
        );
    }

    #[test]
    fn words_are_cut_after_the_last_whole_character_within_the_bound_and_say_so() {
        let whole = "a".repeat(WORDS_MOST);
        assert_eq!(
            Words::of(&whole),
            Words {
                text: whole.clone(),
                cut: false
            }
        );
        assert_eq!(
            Words::of(&format!("{whole}b")),
            Words {
                text: whole.clone(),
                cut: true
            }
        );
        // A character of three bytes that starts one byte before the bound is left out whole.
        let words = Words::of(&format!("{}\u{20ac}", &whole[1..]));
        assert_eq!((words.text.as_str(), words.cut), (&whole[1..], true));
    }

    #[test]
    fn the_whole_words_go_on_past_the_bound_of_the_list_to_one_of_their_own() {
        let long = "a".repeat(WHOLE_MOST);
        assert!(Words::of(&long).cut, "the list gives the start");
        let whole = Words::whole(&long);
        assert_eq!((whole.text.len(), whole.cut), (WHOLE_MOST, false));
        let words = Words::whole(&format!("{}\u{20ac}", &long[1..]));
        assert_eq!((words.text.len(), words.cut), (WHOLE_MOST - 1, true));
    }

    #[test]
    fn an_item_with_no_words_leaves_the_member_out_and_reads_without_it() {
        let view = json!({
            "item": EVENT, "number": 1, "kind": {"kind": "question"},
            "question": format!("sha256:{}", "a".repeat(64)), "options": [], "recommended": null,
            "deadline": null, "raised_at": "2030-01-04T22:10:00.000Z", "project": null,
            "run": null, "agent": null, "session": null, "state": "open", "answer": null,
            "aside_until": null, "blocked": 0, "cold_at": null, "late_costs": null,
            "unpriced": false, "way": {"kind": "session"}, "rule_takes": null
        });
        let read: InboxItemView =
            serde_json::from_value(view.clone()).expect("an item of a revision before reads");
        assert_eq!(read.said, None);
        assert_eq!(
            serde_json::to_value(&read).expect("an item writes"),
            view,
            "an item with no words is written as before"
        );
    }

    #[test]
    fn a_state_or_a_way_of_a_later_revision_reads_as_other() {
        assert_eq!(
            serde_json::from_value::<ItemState>(json!("put_off"))
                .expect("the JSON of the test reads as its type"),
            ItemState::Other
        );
        assert_eq!(
            serde_json::from_value::<WayView>(json!({"kind": "phone"}))
                .expect("the JSON of the test reads as its type"),
            WayView::Other
        );
        assert_eq!(
            serde_json::to_value(WayView::Attach {
                harness_session: None,
                command: Some("hive attach 3".into()),
            })
            .expect("a value of the test writes as JSON"),
            json!({"kind": "attach", "harness_session": null, "command": "hive attach 3"})
        );
    }
}
