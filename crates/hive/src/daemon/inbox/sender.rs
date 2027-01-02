//! Whose an answer to an item is: a command of the inbox is the person's, and never that of the
//! processes of a session, and so are the confirmation of the standing rules, which answer for the
//! person from then on, the turn of the setting steer, a prompt into a session, which answers "done,
//! awaiting you" by another door, the other commands on a session that Hive launches, which are its
//! launch, its interrupt, its stop, the rotation of its agent and the return to it, the command that sets a
//! budget, the two commands on the order of the person's accounts, and the way to a page, which answers for the person (`docs/concepts/needs-you.md`).
//!
//! An agent runs as the person's user, so it can read the token of `api.json` and send an answer to
//! its own request as the person. So the socket asks the system, for each command of the inbox and
//! each of a session that carries that token, whose the connection is (`holder.rs`), against every
//! process that was named as the harness of a session and that still runs (`Watched::harnesses`), of a session
//! that Hive launched from the start of its harness on, whatever the log says of it (`watch/keepers.rs`), and
//! the hub refuses the command, `422 command_refused`, where:
//!
//! - the connection comes from the process of a session's harness, from below it, or from a process
//!   that its environment says was started below it;
//! - the system names no process that holds it, or one that ended (`Untold::Ended`);
//! - on Windows, nothing says what started the process that holds it, since it is a program of Git Bash's
//!   own, as a script of `bash` is (`Untold::Bare`);
//! - the live session that asked the item, or that the prompt goes to, is one of which the watch
//!   knows no process (`Watched::knows`), as after a start of the daemon and before the next hook of
//!   that session, where its hooks name none that can be a harness, or where the process that they
//!   named ended: no climb would find that session, so nothing tells its processes from the person's.
//!   Of a session that Hive launched, its keeper wrote which process that is, and the watch asks that
//!   record first (`watch/keepers.rs`), so that a restart refuses no prompt of the person, but where a hook
//!   said that another harness, which names no process, acts in the session. While the launch of a session is under
//!   way that record is not there yet, and the watch knows of it that nothing of it runs, or below which keeper it
//!   starts, so that one launch of the person does not hold up the next. A launch
//!   is about no session that runs: any live one may have sent it, so it is refused while the watch
//!   knows no process of any one of them. A rotation and the return to a session that ended start one
//!   as well and can give it a prompt, so they are judged as a launch is. So are a skip of an account and a
//!   new order of the accounts, which move the work of the person to another account, but for a page, which
//!   takes both while such a session runs. Two kinds do not count for that. The one is a session that
//!   the file of the home holds under a process that runs (`Watched::runs_by_the_file`), since what
//!   comes from there is found by the climb and refused, and who writes that file by hand gets a page
//!   by it already. The other is one whose last event lies before the start of the system, and which
//!   no hook named since the daemon started. Such a command comes after every hook that the spool holds
//!   (`listen.rs`, The serving), so a session whose start waits there counts. So does one that waits for its folder, for an hour
//!   after its last hook (`waits.rs`), though the log holds nothing of it.
//!   An interrupt and a stop are not refused for that, so a session
//!   that the watch does not know can interrupt and stop one that Hive launched, as every program of
//!   the person's user can end it without Hive: a stop is the brake of the person. A
//!   confirmation of the standing rules is about no session either: every live one may have written the
//!   file that declares them. So it is refused while the watch knows no process of any one of them, and the
//!   two kinds that do not count for a launch count for it. It comes after the hooks of the spool as well.
//!   All of this goes for a turn of the setting steer that turns it on too. One that turns it off takes a right
//!   away, so it is not refused for that and waits for no hook (`steered.rs`);
//! - the climb from the sender broke off, the system does not give its environment, and a session
//!   runs whose own process the system does not show the daemon either (`Watched::closed`), as one
//!   that the person started in the terminal of an administrator. What such a session starts has more
//!   rights than the daemon too, and a program such as `timeout` of Git Bash takes it out of the tree,
//!   so then nothing tells it from the person's.
//!
//! A refusal names the process of the harness and the session that the sender is laid to, so that a
//! person who is refused sees what to blame and what to end.
//!
//! # With the credential of a page
//!
//! Only the person's browser holds the credential of a page. But a session can make itself a page while
//! the watch knows no process of it (A session that is not known, below), and it is known later: so an
//! answer, a confirmation of the standing rules, a prompt, the other commands and a budget are asked about with
//! that credential too
//! ([`Persons::asked_of_a_page`]), and one function judges them ([`not_the_persons_by_a_page`]). The person
//! is behind such a request where the system names a process that is no session's, also where the watch
//! does not know the session that it is about, since the page is the way that the refusals name. A command
//! that starts a session is judged as with the token, also where a page sends it: any live session may be behind
//! it, so one that the watch does not know is in its way, and nothing starts for a sender that nobody names. So is
//! a command that sets a budget (A budget, below).
//!
//! Where the system names no process, or one that ended, a program of a session may have sent the request
//! and ended at once. So the socket asks a second time where that may help (`Whose::asks_again`), and the request is
//! then refused with the word to send it again. A program of Git Bash's own that does not say what started
//! it is refused as with the token. Two answers are no such case
//! ([`may_come_from_elsewhere`]). The daemon listens on the loopback alone, so a browser on another
//! machine comes through a program here, the `sshd` of a tunnel or a proxy, and that program is what the
//! system tells of. Windows names it. Linux names no process, but the user of a program of another user;
//! and of one of the person's own user that hides, as `sshd` does, every one that hides is climbed from
//! (`holder.rs`). macOS says neither, and there the request is refused with what helps. So is one that
//! comes through such an `sshd` where Linux keeps the processes of other users from the daemon (`/proc` mounted
//! with `hidepid`): no look names it, and a terminal that `ssh` opens is the place to answer from. That is the
//! place as well where a login holds a capability that the daemon does not (`holder.rs`, The holders): each of
//! its programs hides, the person's browser with them, so while a session of that login runs all of them are
//! refused as ones that may be its own. A session with more rights than
//! the daemon runs on Linux as another user, so while one runs a program of another user is refused as well.
//! What is taken though no process was named leaves a line in the diagnostics ([`not_named`]).
//!
//! # The way to a page
//!
//! So no session may come to such a credential. The same question stands before both steps of the
//! way to one, with the setting steer and without it, since a page reads the conversations then as
//! well: the making of a one-time code (`POST /v1/codes`), which the token of `api.json` is enough
//! for, and its use (`POST /v1/open`), since a session can read the file that `hive open` wrote for
//! the browser before the browser does. Each is refused,
//! `403 origin_refused`, where it comes from the processes of a session, or may come from those of
//! one with more rights than the daemon as above, where it is a program of Git Bash's own that does not say
//! what started it, and where a session may have sent it by a program
//! that ended ([`may_be_left_behind`]): a child of that program holds the connection on and reads
//! the answer, and Windows names the program that made it and no other. A browser on another machine
//! comes through a program of another user or one that hides, and is taken, on macOS too, where the
//! system says no more than that it shows nobody (`holder::REFUSED_MAY_BE_ELSEWHERE`): with such a page
//! nothing is done there, as said above, and it reads. Where Linux says that, nothing of the person's holds the
//! connection. Where Linux keeps the processes of other users from the daemon, no page opens for a browser on
//! another machine that comes through an `sshd` of the person's user, and none opens in a login that holds a
//! capability which the daemon does not while a session of that login runs. The refusal names what works in
//! both: `hive tui` in a terminal that `ssh` opens. A code
//! whose use was refused is not used up, so the person's page still opens with it. The use is asked
//! about only where the code waits to be used: it needs no credential, and a program that hands in
//! any other code would make the daemon look for nothing. The questions that wait are answered by one
//! look (`holder.rs`), so none of them holds up an answer of the person.
//!
//! # A session that is not known
//!
//! No question stands of a page for a session of which the watch knows no process, and none can: a
//! page is for every session, and to refuse it while one of them is not known would lock the person
//! out of all.
//!
//! # A conversation
//!
//! A read that gives what was said in a session is the person's: its conversation and its title, the words of
//! the items of the inbox, and the events of the log. A conversation
//! is text that no sanitizer saw on its way to another model, it may hold words that steer an agent, and a
//! session has its own already. So the question stands before such a route too, with the setting steer and
//! without it, for a request with the token of `api.json`, and is judged as that of a step on the way to a
//! page is: the request is refused, `403 origin_refused`, where it comes from the processes of a
//! session, whichever session it asks about, or may come from those of one with more rights than
//! the daemon, from a program of one that ended or from one that does not say what started it, and nowhere
//! else. The person who types the command in the
//! shell of a session sends it from a process of that session, so the refusal says where to type it.
//!
//! The hub names the reads that a session is answered and not those that it is refused
//! (`hub.rs`, `TOLD_TO_A_SESSION`), so a new read is the person's until somebody says that it gives no such text.
//!
//! # Who sent it
//!
//! Some routes are for the person and for an agent, each in its own name: an agent changes a task as
//! itself. A `Serve` names such a route (`parts::Serve::asks_sender`), nobody is refused by it here,
//! and the `Serve` is told who sent the request ([`Sender`]). It is judged by the rule of a launch
//! ([`sender_of`]), so no process is the person on one route and an agent on another: the agent of a
//! session, or the person, or nobody that the daemon can name, as while a live session is not known, but
//! for the two kinds that hold up no launch (above). It is narrower than a launch in one thing: what Claude Code
//! started that runs no session which Hive knows is nobody's, by the tree or by its environment
//! (`holder.rs`, A harness that no session names), also below the harness of a session, whose agent it
//! would be otherwise. So is that of which nothing says what started it, whether Hive knows a session or none:
//! on Windows a script of Git Bash whose starter ended, and a terminal that was opened as administrator. The
//! person's own are among them, and the refusal sends them to an ordinary terminal or the web UI.
//!
//! A refusal may lay a request to any session that a process was ever named for. A name has to be the
//! right one, since something is written under it. So a process of a session is an agent only where
//! its harness runs exactly one live session now, by a hook since the start of the daemon.
//! A harness goes on in another session within one process, as after `/clear`: from the start of the
//! next one on the agent is that of the next. It is nobody's between the two, where the end of the one
//! before was not told, and while the file of the home or a record of the harness alone names the process:
//! a record is read a while after the harness went on elsewhere.
//!
//! A request with the credential of a page is asked about as well, since a session can have made itself
//! a page. No agent needs one to act as itself, and the person may use a browser that a session opened,
//! so such a request from a process of a session is nobody's. From a process of no session it is the
//! person's, by the rule above. Where the system names no process for it, it is the person's only where it
//! may come from a browser on another machine ([`may_come_from_elsewhere`]), and nobody's elsewhere, as
//! that of a program that closed its connection at once. While a session runs with more rights than the
//! daemon, a page of a program of another user is nobody's too.
//!
//! Such a request comes after every hook that the spool holds, a read as well (`listen.rs`, The serving), so a
//! session whose start waits there counts as one that is not known. So does one that waits for its folder (`waits.rs`).
//!
//! A name rests on what a refusal rests on, and these limits hold for it:
//!
//! - a process of a session that holds the credential of a page is taken for the browser on another machine,
//!   so for the person, where the system says of it what it says of the program that such a browser comes
//!   through: it sends as another user, or conceals its connection without hiding itself
//! - a Claude Code that the person runs without Hive's hooks makes what it starts nobody's, and
//!   on Windows so does another program whose file has its name, as the desktop application, for a browser that
//!   it started. The refusal says where to send the request instead
//! - a program of macOS itself, `curl`, `sh` and `zsh` among them, that a shell of a session put into the
//!   background before it ended is the person, while the harness runs and afterwards: macOS shows no
//!   environment of its own programs, and its first process stands above what a shell left
//! - on Linux a program that writes over the environment with which it was started, as Chromium does, is the
//!   person where a shell of a session put it into the background: what it shows then names no harness
//! - what Claude Code starts by itself, as a server of tools, has no variable that names it. Such a server is the
//!   person once its harness ended, and so is what it starts that leaves the tree
//! - what another harness than Claude Code starts, as Codex, OpenCode, pi or Gemini, is the person: Hive knows its
//!   program only once it has an adapter for it (`harness.rs`)
//! - a Claude Code that `node` runs is not told by its program on macOS and Windows. So its servers of tools, and on
//!   macOS the system's own programs in its shell, are the person also while it runs, where no hook named it
//! - a window that an agent opens in a terminal multiplexer whose server the person started, as in `tmux`, is the
//!   person's: the server starts what runs in it
//! - on Windows a harness that runs as another user, below a shell of the person, is not told by its program, so what
//!   it starts is the person where that shell shows its environment
//! - what comes through a service of the system is the person, whoever sent it there: a forwarder that runs as a
//!   service of Windows, or the ssh server, holds the connection itself
//! - a harness inside WSL without Hive's hooks that starts a program of Windows, as `hive.exe`, makes it the
//!   person's: it stands below `wsl.exe`, and the variables of the harness do not come with it
//! - what a session leaves running after its harness ended is nobody's by the variable that names the harness.
//!   Where the system gives the id of that harness to the harness of another session, a program that the
//!   leftover starts afterwards is the agent of that session, as the environment names the id alone
//! - a program that the session before `/clear` left running is of the same harness, so it is told as the
//!   agent of the next one
//! - a script of Git Bash below a harness that no hook named, itself below the harness of a session, is told as the
//!   agent of that session where the harness between them ends under the look
//! - what the person types in a session after `!`, or in a terminal that a session opened, comes from a
//!   process of that session, so it is its agent's
//! - a program that left the tree of its session on purpose is the person where its environment names no
//!   harness, and the agent of another session where it names the harness of that one
//! - a connection that processes of two sessions hold is that of the process with the lower id
//! - a hook that a program sends for a session can name the harness of another one. The start of a second
//!   session that names the harness of the first, and then the end of the first, make the programs of the
//!   first the agent of the second, and those of the second nobody's until its next hook. A refusal is not
//!   open to that, since the process that was named first still counts for it.
//!
//! The last three are tricks, and so is the first where a program conceals its connection: this check is no wall
//! (What it is, below). The rest stands beside every name that a route is told (`parts::Serve::asks_sender`).
//!
//! # How the socket knows
//!
//! The door tells by the route of a request whether it is for what only the person does or reads
//! (`Hub::for_the_person`), or is answered by who sent it (`Hub::asks_sender`), and the socket keeps
//! no list of paths beside it. So a route that the hub names is asked about over the socket, and no
//! other is.
//!
//! # A budget
//!
//! The command that sets a budget is the person's as well, with the setting steer and without it: an agent
//! never raises the cap that holds it. It is judged as an answer is. No session asks for a budget, so in the
//! place of the one that asked stands each live session that the budget holds or may hold
//! (`placing/setting.rs`), of which the watch has to know the process. No page sets a budget yet, so a
//! refusal names a way in a terminal alone.
//!
//! Whose work it holds is told by the live sessions, so it comes after every hook that the spool holds, as a launch
//! does, and the two kinds of session that do not count for a launch do not count for it: one that the file of the
//! home holds under a process that runs, and one that ended with the system ([`Persons::judged_as_a_start`]).
//!
//! The credential of a page is no way around the question, since a budget holds the agents in the first
//! place, and a session of which the watch knows no process can have made itself a page. So the command is
//! judged as with the token: it is refused as well where the system names no process that sent it, and while
//! the watch knows no process of a session that the budget holds or may hold. The refusal names each of
//! those sessions ([`budget_unheld`]). The contract says so of every such command
//! (`hive_api::contract::budgets`). A place that nothing in the log or in the files names holds no work, so
//! its budget is about no session, and the look at whose it is says itself that there is no such place, so that
//! nothing goes on for which nobody was looked for (`Hub::not_the_persons`).
//!
//! # The person is not locked out
//!
//! A process whose climb broke off and whose environment leads to no session (`Whose::Unplaced`) is
//! taken for the person's: a terminal or a browser whose starter ended is the ordinary case of it.
//! So is one of whose environment the system says nothing, but while a session with more rights than
//! the daemon runs. A failed read alone refuses nobody. Even then the person has two ways: a command
//! that is typed by itself in a terminal that was not opened as administrator, whose environment the
//! daemon reads, and the web UI, which `hive open` opens from there. A terminal that the person
//! opened as administrator is no such way: what started it has mostly ended, so the climb breaks off
//! there too, and the system refuses the daemon its environment, so nothing tells it from what that
//! session starts. Where a process that was not placed sent a command of the inbox that is taken, the
//! diagnostics of the daemon say so. And each refusal names a way that works from where the person
//! stands.
//!
//! # What it is
//!
//! A credential of a page is as old as the daemon at the most, which holds it in memory, and the
//! question stands before the way to one from the start of the daemon to its end, whatever the
//! setting steer says. So none was given before the question stood.
//!
//! This is a guard against an agent that answers in an ordinary way, and no wall between the
//! processes of one user. The page of the design names the ways past it (`docs/concepts/needs-you.md`,
//! Whose an answer is).

use std::path::Path;

use hive_api::contract::budgets::BudgetOf;
use hive_api::contract::error::{ErrorCode, Problem};
use hive_core::finding::ProposalId;
use hive_core::id::{AgentId, SessionId};
use hive_core::needs::NeedsYouId;
use hive_tui::page::words;

use crate::daemon::harness::Around;
use crate::daemon::holder::{Below, REFUSED_MAY_BE_ELSEWHERE, Told, Untold, Whose};
use crate::daemon::hub::over::Silents;

/// What of the files a confirmation is about. Whose it is is asked alike for each: every live session may have
/// written them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Confirms {
    /// The standing rules of the inbox.
    Rules,
    /// That a project moved or is gone (`defined/moves.rs`).
    Moves,
    /// That the person knows of the events that the log lost (`placing/accepted.rs`). No file says it. But any live
    /// session may have sent the yes, so it is asked for as a confirmation is.
    Losses,
}

impl Confirms {
    /// What the person confirms.
    fn what(self) -> &'static str {
        match self {
            Self::Rules => "the standing rules",
            Self::Moves => "where a project stands",
            Self::Losses => "what is lost of the log",
        }
    }

    /// How else than from that terminal it is confirmed, where there is another way.
    fn or_the_page(self) -> &'static str {
        match self {
            Self::Rules => ", or in the web UI, which hive open opens there",
            Self::Moves | Self::Losses => "",
        }
    }
}

/// What only the person does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Persons {
    /// A command on an item of the inbox.
    Item(NeedsYouId),
    /// A confirmation of what files say that a session can write.
    Confirms(Confirms),
    /// The turn of the setting steer, on or off (`steered.rs`).
    Steer {
        /// Whether it is turned on.
        on: bool,
    },
    /// A prompt into a session.
    Prompt(SessionId),
    /// Another command: on a session that Hive launches, or on a proposal.
    Command(Commanded),
    /// The making of a one-time code, the first step on the way to the credential of a page.
    Code,
    /// The use of one, the second step.
    Page,
    /// The reading of the conversation of a session.
    Conversation,
    /// The command that sets a budget, with its place, or `None` where its body does not read.
    Budget(Option<BudgetOf>),
}

impl Persons {
    /// Whether the system is asked whose the request is also where it carries the credential of a
    /// page, and not the token of `api.json` alone: the one place that says so.
    pub fn asked_of_a_page(self) -> bool {
        match self {
            // The two steps come before there is a credential.
            Self::Item(_)
            | Self::Confirms(_)
            | Self::Prompt(_)
            | Self::Command(_)
            | Self::Budget(_)
            | Self::Code
            | Self::Page => true,
            // The turn of steer takes no such credential at all.
            Self::Steer { .. } | Self::Conversation => false,
        }
    }

    /// Whether it is a command that starts a session, decides a proposal or changes the order of the accounts, which
    /// any live session may have sent,
    /// or one that sets a budget, which any of them may have sent whose work that budget holds. Each comes after
    /// every hook that the spool holds, and the two kinds of session that hold up no launch (the module doc)
    /// hold up none of them.
    pub fn judged_as_a_start(self) -> bool {
        match self {
            Self::Command(command) => {
                command.starts()
                    || matches!(
                        command,
                        Commanded::Decide(_) | Commanded::SkipAccount | Commanded::OrderAccounts
                    )
            }
            Self::Budget(_) => true,
            Self::Item(_)
            | Self::Confirms(_)
            | Self::Steer { .. }
            | Self::Prompt(_)
            | Self::Code
            | Self::Page
            | Self::Conversation => false,
        }
    }
}

/// A command on a session that Hive launches, beside its prompt, the decision of a proposal, or a command on the
/// order of the person's accounts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Commanded {
    /// The launch of a new one.
    Launch,
    /// The interrupt of the turn of this one.
    Interrupt(SessionId),
    /// The stop of this one.
    Stop(SessionId),
    /// The rotation of this agent, whose work goes on in its next session.
    Rotate(AgentId),
    /// The return to this one, which ended.
    Continue(SessionId),
    /// The decision of this proposal, by which Hive changes a file of the person.
    Decide(ProposalId),
    /// The skip of an account, or its end.
    SkipAccount,
    /// A new order of the accounts, which Hive writes into the accounts file.
    OrderAccounts,
}

impl Commanded {
    /// Whether it starts a session, to which it can give a prompt.
    pub fn starts(self) -> bool {
        match self {
            Self::Launch | Self::Rotate(_) | Self::Continue(_) => true,
            Self::Interrupt(_)
            | Self::Stop(_)
            | Self::Decide(_)
            | Self::SkipAccount
            | Self::OrderAccounts => false,
        }
    }

    /// The command as a thing.
    fn name(self) -> &'static str {
        match self {
            Self::Launch => "launch",
            Self::Interrupt(_) => "interrupt",
            Self::Stop(_) => "stop",
            Self::Rotate(_) => "rotation",
            Self::Continue(_) => "return to a session",
            Self::Decide(_) => "decision",
            Self::SkipAccount => "skip of an account",
            Self::OrderAccounts => "new order of the accounts",
        }
    }

    /// What the person does by it.
    fn does(self) -> &'static str {
        match self {
            Self::Launch => "launches a session",
            Self::Interrupt(_) => "interrupts a session",
            Self::Stop(_) => "stops a session",
            Self::Rotate(_) => "rotates an agent",
            Self::Continue(_) => "goes on with a session that ended",
            Self::Decide(_) => "decides a proposal",
            Self::SkipAccount => "leaves an account out or takes that back",
            Self::OrderAccounts => "changes the order of their accounts",
        }
    }

    /// How the person sends it once more.
    fn again(self) -> &'static str {
        match self {
            Self::Launch => "launch again",
            Self::Rotate(_) => "rotate again",
            Self::Interrupt(_)
            | Self::Stop(_)
            | Self::Continue(_)
            | Self::Decide(_)
            | Self::SkipAccount
            | Self::OrderAccounts => "send it again",
        }
    }

    /// Where the person sends it instead: one that starts a session from a terminal alone, since with the
    /// credential of a page it is judged as from there.
    fn instead(self) -> &'static str {
        match self {
            Self::Launch | Self::Rotate(_) | Self::Continue(_) => {
                "Send it in a terminal that no session started"
            }
            Self::Interrupt(_)
            | Self::Stop(_)
            | Self::Decide(_)
            | Self::SkipAccount
            | Self::OrderAccounts => {
                "Send it in a terminal that no session started, or in the web UI, which hive open opens there"
            }
        }
    }
}

/// Why a request for what only the person does is not taken as the person's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotThePersons {
    /// It comes from the processes of this session, whose harness runs as the process of this id.
    OfASession(SessionId, u32),
    /// It asks for a page, and comes from the processes of such a session.
    PageOfASession(SessionId, u32),
    /// It asks for a conversation, and comes from the processes of such a session.
    ConversationOfASession(SessionId, u32),
    /// It asks for a conversation, and may come from the processes of a session whose harness runs as
    /// the process of this id with more rights than the daemon.
    ConversationMayBeOfASession(SessionId, u32),
    /// This was sent by a program that does not say what started it, and neither does the system
    /// (`Untold::Bare`).
    Bare(Persons),
    /// The system names no process that sent it.
    Untold,
    /// The watch knows no process of this live session, which asked the item.
    AskerUnheld(SessionId),
    /// It may come from the processes of this session, whose harness runs as the process of this id
    /// with more rights than the daemon: the system does not place it, and refuses the daemon its
    /// environment as it does that of the harness.
    MayBeOfASession(SessionId, u32),
    /// It asks for a page, and may come from the processes of such a session.
    PageMayBeOfASession(SessionId, u32),
    /// It asks for a page, and the system names no process that sent it, or one that ended, for this reason: it
    /// may be a program of a session that left the connection to a child.
    PageUntold(Untold),
    /// It asks for a conversation, and the system names no process that sent it, as for a page.
    ConversationUntold(Untold),
    /// It is a confirmation, and comes from the processes of this session, as an answer does.
    ConfirmsOfASession(Confirms, SessionId, u32),
    /// It is a confirmation, and the system names no process that sent it.
    ConfirmsUntold(Confirms),
    /// It is a confirmation, and the watch knows no process of this live session, which may have sent
    /// it.
    ConfirmsUnheld(Confirms, SessionId),
    /// It is a confirmation, and may come from the processes of a session whose harness runs as the
    /// process of this id with more rights than the daemon.
    ConfirmsMayBeOfASession(Confirms, SessionId, u32),
    /// It turns the setting steer, and comes from the processes of this session.
    SteerOfASession(SessionId, u32),
    /// It turns the setting steer, and the system names no process that sent it.
    SteerUntold,
    /// It turns the setting steer on, and the watch knows no process of this live session, which may
    /// have sent it.
    SteerUnheld(SessionId),
    /// It turns the setting steer, and may come from the processes of a session whose harness runs as
    /// the process of this id with more rights than the daemon.
    SteerMayBeOfASession(SessionId, u32),
    /// It is a prompt, and comes from the processes of this session, as an answer does.
    PromptOfASession(SessionId, u32),
    /// It is a prompt, and the system names no process that sent it.
    PromptUntold,
    /// It is a prompt, and the watch knows no process of this live session, to which it goes.
    PromptedUnheld(SessionId),
    /// It is a prompt, and may come from the processes of a session whose harness runs as the process
    /// of this id with more rights than the daemon.
    PromptMayBeOfASession(SessionId, u32),
    /// It is this command on a session, and comes from the processes of this session, as an answer
    /// does.
    CommandOfASession(Commanded, SessionId, u32),
    /// It is this command on a session, and the system names no process that sent it.
    CommandUntold(Commanded),
    /// It is this command, which starts a session, and the watch knows no process of this live session,
    /// which may have sent it.
    StartUnheld(Commanded, SessionId),
    /// It is the decision of a proposal, and the watch knows no process of this live session, which may
    /// have sent it.
    DecisionUnheld(SessionId),
    /// It is this command on the order of the accounts, and the watch knows no process of this live session,
    /// which may have sent it.
    OrderUnheld(Commanded, SessionId),
    /// It is this command on a session, and may come from the processes of a session whose harness
    /// runs as the process of this id with more rights than the daemon.
    CommandMayBeOfASession(Commanded, SessionId, u32),
    /// It sets a budget, and comes from the processes of this session, as an answer does.
    BudgetOfASession(SessionId, u32),
    /// It sets a budget, and the system names no process that sent it.
    BudgetUntold,
    /// It sets a budget, and the watch knows no process of this live session, whose work that budget
    /// holds or may hold.
    HeldUnheld(SessionId),
    /// It sets a budget, and may come from the processes of a session whose harness runs as the process
    /// of this id with more rights than the daemon.
    BudgetMayBeOfASession(SessionId, u32),
    /// It is this and carries the credential of a page, and the system names no process that sent it, for this
    /// reason.
    UntoldByAPage(Persons, Untold),
}

/// What `asked` is, as a thing that is sent.
fn sent(asked: Persons) -> &'static str {
    match asked {
        Persons::Item(_) => "answer",
        Persons::Confirms(_) => "confirmation",
        Persons::Steer { .. } => "turn of steer",
        Persons::Prompt(_) => "prompt",
        Persons::Command(command) => command.name(),
        Persons::Budget(_) => "command that sets a budget",
        Persons::Code | Persons::Page | Persons::Conversation => "request",
    }
}

/// What helps where the terminal is refused as well, which sends the person to the web UI while the watch knows
/// no process of a session ([`NotThePersons::AskerUnheld`] and its like), or nothing where no command is
/// refused for that.
fn where_the_terminal_is_refused(asked: Persons) -> &'static str {
    match asked {
        Persons::Item(_)
        | Persons::Confirms(_)
        | Persons::Prompt(_)
        | Persons::Command(
            Commanded::Decide(_) | Commanded::SkipAccount | Commanded::OrderAccounts,
        ) => {
            " Where the terminal is refused too, since Hive does not know the process of a session yet, use that session once and send it again."
        }
        Persons::Steer { .. }
        | Persons::Command(_)
        | Persons::Budget(_)
        | Persons::Code
        | Persons::Page
        | Persons::Conversation => "",
    }
}

/// Whether the person may stand behind a request with the credential of a page though the system names no
/// process that sent it, for the reason `why`: a program of another user holds the connection, or one that
/// hides and of whose kind none stands below a session, as a browser on another machine comes through a
/// proxy or the `sshd` of a tunnel (the module doc, With the credential of a page).
pub fn may_come_from_elsewhere(why: Untold) -> bool {
    match why {
        Untold::AnotherUsers | Untold::Hidden => true,
        Untold::Gone
        | Untold::Ended
        | Untold::Bare
        | Untold::Refused
        | Untold::Unanswered
        | Untold::HiddenBelow(..) => false,
    }
}

/// Whether a program of a session may have made a connection and left it to a child, where the system names no
/// process that holds it, for the reason `why`: the program ended, says no more than that it runs, or hides below a session. A question
/// that failed says no more than that, and neither does one that the system refused where it would tell of a
/// browser on another machine ([`REFUSED_MAY_BE_ELSEWHERE`]).
pub fn may_be_left_behind(why: Untold) -> bool {
    match why {
        Untold::Gone
        | Untold::Ended
        | Untold::Bare
        | Untold::Unanswered
        | Untold::HiddenBelow(..) => true,
        Untold::Refused => !REFUSED_MAY_BE_ELSEWHERE,
        Untold::AnotherUsers | Untold::Hidden => false,
    }
}

/// The refusal of `asked` from a program of Git Bash's own ([`NotThePersons::Bare`]). The command `hive` is
/// none, so it says what started it from the same terminal.
fn bare(asked: Persons) -> Problem {
    const OPENS: &str = "which hive open opens";
    let terminal = "with the command hive in a terminal that no session started";
    let (sent, instead) = match asked {
        Persons::Item(_) => (
            "answer",
            format!("Answer it {terminal}, or in the web UI, {OPENS} there"),
        ),
        Persons::Confirms(Confirms::Rules) => (
            "confirmation",
            format!("Confirm the rules {terminal}, or in the web UI, {OPENS} there"),
        ),
        Persons::Confirms(Confirms::Moves | Confirms::Losses) => {
            ("confirmation", format!("Confirm it {terminal}"))
        }
        Persons::Steer { .. } => ("turn of steer", format!("Send it {terminal}")),
        Persons::Prompt(_) => (
            "prompt",
            format!("Send it {terminal}, or in the web UI, {OPENS} there"),
        ),
        Persons::Command(command) if command.starts() => {
            (command.name(), format!("Send it {terminal}"))
        }
        Persons::Command(command) => (
            command.name(),
            format!("Send it {terminal}, or in the web UI, {OPENS} there"),
        ),
        // The command hive sets none yet.
        Persons::Budget(_) => (
            "command that sets a budget",
            "Send it in a terminal that no session started, with a program that is none of these, as curl"
                .to_owned(),
        ),
        Persons::Code | Persons::Page => (
            "request for a page",
            "Run hive open in a terminal that no session started".to_owned(),
        ),
        Persons::Conversation => (
            "request for what only the person reads",
            format!("Read it {terminal}, or in the web UI, {OPENS} there"),
        ),
    };
    // No page turns steer or sets a budget, so a browser sends no such command.
    let tunnel = match asked {
        Persons::Steer { .. } | Persons::Budget(_) => "",
        _ => {
            " For a browser at the other end of a tunnel, open the tunnel with the ssh of Windows and not with that of Git Bash."
        }
    };
    let code = match asked {
        Persons::Item(_)
        | Persons::Confirms(_)
        | Persons::Steer { .. }
        | Persons::Prompt(_)
        | Persons::Command(_)
        | Persons::Budget(_) => ErrorCode::CommandRefused,
        Persons::Code | Persons::Page | Persons::Conversation => ErrorCode::OriginRefused,
    };
    Problem::new(
        code,
        format!(
            "Neither Windows nor the program that sent the {sent} says what started it, as with every script of Git Bash, its ssh and every program of Cygwin, so it may be a session's. {instead}.{tunnel}"
        ),
    )
}

impl NotThePersons {
    /// The refusal: its error, and the sentence that says why and what the person does instead.
    pub fn refuses(self) -> Problem {
        let (code, says) = match self {
            Self::PageOfASession(session, process) => (
                ErrorCode::OriginRefused,
                format!(
                    "The request for a page comes from a process of a session, and a page answers for the person: it belongs to the process {process}, which runs the session {session}. Run hive open in a terminal that no session started, with a browser that no session started, to which you can give the address that hive open --print prints, or end that session."
                ),
            ),
            Self::PageUntold(Untold::HiddenBelow(session, process)) => (
                ErrorCode::OriginRefused,
                format!(
                    "The program that asks for a page does not show its connections, and a page answers for the person. A program of that kind runs below the process {process}, which runs the session {session}, so the request may be that session's. Work with hive tui in a terminal that ssh opens on the machine of the daemon and that no session started, or end that session."
                ),
            ),
            Self::PageUntold(_) => (
                ErrorCode::OriginRefused,
                "The system does not say which program asks for a page, or that program ended, and a page answers for the person, so it may be a session's. Run hive open again, by itself in a terminal that no session started. Where that is refused too, give the address that hive open --print prints to a browser on the machine of the daemon, or work with hive tui in a terminal there that no session started, as ssh opens one from another machine.".to_owned(),
            ),
            Self::ConversationUntold(Untold::HiddenBelow(session, process)) => (
                ErrorCode::OriginRefused,
                format!(
                    "Only the person reads a conversation, the events of the log and the items of the inbox, and the program that asks does not show its connections. A program of that kind runs below the process {process}, which runs the session {session}, so the request may be that session's. Run the command in a terminal that ssh opens on the machine of the daemon and that no session started, or end that session."
                ),
            ),
            Self::ConversationUntold(_) => (
                ErrorCode::OriginRefused,
                "Only the person reads a conversation, the events of the log and the items of the inbox, and the system does not say which program asks, or that program ended, so it may be a session's. Run the command again, by itself in a terminal that no session started, or read it in the web UI, which hive open opens there.".to_owned(),
            ),
            Self::ConversationOfASession(session, process) => (
                ErrorCode::OriginRefused,
                format!(
                    "Only the person reads a conversation, the events of the log and the items of the inbox, and this request comes from a process of a session: it belongs to the process {process}, which runs the session {session}. If you typed the command in the shell of that session yourself, run it in a terminal that no session started, or read it in the web UI, which hive open opens there."
                ),
            ),
            Self::ConversationMayBeOfASession(session, process) => (
                ErrorCode::OriginRefused,
                format!(
                    "Only the person reads a conversation, the events of the log and the items of the inbox, and the system does not say what started the program that asks. It may be the session {session}, which runs as the process {process} with more rights than the daemon. Type the same command by itself in a terminal that no session started and that was not opened as administrator, with no other program around it, or read it in the web UI, which hive open opens there, or end that session."
                ),
            ),
            Self::OfASession(session, process) => (
                ErrorCode::CommandRefused,
                format!(
                    "The answer comes from a process of a session, and only the person answers an item: it belongs to the process {process}, which runs the session {session}. Answer it in a terminal that no session started, or in the web UI, which hive open opens there, or end that session."
                ),
            ),
            Self::Bare(asked) => return bare(asked),
            Self::Untold => (
                ErrorCode::CommandRefused,
                "The system names no process that sent the answer, so it may be a session's: answer it in the web UI, which hive open opens.".to_owned(),
            ),
            Self::AskerUnheld(session) => (
                ErrorCode::CommandRefused,
                format!(
                    "The daemon does not know which process runs the session {session}, which asked, so the answer may be its own: answer it in the web UI, which hive open opens. Where you start that session again, the daemon takes your answers to what it asks from then on here, where the harness names its process."
                ),
            ),
            Self::MayBeOfASession(session, process) => (
                ErrorCode::CommandRefused,
                format!(
                    "The system does not say what started the program that sent the answer. It may be the session {session}, which runs as the process {process} with more rights than the daemon. Type the same command by itself in a terminal that no session started and that was not opened as administrator, with no other program around it, or answer it in the web UI, which hive open opens there."
                ),
            ),
            Self::PageMayBeOfASession(session, process) => (
                ErrorCode::OriginRefused,
                format!(
                    "The system does not say what started the program that asks for a page, and a page answers for the person. It may be the session {session}, which runs as the process {process} with more rights than the daemon. Type hive open by itself in a terminal that no session started and that was not opened as administrator, with no other program around it, or give the address that hive open --print prints there to a browser that is open already, or end that session."
                ),
            ),
            Self::ConfirmsOfASession(of, session, process) => (
                ErrorCode::CommandRefused,
                format!(
                    "The confirmation comes from a process of a session, and only the person confirms {}: it belongs to the process {process}, which runs the session {session}. Confirm it in a terminal that no session started{}, or end that session.",
                    of.what(),
                    of.or_the_page()
                ),
            ),
            Self::ConfirmsUntold(of) => (
                ErrorCode::CommandRefused,
                match of {
                    Confirms::Rules => "The system names no process that sent the confirmation, so it may be a session's: confirm the rules in the web UI, which hive open opens.",
                    Confirms::Moves | Confirms::Losses => "The system names no process that sent the confirmation, so it may be a session's: confirm it once no session runs.",
                }
                .to_owned(),
            ),
            Self::ConfirmsUnheld(of, session) => (
                ErrorCode::CommandRefused,
                format!(
                    "The daemon does not know which process runs the session {session}, so the confirmation of {} may be its own: {}.",
                    of.what(),
                    match of {
                        Confirms::Rules => "confirm them in the web UI, which hive open opens",
                        Confirms::Moves | Confirms::Losses => "use that session once or end it, and confirm it then",
                    }
                ),
            ),
            Self::ConfirmsMayBeOfASession(of, session, process) => (
                ErrorCode::CommandRefused,
                format!(
                    "The system does not say what started the program that sent the confirmation. It may be the session {session}, which runs as the process {process} with more rights than the daemon. Type the same command by itself in a terminal that no session started and that was not opened as administrator, with no other program around it{}.",
                    of.or_the_page()
                ),
            ),
            Self::SteerOfASession(session, process) => (
                ErrorCode::CommandRefused,
                format!(
                    "This comes from a process of a session, and only the person turns steer: it belongs to the process {process}, which runs the session {session}. Type it in a terminal that no session started, or end that session."
                ),
            ),
            Self::SteerUntold => (
                ErrorCode::CommandRefused,
                "The system names no process that sent this, so it may be a session's, and only the person turns steer. Type it by itself in a terminal that no session started.".to_owned(),
            ),
            Self::SteerUnheld(session) => return steer_unheld(&[session], Learns::ByUse),
            Self::SteerMayBeOfASession(session, process) => (
                ErrorCode::CommandRefused,
                format!(
                    "The system does not say what started the program that sent this, and only the person turns steer. It may be the session {session}, which runs as the process {process} with more rights than the daemon. Type it by itself in a terminal that no session started, with no other program around it, or end that session."
                ),
            ),
            Self::PromptOfASession(session, process) => (
                ErrorCode::CommandRefused,
                format!(
                    "The prompt comes from a process of a session, and only the person prompts a session: it belongs to the process {process}, which runs the session {session}. Send it in a terminal that no session started, or in the web UI, which hive open opens there, or end that session."
                ),
            ),
            Self::PromptUntold => (
                ErrorCode::CommandRefused,
                "The system names no process that sent the prompt, so it may be a session's: send it in the web UI, which hive open opens.".to_owned(),
            ),
            Self::PromptedUnheld(session) => (
                ErrorCode::CommandRefused,
                format!(
                    "The daemon does not know which process runs the session {session}, to which the prompt goes, so the prompt may be its own: send it in the web UI, which hive open opens, or start that session again, after which the daemon takes your prompt here where the harness names its process."
                ),
            ),
            Self::PromptMayBeOfASession(session, process) => (
                ErrorCode::CommandRefused,
                format!(
                    "The system does not say what started the program that sent the prompt. It may be the session {session}, which runs as the process {process} with more rights than the daemon. Type the same command by itself in a terminal that no session started and that was not opened as administrator, with no other program around it, or send it in the web UI, which hive open opens there."
                ),
            ),
            Self::CommandOfASession(command, session, process) => (
                ErrorCode::CommandRefused,
                format!(
                    "The {} comes from a process of a session, and only the person {}: it belongs to the process {process}, which runs the session {session}. {}, or end that session.",
                    command.name(),
                    command.does(),
                    command.instead()
                ),
            ),
            Self::CommandUntold(command) if command.starts() => (
                ErrorCode::CommandRefused,
                format!(
                    "The system names no process that sent the {}, so it may be a session's: send it in a terminal that no session started, on the node of the daemon, and where that is refused too, in one that ssh opens there.",
                    command.name()
                ),
            ),
            Self::CommandUntold(command) => (
                ErrorCode::CommandRefused,
                format!(
                    "The system names no process that sent the {}, so it may be a session's: send it in the web UI, which hive open opens.",
                    command.name()
                ),
            ),
            Self::StartUnheld(command, session) => {
                return start_unheld(command, &[session], Learns::ByUse);
            }
            Self::DecisionUnheld(session) => return decision_unheld(&[session], Learns::ByUse),
            Self::OrderUnheld(command, session) => {
                return order_unheld(command, &[session], Learns::ByUse);
            }
            Self::UntoldByAPage(asked, why) => {
                let (sent, too) = (sent(asked), where_the_terminal_is_refused(asked));
                let says = match why {
                    Untold::HiddenBelow(session, process) => format!(
                        "The program that sent the {sent} does not show its connections, and a program of that kind runs below the process {process}, which runs the session {session}. So the {sent} may be that session's: send it from a terminal that ssh opens on the machine of the daemon and that no session started, as with hive tui, or end that session."
                    ),
                    Untold::Refused => format!(
                        "The system does not say which program sent the {sent}, so it may be a session's. Send it from a browser on the machine of the daemon, or from a terminal there that no session started, which ssh opens from another machine too.{too}"
                    ),
                    Untold::Ended => format!(
                        "The program that sent the {sent} ended before Hive saw what started it, so it was not taken. Send it again. Where that is refused again, send it from a terminal on the machine of the daemon that no session started.{too}"
                    ),
                    _ => format!(
                        "The connection of the {sent} was closed before Hive saw which program sent it, or the system did not say, so it was not taken. Send it again. Where that is refused again, send it from a terminal on the machine of the daemon that no session started, which ssh opens from another machine too.{too}"
                    ),
                };
                (ErrorCode::CommandRefused, says)
            }
            Self::CommandMayBeOfASession(command, session, process) => (
                ErrorCode::CommandRefused,
                format!(
                    "The system does not say what started the program that sent the {}. It may be the session {session}, which runs as the process {process} with more rights than the daemon. Type the same command by itself in a terminal that no session started and that was not opened as administrator, with no other program around it, or end that session.",
                    command.name()
                ),
            ),
            Self::BudgetOfASession(session, process) => (
                ErrorCode::CommandRefused,
                format!(
                    "The command that sets a budget comes from a process of a session, and only the person sets one: it belongs to the process {process}, which runs the session {session}. Send it in a terminal that no session started, or end that session."
                ),
            ),
            Self::BudgetUntold => (
                ErrorCode::CommandRefused,
                "The system names no process that sent the command that sets a budget, so it may be a session's: send it in a terminal that no session started, on the node of the daemon, and where that is refused too, in one that ssh opens there.".to_owned(),
            ),
            Self::HeldUnheld(session) => return budget_unheld(&[session], Learns::ByUse),
            Self::BudgetMayBeOfASession(session, process) => (
                ErrorCode::CommandRefused,
                format!(
                    "The system does not say what started the program that sent the command that sets a budget. It may be the session {session}, which runs as the process {process} with more rights than the daemon. Type the same command by itself in a terminal that no session started and that was not opened as administrator, with no other program around it, or end that session."
                ),
            ),
        };
        Problem::new(code, says)
    }
}

/// How a session of which the watch knows no process comes to be known.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Learns {
    /// The daemon did not take in since its start what the harness keeps of its live processes, and does so on
    /// a tick of the ends soon (`watch.rs`, The records).
    Soon,
    /// By its next hook, and by nothing else: what the harness keeps was taken in, or tells nothing on this
    /// system, or no importer reads it.
    ByUse,
}

/// What a refusal says of `sessions` of which the watch knows no process, and which come to be known as
/// `learns` says: which they are, what `hive sessions` shows by its id, and what helps, after which the person
/// does `again` what was refused. It names every one of them, so that the person does what is to be done in one
/// round, and says what helps in each case: use makes a session known that nobody used since the daemon started. It does not
/// where a start of the session named no harness (`watch.rs`, A start that names no harness), or where the
/// harness runs as a program that is none to Hive, and there the end of the session does. One whose harness is
/// gone has nobody to use it or to end it, and goes as a quiet one, or once it is taken up again.
fn unheld(sessions: &[SessionId], learns: Learns, again: &str) -> (String, &'static str, String) {
    let named: Vec<String> = sessions.iter().map(ToString::to_string).collect();
    let (which, shown) = if let [one] = named.as_slice() {
        (format!("the session {one}"), "it")
    } else {
        (
            format!("{} sessions, {}", named.len(), named.join(", ")),
            "each",
        )
    };
    let helps = match learns {
        Learns::Soon => format!(
            "It started a short time ago and still learns which sessions run: as a rule it knows within two minutes, so {again} then."
        ),
        Learns::ByUse => format!(
            "One that Hive is just launching is known as soon as it runs. Every other session makes itself known by its next hook: use it once, and then {again}. End one that is still named after that: it went on while the daemon was down, or it runs as a program that Hive does not know. One that is open nowhere any more goes by itself an hour after its last event. Where Hive reads no transcript of it, it goes a day after that event, and after a start of the daemon not within its first hour. While a file stays in the spool that Hive could not take, it still stands for a day after a start. It goes at once where you take it up again, or where you say that it is over: hive steer over lists the sessions of which you can say it."
        ),
    };
    (which, shown, helps)
}

/// What a refusal says beside its words of the sessions in the way of which the person can say that they are over
/// (`hub/over.rs`): the folder of each, by which they know it, how long it is silent, and the command that says it. Nothing
/// where there is none.
pub fn who_is_silent(silents: &Silents) -> String {
    let each = silents.sessions.iter().map(|one| {
        let folder = one.folder.as_deref().unwrap_or("a folder that is not known");
        format!(
            " The session {0} in {folder} is silent for {1}: where it is over, say so in a terminal with hive steer over {0}.",
            one.session,
            words::since(one.last, silents.now)
        )
    });
    each.collect()
}

/// A session in the way that Hive launched and of which it knows nothing that runs (`hub/over.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LetGo {
    /// The session.
    pub session: SessionId,
    /// Whether it goes by itself.
    pub goes: Goes,
}

/// Whether such a session goes by itself, as the others do (`hub/let_go.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Goes {
    /// It does: its home shows that Hive let it go.
    ByItself,
    /// Not before the next start of the daemon, which ends it: its files say that nothing of it runs, and the part of the
    /// launches holds it in its memory until then.
    AtTheNextStart,
    /// It does not: its home does not show that nothing of it runs.
    Never,
}

/// What a refusal says before its words of the `sessions` in the way that Hive launched and of which it knows nothing that runs: the person
/// cannot say of one that it is over, whether it goes by itself, and what ends it all the same. Nothing where there is none. Whether the log
/// shows of one that it went on after an end is not asked for the words, which say what follows then.
pub fn who_was_launched(sessions: &[LetGo]) -> String {
    let each = sessions.iter().map(|LetGo { session, goes }| {
        let holds = match goes {
            Goes::AtTheNextStart => "still holds it in its memory",
            Goes::ByItself | Goes::Never => "holds it no more",
        };
        let goes = match goes {
            Goes::ByItself => "It goes by itself, whatever is said of others below, a day after its last event at the earliest, and after a start of the daemon not within its first hour. It does not where the log says that it ended and went on, or may have. To end it then, or sooner, end it where it is open, or",
            Goes::AtTheNextStart => "It does not go by itself while the daemon runs, whatever is said of others below. The next start of the daemon ends it: hive daemon restart. Where it is open nowhere, you can also",
            Goes::Never => "It does not go by itself, whatever is said of others below, since Hive cannot tell from its home that nothing of it runs. Where it is open nowhere,",
        };
        format!(
            "The session {session} is in the way. Hive launched it and {holds}, and nobody can say of it that it is over. {goes} take it up once more and end it, so that its harness says the end. "
        )
    });
    each.collect()
}

/// What a refusal says beside its words of the sessions in the way that wait for their folder (`waits.rs`): the folder of each, by
/// which the person knows it, as the log names it, and the file of each of which nothing reads. Nothing where none waits. A folder is
/// `None` where nobody can say now whether its name holds a value of the vault.
pub fn who_waits(folders: &[(SessionId, Option<String>)], files: &[(SessionId, &Path)]) -> String {
    let folders = folders.iter().map(|(session, folder)| {
        let folder = folder.as_ref();
        let folder = folder.map_or_else(|| "a folder".to_owned(), |folder| format!("{folder},"));
        format!(
            " The session {session} started in {folder} which gives no answer now, so no list shows it before that folder answers."
        )
    });
    let files = files.iter().map(|(session, file)| {
        format!(
            " What Hive keeps of the session {session} does not read now, so it counts as one that runs until this file reads: {}.",
            file.display()
        )
    });
    folders.chain(files).collect()
}

/// The refusal of `command`, which starts a session, while the watch knows no process of any of `sessions`,
/// which come to be known as `learns` says.
pub fn start_unheld(command: Commanded, sessions: &[SessionId], learns: Learns) -> Problem {
    let what = format!("the {}", command.name());
    let more =
        " Where you sent it before, look at the sessions first: what it starts may run already.";
    unheld_in_the_way(sessions, learns, (&what, command.again(), more))
}

/// The words of [`start_unheld`] for a request that is called `what`, and that whoever sent it sends once
/// more as `again` says, with `more` at their end.
fn unheld_in_the_way(
    sessions: &[SessionId],
    learns: Learns,
    (what, again, more): (&str, &str, &str),
) -> Problem {
    let (which, shown, helps) = unheld(sessions, learns, again);
    Problem::new(
        ErrorCode::CommandRefused,
        format!(
            "The daemon does not know which process runs {which}, so {what} may come from there. hive sessions shows {shown} by the last characters of its id. {helps}{more}"
        ),
    )
}

/// The refusal of a command that sets a budget, while the watch knows no process of any of `sessions`, whose work
/// that budget holds or may hold, and which come to be known as `learns` says.
pub fn budget_unheld(sessions: &[SessionId], learns: Learns) -> Problem {
    let (which, shown, helps) = unheld(sessions, learns, "send it again");
    Problem::new(
        ErrorCode::CommandRefused,
        format!(
            "The daemon does not know which process runs {which}, whose work that budget holds or may hold, so the command may come from there. hive sessions shows {shown} by the last characters of its id. {helps}"
        ),
    )
}

/// The refusal of the decision of a proposal, while the watch knows no process of any of `sessions`, the live
/// sessions that are in the way and come to be known as `learns` says.
pub fn decision_unheld(sessions: &[SessionId], learns: Learns) -> Problem {
    let (which, shown, helps) = unheld(sessions, learns, "send it again");
    Problem::new(
        ErrorCode::CommandRefused,
        format!(
            "Only the person decides a proposal, and the daemon does not know which process runs {which}, so the decision may come from there: decide it in the web UI, which hive open opens. Or have the daemon know the process first: hive sessions shows {shown} by the last characters of its id. {helps}"
        ),
    )
}

/// The refusal of `command`, which changes the order of the accounts, while the watch knows no process of any of
/// `sessions`, the live sessions that are in the way and come to be known as `learns` says.
pub fn order_unheld(command: Commanded, sessions: &[SessionId], learns: Learns) -> Problem {
    let (which, shown, helps) = unheld(sessions, learns, command.again());
    let (does, name) = (command.does(), command.name());
    Problem::new(
        ErrorCode::CommandRefused,
        format!(
            "Only the person {does}, and the daemon does not know which process runs {which}, so the {name} may come from there: send it in the web UI, which hive open opens. Or have the daemon know the process first: hive sessions shows {shown} by the last characters of its id. {helps}"
        ),
    )
}

/// The refusal of a turn on of steer while the watch knows no process of any of `sessions`, the live
/// sessions that are in the way and come to be known as `learns` says. One whose process is gone stands among
/// them until the ticks end it, since it may go on in a process that no hook named yet (`Watched::knows`).
pub fn steer_unheld(sessions: &[SessionId], learns: Learns) -> Problem {
    let (which, shown, helps) = unheld(sessions, learns, "turn steer on again");
    Problem::new(
        ErrorCode::CommandRefused,
        format!(
            "Only the person turns steer on, and the daemon does not know which process runs {which}, so this may come from there. hive sessions shows {shown} by the last characters of its id. {helps} One that Hive knew and whose window was closed goes within about two minutes."
        ),
    )
}

/// The refusal of a yes to lost events while the watch knows no process of any of `sessions`, the live sessions that are
/// in the way and come to be known as `learns` says.
pub fn losses_unheld(sessions: &[SessionId], learns: Learns) -> Problem {
    let (which, shown, helps) = unheld(sessions, learns, "accept them again");
    Problem::new(
        ErrorCode::CommandRefused,
        format!(
            "Only the person accepts what is lost of the log, and the daemon does not know which process runs {which}, so this may come from there. hive sessions shows {shown} by the last characters of its id. {helps}"
        ),
    )
}

/// The refusal of an answer to a question about a text that `sanitizer.toml` allows, while the watch knows no process of
/// any of `sessions`, the live sessions that are in the way and come to be known as `learns` says.
pub fn allowed_unheld(sessions: &[SessionId], learns: Learns) -> Problem {
    let (which, shown, helps) = unheld(sessions, learns, "answer again");
    Problem::new(
        ErrorCode::CommandRefused,
        format!(
            "Any session can have written the entry that the question is about, and the daemon does not know which process runs {which}, so the answer may come from there: answer it in the web UI, which hive open opens. Or have the daemon know the process first: hive sessions shows {shown} by the last characters of its id. {helps}"
        ),
    )
}

/// Why a request for `asked`, which only the person does, is not taken as the person's, or `None`
/// where it is: `whose` its connection is, the live session that asked the item that it is about, or
/// into which it is a prompt, or any one where it starts a session or confirms the standing rules, or any whose
/// work the budget holds or may hold that it sets, where the watch knows no process of that session, `unheld`, and a session whose harness runs with more
/// rights than the daemon, with the id of its process, where there is one, `closed`.
pub fn not_the_persons(
    whose: Whose,
    asked: Persons,
    unheld: Option<SessionId>,
    closed: Option<(SessionId, u32)>,
) -> Option<NotThePersons> {
    // What the system places nowhere and gives no environment of may be that session's, and so may a program of
    // another user, as which such a session runs on Linux.
    let closed = closed.filter(|_| {
        matches!(
            whose,
            Whose::Unplaced(_, Around::Empty | Around::Unread)
                | Whose::Untold(Untold::AnotherUsers)
        )
    });
    match (asked, whose) {
        (_, Whose::Untold(Untold::Bare)) => Some(NotThePersons::Bare(asked)),
        (Persons::Code | Persons::Page, Whose::Session(session, process)) => {
            Some(NotThePersons::PageOfASession(session, process))
        }
        (Persons::Code | Persons::Page, Whose::Untold(why)) if may_be_left_behind(why) => {
            Some(NotThePersons::PageUntold(why))
        }
        (Persons::Conversation, Whose::Untold(why)) if may_be_left_behind(why) => {
            Some(NotThePersons::ConversationUntold(why))
        }
        (Persons::Code | Persons::Page, _) => {
            closed.map(|(session, process)| NotThePersons::PageMayBeOfASession(session, process))
        }
        (Persons::Conversation, Whose::Session(session, process)) => {
            Some(NotThePersons::ConversationOfASession(session, process))
        }
        (Persons::Conversation, _) => closed
            .map(|(session, process)| NotThePersons::ConversationMayBeOfASession(session, process)),
        (Persons::Item(_), Whose::Session(session, process)) => {
            Some(NotThePersons::OfASession(session, process))
        }
        (Persons::Item(_), Whose::Untold(_)) => Some(NotThePersons::Untold),
        // The first leaves the person fewer ways, so it is said where both hold.
        (Persons::Item(_), Whose::NoSession | Whose::Unplaced(..)) => {
            (unheld.map(NotThePersons::AskerUnheld)).or_else(|| {
                closed.map(|(session, process)| NotThePersons::MayBeOfASession(session, process))
            })
        }
        (Persons::Confirms(of), Whose::Session(session, process)) => {
            Some(NotThePersons::ConfirmsOfASession(of, session, process))
        }
        (Persons::Confirms(of), Whose::Untold(_)) => Some(NotThePersons::ConfirmsUntold(of)),
        (Persons::Confirms(of), Whose::NoSession | Whose::Unplaced(..)) => unheld
            .map(|session| NotThePersons::ConfirmsUnheld(of, session))
            .or_else(|| {
                closed.map(|(session, process)| {
                    NotThePersons::ConfirmsMayBeOfASession(of, session, process)
                })
            }),
        (Persons::Steer { .. }, Whose::Session(session, process)) => {
            Some(NotThePersons::SteerOfASession(session, process))
        }
        (Persons::Steer { .. }, Whose::Untold(_)) => Some(NotThePersons::SteerUntold),
        (Persons::Steer { .. }, Whose::NoSession | Whose::Unplaced(..)) => (unheld
            .map(NotThePersons::SteerUnheld))
        .or_else(|| {
            closed.map(|(session, process)| NotThePersons::SteerMayBeOfASession(session, process))
        }),
        (Persons::Prompt(_), Whose::Session(session, process)) => {
            Some(NotThePersons::PromptOfASession(session, process))
        }
        (Persons::Prompt(_), Whose::Untold(_)) => Some(NotThePersons::PromptUntold),
        (Persons::Prompt(_), Whose::NoSession | Whose::Unplaced(..)) => (unheld
            .map(NotThePersons::PromptedUnheld))
        .or_else(|| {
            closed.map(|(session, process)| NotThePersons::PromptMayBeOfASession(session, process))
        }),
        (Persons::Budget(_), Whose::Session(session, process)) => {
            Some(NotThePersons::BudgetOfASession(session, process))
        }
        (Persons::Budget(_), Whose::Untold(_)) => Some(NotThePersons::BudgetUntold),
        (Persons::Budget(_), Whose::NoSession | Whose::Unplaced(..)) => (unheld
            .map(NotThePersons::HeldUnheld))
        .or_else(|| {
            closed.map(|(session, process)| NotThePersons::BudgetMayBeOfASession(session, process))
        }),
        (Persons::Command(command), Whose::Session(session, process)) => {
            Some(NotThePersons::CommandOfASession(command, session, process))
        }
        (Persons::Command(command), Whose::Untold(_)) => {
            Some(NotThePersons::CommandUntold(command))
        }
        (Persons::Command(command), Whose::NoSession | Whose::Unplaced(..)) => unheld
            .and_then(|session| match command {
                Commanded::Decide(_) => Some(NotThePersons::DecisionUnheld(session)),
                Commanded::SkipAccount | Commanded::OrderAccounts => {
                    Some(NotThePersons::OrderUnheld(command, session))
                }
                _ if command.starts() => Some(NotThePersons::StartUnheld(command, session)),
                _ => None,
            })
            .or_else(|| {
                closed.map(|(session, process)| {
                    NotThePersons::CommandMayBeOfASession(command, session, process)
                })
            }),
    }
}

/// Why a request for `asked` that carries the credential of a page is not taken as the person's, or `None`
/// where it is (the module doc, With the credential of a page): the one place that judges what comes with
/// that credential, for every request that asks whose it is.
pub fn not_the_persons_by_a_page(
    whose: Whose,
    asked: Persons,
    unheld: Option<SessionId>,
    closed: Option<(SessionId, u32)>,
) -> Option<NotThePersons> {
    match (asked, whose) {
        // What starts a session, and the two steps below, are judged alike whatever they carry.
        (Persons::Command(command), _) if command.starts() => {
            not_the_persons(whose, asked, unheld, closed)
        }
        // No page of the web UI sets one, and a session can have made itself this page.
        (Persons::Budget(_), _) => not_the_persons(whose, asked, unheld, closed),
        // A program that does not say what started it ran here, and is no browser on another machine.
        (Persons::Code | Persons::Page, _) | (_, Whose::Untold(Untold::Bare)) => {
            not_the_persons(whose, asked, unheld, closed)
        }
        (_, Whose::Untold(why)) if !may_come_from_elsewhere(why) => {
            Some(NotThePersons::UntoldByAPage(asked, why))
        }
        // A session with more rights than the daemon runs as another user on Linux, and so does all that it
        // starts: such a program is one that the system does not place and does not let be read.
        (_, Whose::Untold(Untold::AnotherUsers)) => {
            let unread = Whose::Unplaced(Untold::Refused, Around::Unread);
            not_the_persons(unread, asked, None, closed)
        }
        (_, Whose::Untold(_)) => None,
        // The page is the way that is left for a session of which the watch knows no process.
        _ => not_the_persons(whose, asked, None, closed),
    }
}

/// Who sent a request to a route whose answer depends on it (the module doc, Who sent it).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Sender {
    /// The person.
    Person,
    /// The agent of this session, the one live session that the harness runs whose process, or one below
    /// it, sent the request.
    Agent {
        /// The session.
        session: SessionId,
    },
    /// Nobody that the daemon can name, for this reason, whose refusal says what helps
    /// ([`Unsure::refuses`]).
    Unknown(Unsure),
}

/// What a request has to a route that does not ask who sent it, so that nothing is the person's by
/// accident.
pub static UNASKED: Sender = Sender::Unknown(Unsure::Unasked);

/// Why the daemon names nobody as the sender of a request.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Unsure {
    /// Its route does not ask, or it did not come over the socket.
    Unasked,
    /// It carries the credential of a page and comes from the processes of this session, whose harness
    /// runs as the process of this id.
    PageOfASession(SessionId, u32),
    /// It comes from the processes of a harness that does not run exactly one live session now.
    OfAProcess {
        /// The id of the process of the harness.
        process: u32,
        /// A session that the process was named for.
        named_for: SessionId,
        /// The live sessions that it runs, as far as the daemon was told: none, or more than one.
        runs: Vec<SessionId>,
    },
    /// The system names no process that sent it, or one that ended.
    Untold,
    /// It was sent by a program that does not say what started it, and neither does the system
    /// (`Untold::Bare`, `Below::Unshown`).
    Bare,
    /// A harness that runs as the process of this id started the program that sent it, and runs no session that
    /// is known.
    BelowAHarness(u32),
    /// A program that hides its connections sent it (`Untold::Hidden`), and one that hides stands below a harness
    /// that runs as the process of this id and runs no session that is known, or, with no id, nothing says of one
    /// what started it.
    Hides(Option<u32>),
    /// The watch knows no process of these live sessions, any of which may have sent it, and which come to
    /// be known so.
    Unheld(Vec<SessionId>, Learns),
    /// It may come from the processes of this session, whose harness runs as the process of this id with
    /// more rights than the daemon.
    MayBeOfASession(SessionId, u32),
}

impl Unsure {
    /// The refusal of what is done in the name of its sender: it names the session in the way, where one
    /// is, and what the person or the agent does instead.
    pub fn refuses(&self) -> Problem {
        let says = match self {
            Self::Unasked => "The daemon did not ask who sent this, so nothing is done.".to_owned(),
            Self::PageOfASession(session, process) => format!(
                "This comes from a page that a process of a session holds, so the daemon cannot tell whether the person or the agent sent it: it belongs to the process {process}, which runs the session {session}. If you are the person, run hive open in a terminal that no session started, with a browser that no session started, to which you can give the address that hive open --print prints, or end that session. An agent sends it with the hive command."
            ),
            Self::OfAProcess { process, named_for, runs } if runs.is_empty() => format!(
                "This comes from the process {process}, which was named for the session {named_for}, and the daemon does not know that it runs a live session now. The next hook of the session that runs there tells it: use that session once, and then send this again. If you are the person, send it then in a terminal that no session started, or in the web UI, which hive open opens there."
            ),
            Self::OfAProcess { process, runs, .. } => {
                let named: Vec<String> = runs.iter().map(ToString::to_string).collect();
                format!(
                    "This comes from the process {process}, which runs {} live sessions as far as the daemon was told, {}, so it cannot tell which of them sent it. End the harness that runs there, take up the session in which you go on, and then send this again. If you are the person, send it in a terminal that no session started, or in the web UI, which hive open opens there.",
                    named.len(),
                    named.join(", ")
                )
            }
            Self::Untold => "The system names no process that sent this, so it may be a session's: send it in the web UI, which hive open opens.".to_owned(),
            Self::Bare => "Neither the system nor the program that sent this says what started it, as with every script of Git Bash, its ssh, every program of Cygwin, what runs in a terminal that was opened as administrator, a program that ended at once, one that was only just being started, and one that was given no environment at all, so the daemon cannot tell whether the person or an agent sent it. Send it again. Where that is refused too, send it with the command hive, and if you are the person, in a terminal that no session started and that was not opened as administrator, or send it in the web UI, which hive open opens there. For a browser at the other end of a tunnel, open the tunnel with the ssh of Windows and not with that of Git Bash.".to_owned(),
            Self::BelowAHarness(process) => format!(
                "This comes from a program that a harness started, the process {process}, and the daemon knows no session that runs there, so it cannot tell whether the person or an agent sent it. If you are the person, send it in a terminal that no session started, or in the web UI, which hive open opens there, with a browser that no session started. A session makes itself known by its next hook, and its agent sends this again then."
            ),
            Self::Hides(harness) => {
                let below = harness.map_or_else(
                    || "the system does not say what started a program of that kind".to_owned(),
                    |process| format!("a program of that kind runs below a harness, the process {process}, of which the daemon knows no session"),
                );
                format!(
                    "The program that sent this does not show its connections, and {below}. So the daemon cannot tell whether the person or an agent sent it. If you are the person, send it from a terminal that ssh opens on the machine of the daemon and that no session started{}. An agent sends it with the hive command, once a hook of its session came.",
                    harness.map_or("", |_| ", or end that harness and send this again")
                )
            }
            Self::Unheld(sessions, learns) => {
                return unheld_in_the_way(sessions, *learns, ("this", "send it again", ""));
            }
            Self::MayBeOfASession(session, process) => format!(
                "The system does not say what started the program that sent this. It may be the session {session}, which runs as the process {process} with more rights than the daemon. Type the same command by itself in a terminal that no session started and that was not opened as administrator, with no other program around it, or send it in the web UI, which hive open opens there, or end that session."
            ),
        };
        Problem::new(ErrorCode::CommandRefused, says)
    }
}

/// The refusal of the word that a session is over, sent by `sender`, or `None` where the person sent it. No page says it, and
/// no session of which the watch knows no process is in its way (`hub/over.rs`).
pub fn over_refuses(sender: &Sender) -> Option<Problem> {
    let nobody = "the daemon cannot tell who sent this, since neither the system nor the program that sent it says what started it";
    let why = match sender {
        Sender::Person => return None,
        Sender::Agent { session } => {
            format!("this comes from the processes of the session {session}")
        }
        Sender::Unknown(
            Unsure::OfAProcess {
                process,
                named_for: session,
                ..
            }
            | Unsure::PageOfASession(session, process),
        ) => format!(
            "this comes from the process {process}, which was named for the session {session}"
        ),
        Sender::Unknown(Unsure::BelowAHarness(process) | Unsure::Hides(Some(process))) => format!(
            "this may come from a program that a harness started, the process {process}, of which Hive knows no session"
        ),
        Sender::Unknown(Unsure::MayBeOfASession(session, process)) => format!(
            "this may come from the session {session}, which runs as the process {process} with more rights than the daemon"
        ),
        Sender::Unknown(
            Unsure::Unasked
            | Unsure::Untold
            | Unsure::Bare
            | Unsure::Hides(None)
            | Unsure::Unheld(..),
        ) => nobody.to_owned(),
    };
    Some(Problem::new(
        ErrorCode::CommandRefused,
        format!(
            "Only the person says that a session is over, and {why}. If you are the person, type the command by itself in a terminal that no session started and that was not opened as administrator, with no script around it."
        ),
    ))
}

/// What the hub knows of the sessions, for the judgement of who sent a request ([`sender_of`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Sessions {
    /// The live sessions that the process of the harness that the climb met runs now, since the start of the
    /// daemon: one alone only where a hook named the process for it.
    pub runs: Vec<SessionId>,
    /// The live sessions of which the watch knows no process.
    pub unheld: Vec<SessionId>,
    /// How those come to be known.
    pub learns: Learns,
    /// A session whose harness runs with more rights than the daemon, with the id of its process.
    pub closed: Option<(SessionId, u32)>,
}

/// Who sent a request: what the system says of its connection, `told`, whether it carries the credential of a page,
/// `by_a_page`, and what the hub knows of the sessions, `known`.
///
/// A process of a session is the agent of the one live session that its harness runs, and never by a
/// page. A sender that no session holds is the person exactly where a launch would be taken as theirs.
/// One that the system does not name is the person with the credential of a page alone, and only where it may
/// be a browser on another machine ([`may_come_from_elsewhere`]). One that a harness started which runs no session that is known is nobody, and so is one of
/// which nothing says what started it.
pub fn sender_of(told: Told, by_a_page: bool, known: Sessions) -> Sender {
    let whose = told.whose;
    let below = match (told.below, whose) {
        (Below::Harness(process), Whose::Untold(Untold::Hidden)) => {
            Some(Unsure::Hides(Some(process)))
        }
        (Below::Unshown, Whose::Untold(Untold::Hidden)) => Some(Unsure::Hides(None)),
        (Below::Harness(process), _) | (_, Whose::Unplaced(_, Around::Names(process))) => {
            Some(Unsure::BelowAHarness(process))
        }
        (Below::Unshown, _) => Some(Unsure::Bare),
        (Below::NoHarness, _) => None,
    };
    match whose {
        Whose::Session(session, process) if by_a_page => {
            Sender::Unknown(Unsure::PageOfASession(session, process))
        }
        Whose::Session(named_for, process) => match *known.runs.as_slice() {
            [session] => below.map_or(Sender::Agent { session }, Sender::Unknown),
            _ => Sender::Unknown(Unsure::OfAProcess {
                process,
                named_for,
                runs: known.runs,
            }),
        },
        // Where the look says anything of a program that holds the connection, that is no other machine. A
        // session with more rights than the daemon runs as another user on Linux.
        Whose::Untold(why) if by_a_page && may_come_from_elsewhere(why) => {
            match known.closed.filter(|_| why == Untold::AnotherUsers) {
                Some((session, process)) => {
                    Sender::Unknown(Unsure::MayBeOfASession(session, process))
                }
                None => below.map_or(Sender::Person, Sender::Unknown),
            }
        }
        _ => {
            let launch = Persons::Command(Commanded::Launch);
            let unheld = known.unheld.first().copied();
            match not_the_persons(whose, launch, unheld, known.closed) {
                None => below.map_or(Sender::Person, Sender::Unknown),
                Some(NotThePersons::Bare(_)) => Sender::Unknown(Unsure::Bare),
                Some(NotThePersons::StartUnheld(..)) => {
                    Sender::Unknown(Unsure::Unheld(known.unheld, known.learns))
                }
                Some(NotThePersons::CommandMayBeOfASession(_, session, process)) => {
                    Sender::Unknown(Unsure::MayBeOfASession(session, process))
                }
                // The system names no process, or one that ended: nothing else is left of a launch.
                Some(_) => Sender::Unknown(below.unwrap_or(Unsure::Untold)),
            }
        }
    }
}

/// `asked` as the diagnostics name it, or `None` for the way to a page and a reading, of which they say
/// nothing.
fn named(asked: Persons) -> Option<String> {
    Some(match asked {
        Persons::Item(item) => format!("a command on the item {item}"),
        Persons::Confirms(of) => format!("a confirmation of {}", of.what()),
        Persons::Steer { on } => {
            format!(
                "a turn of the setting steer {}",
                if on { "on" } else { "off" }
            )
        }
        Persons::Prompt(session) => format!("a prompt into the session {session}"),
        Persons::Command(Commanded::Launch) => "a launch of a session".to_owned(),
        Persons::Command(Commanded::Interrupt(session)) => {
            format!("an interrupt of the session {session}")
        }
        Persons::Command(Commanded::Stop(session)) => format!("a stop of the session {session}"),
        Persons::Command(Commanded::Rotate(agent)) => format!("a rotation of the agent {agent}"),
        Persons::Command(Commanded::Continue(session)) => {
            format!("the return to the session {session}")
        }
        Persons::Command(Commanded::Decide(proposal)) => {
            format!("a decision of the proposal {proposal}")
        }
        Persons::Command(Commanded::SkipAccount) => "a skip of an account".to_owned(),
        Persons::Command(Commanded::OrderAccounts) => "a new order of the accounts".to_owned(),
        Persons::Budget(_) => "a command that sets a budget".to_owned(),
        Persons::Code | Persons::Page | Persons::Conversation => return None,
    })
}

/// What the diagnostics say of a command that is taken as the person's by the credential of a page though the
/// system names no process that sent it (the module doc, With the credential of a page), or `None` where it
/// names one: of all that is taken this has the weakest sign of the person.
pub fn not_named(whose: Whose, asked: Persons) -> Option<String> {
    let by = match whose {
        Whose::Untold(Untold::AnotherUsers) => {
            "a program of another user holds its connection, as a proxy does for a browser on another machine"
        }
        Whose::Untold(Untold::Hidden) => {
            "no process shows its connection, and those of this user that hide stand below no session, as the sshd of a tunnel"
        }
        _ => return None,
    };
    let what = named(asked)?;
    Some(format!(
        "hive daemon: {what} is taken as the person's from a page of the web UI whose sender the system does not name: {by}"
    ))
}

/// What the diagnostics say of a command of the inbox, or of a prompt, that is taken as the person's
/// and whose sender was not placed (the module doc, The person is not locked out), or `None` where it
/// was placed.
pub fn not_placed(whose: Whose, asked: Persons) -> Option<String> {
    let Whose::Unplaced(why, around) = whose else {
        return None;
    };
    let what = named(asked)?;
    let why = match why {
        Untold::Gone | Untold::Ended => "a process above it ended",
        Untold::Refused | Untold::Bare => "the system does not say what stands above it",
        Untold::Unanswered => "the question of what stands above it failed",
        // These are said of a connection and never of a climb.
        Untold::AnotherUsers | Untold::Hidden | Untold::HiddenBelow(..) => {
            "the system does not name it"
        }
    };
    let around = match around {
        Around::Silent => "its environment names no harness".to_owned(),
        Around::Names(process) => {
            format!("its environment names the process {process}, which runs no session")
        }
        Around::Empty => "its environment is empty".to_owned(),
        Around::Bare | Around::Ended | Around::Unread => "its environment does not read".to_owned(),
    };
    Some(format!(
        "hive daemon: {what} is taken as the person's from a process that was not placed, below no session as far as the system says: {why}, and {around}"
    ))
}

#[cfg(test)]
mod tests {
    use hive_core::id::RANDOM_BYTES;
    use hive_core::time::Timestamp;

    use super::*;

    const WHYS: [Untold; 3] = [Untold::Gone, Untold::Refused, Untold::Unanswered];

    fn session(n: u8) -> SessionId {
        SessionId::new(Timestamp::MIN, [n; RANDOM_BYTES])
    }

    fn rotation() -> Commanded {
        Commanded::Rotate(AgentId::new(Timestamp::MIN, [8; RANDOM_BYTES]))
    }

    fn proposal() -> ProposalId {
        ProposalId::new(Timestamp::MIN, [5; RANDOM_BYTES])
    }

    fn item() -> Persons {
        Persons::Item(NeedsYouId::new(Timestamp::MIN, [9; RANDOM_BYTES]))
    }

    /// Each refusal names a way that works where the person stands: a terminal or the web UI for a
    /// process of a session, and the web UI alone where the terminal itself is what the system does
    /// not name, or where no answer of a terminal counts yet.
    #[test]
    fn a_refusal_names_a_way_that_works_from_where_the_person_stands() {
        for (not, code, names, not_names) in [
            (
                NotThePersons::OfASession(session(1), 41),
                ErrorCode::CommandRefused,
                &[
                    "a terminal that no session started",
                    "hive open",
                    "or end that session",
                    "the process 41, which runs the session ",
                    session(1).to_string().as_str(),
                ][..],
                None,
            ),
            (
                NotThePersons::PageOfASession(session(1), 41),
                ErrorCode::OriginRefused,
                &[
                    "Run hive open in a terminal that no session started",
                    "a browser that no session started",
                    "hive open --print",
                    "or end that session",
                    "the process 41, which runs the session ",
                    session(1).to_string().as_str(),
                ],
                None,
            ),
            (
                NotThePersons::MayBeOfASession(session(1), 41),
                ErrorCode::CommandRefused,
                &[
                    "Type the same command by itself in a terminal that no session started and that was not opened as administrator, with no other program around it",
                    "in the web UI, which hive open opens",
                    "the process 41 with more rights than the daemon",
                    session(1).to_string().as_str(),
                ],
                None,
            ),
            (
                NotThePersons::PageMayBeOfASession(session(1), 41),
                ErrorCode::OriginRefused,
                &[
                    "Type hive open by itself in a terminal that no session started and that was not opened as administrator, with no other program around it",
                    "hive open --print",
                    "or end that session",
                    "the process 41 with more rights than the daemon",
                    session(1).to_string().as_str(),
                ],
                None,
            ),
            (
                NotThePersons::PageUntold(Untold::Gone),
                ErrorCode::OriginRefused,
                &[
                    "Run hive open again",
                    "a terminal that no session started",
                    "hive open --print",
                    "hive tui in a terminal there that no session started, as ssh opens one",
                ],
                None,
            ),
            (
                NotThePersons::PageUntold(Untold::HiddenBelow(session(1), 41)),
                ErrorCode::OriginRefused,
                &[
                    "the process 41",
                    session(1).to_string().as_str(),
                    "hive tui in a terminal that ssh opens on the machine of the daemon and that no session started",
                    "or end that session",
                ],
                // One at the machine may be of the login whose programs all hide.
                Some("a browser"),
            ),
            (
                NotThePersons::ConversationUntold(Untold::Gone),
                ErrorCode::OriginRefused,
                &[
                    "Run the command again",
                    "a terminal that no session started",
                    "the web UI, which hive open opens there",
                ],
                None,
            ),
            (
                NotThePersons::ConversationUntold(Untold::HiddenBelow(session(1), 41)),
                ErrorCode::OriginRefused,
                &[
                    "the process 41",
                    session(1).to_string().as_str(),
                    "a terminal that ssh opens on the machine of the daemon and that no session started",
                    "or end that session",
                ],
                Some("the web UI"),
            ),
            (
                NotThePersons::ConversationOfASession(session(1), 41),
                ErrorCode::OriginRefused,
                &[
                    "If you typed the command in the shell of that session yourself",
                    "run it in a terminal that no session started",
                    "in the web UI, which hive open opens there",
                    "the process 41, which runs the session ",
                    session(1).to_string().as_str(),
                ],
                None,
            ),
            (
                NotThePersons::ConversationMayBeOfASession(session(1), 41),
                ErrorCode::OriginRefused,
                &[
                    "Type the same command by itself in a terminal that no session started",
                    "no other program around it",
                    "in the web UI, which hive open opens there",
                    "or end that session",
                    "the process 41 with more rights than the daemon",
                    session(1).to_string().as_str(),
                ],
                None,
            ),
            (
                NotThePersons::Untold,
                ErrorCode::CommandRefused,
                &["in the web UI, which hive open opens"],
                Some("a terminal"),
            ),
            (
                NotThePersons::Bare(item()),
                ErrorCode::CommandRefused,
                &[
                    "sent the answer",
                    "every script of Git Bash, its ssh and every program of Cygwin",
                    "Answer it with the command hive in a terminal that no session started, or in the web UI, which hive open opens there.",
                ],
                None,
            ),
            (
                NotThePersons::Bare(Persons::Confirms(Confirms::Rules)),
                ErrorCode::CommandRefused,
                &[
                    "sent the confirmation",
                    "Confirm the rules with the command hive in a terminal that no session started, or in the web UI, which hive open opens there.",
                ],
                None,
            ),
            (
                NotThePersons::Bare(Persons::Prompt(session(1))),
                ErrorCode::CommandRefused,
                &[
                    "sent the prompt",
                    "Send it with the command hive in a terminal that no session started, or in the web UI, which hive open opens there.",
                ],
                None,
            ),
            (
                NotThePersons::Bare(Persons::Steer { on: true }),
                ErrorCode::CommandRefused,
                &[
                    "sent the turn of steer",
                    "so it may be a session's. Send it with the command hive in a terminal that no session started.",
                ],
                Some("web UI"),
            ),
            (
                NotThePersons::Bare(Persons::Budget(None)),
                ErrorCode::CommandRefused,
                &[
                    "sent the command that sets a budget",
                    "Send it in a terminal that no session started, with a program that is none of these, as curl.",
                ],
                Some("web UI"),
            ),
            (
                NotThePersons::Bare(Persons::Steer { on: false }),
                ErrorCode::CommandRefused,
                &["sent the turn of steer"],
                Some("tunnel"),
            ),
            (
                NotThePersons::Bare(Persons::Command(Commanded::Launch)),
                ErrorCode::CommandRefused,
                &[
                    "sent the launch",
                    "so it may be a session's. Send it with the command hive in a terminal that no session started. For a browser at the other end of a tunnel, open the tunnel with the ssh of Windows",
                ],
                Some("in the web UI"),
            ),
            (
                NotThePersons::Bare(Persons::Command(Commanded::Stop(session(1)))),
                ErrorCode::CommandRefused,
                &[
                    "sent the stop",
                    "Send it with the command hive in a terminal that no session started, or in the web UI, which hive open opens there.",
                ],
                None,
            ),
            (
                NotThePersons::Bare(Persons::Code),
                ErrorCode::OriginRefused,
                &[
                    "sent the request for a page",
                    "Run hive open in a terminal that no session started.",
                ],
                None,
            ),
            (
                NotThePersons::Bare(Persons::Page),
                ErrorCode::OriginRefused,
                &[
                    "sent the request for a page",
                    "Run hive open in a terminal that no session started. For a browser at the other end of a tunnel, open the tunnel with the ssh of Windows and not with that of Git Bash.",
                ],
                None,
            ),
            (
                NotThePersons::Bare(Persons::Conversation),
                ErrorCode::OriginRefused,
                &[
                    "sent the request for what only the person reads",
                    "Read it with the command hive in a terminal that no session started, or in the web UI, which hive open opens there.",
                ],
                None,
            ),
            (
                NotThePersons::AskerUnheld(session(1)),
                ErrorCode::CommandRefused,
                &[
                    "answer it in the web UI, which hive open opens.",
                    "Where you start that session again",
                    "to what it asks from then on",
                    session(1).to_string().as_str(),
                ],
                Some("a terminal"),
            ),
            (
                NotThePersons::PromptedUnheld(session(1)),
                ErrorCode::CommandRefused,
                &[
                    "in the web UI, which hive open opens",
                    "or start that session again",
                    session(1).to_string().as_str(),
                ],
                Some("a terminal"),
            ),
            (
                NotThePersons::ConfirmsOfASession(Confirms::Rules, session(1), 41),
                ErrorCode::CommandRefused,
                &[
                    "The confirmation",
                    "a terminal that no session started",
                    "hive open",
                    "or end that session",
                    "the process 41, which runs the session ",
                    session(1).to_string().as_str(),
                ],
                None,
            ),
            (
                NotThePersons::ConfirmsUntold(Confirms::Rules),
                ErrorCode::CommandRefused,
                &["the confirmation", "in the web UI, which hive open opens"],
                Some("a terminal"),
            ),
            (
                NotThePersons::ConfirmsUnheld(Confirms::Rules, session(1)),
                ErrorCode::CommandRefused,
                &[
                    "the confirmation",
                    "in the web UI, which hive open opens",
                    session(1).to_string().as_str(),
                ],
                Some("a terminal"),
            ),
            (
                NotThePersons::ConfirmsMayBeOfASession(Confirms::Rules, session(1), 41),
                ErrorCode::CommandRefused,
                &[
                    "the confirmation",
                    "Type the same command by itself in a terminal that no session started and that was not opened as administrator, with no other program around it",
                    "in the web UI, which hive open opens",
                    "the process 41 with more rights than the daemon",
                    session(1).to_string().as_str(),
                ],
                None,
            ),
            (
                NotThePersons::SteerOfASession(session(1), 41),
                ErrorCode::CommandRefused,
                &[
                    "only the person turns steer",
                    "a terminal that no session started",
                    "or end that session",
                    "the process 41, which runs the session ",
                    session(1).to_string().as_str(),
                ],
                Some("web UI"),
            ),
            (
                NotThePersons::SteerUntold,
                ErrorCode::CommandRefused,
                &[
                    "only the person turns steer",
                    "in a terminal that no session started",
                ],
                Some("web UI"),
            ),
            (
                NotThePersons::SteerUnheld(session(1)),
                ErrorCode::CommandRefused,
                &[
                    "Only the person turns steer on",
                    "use it once, and then turn steer on again",
                    "goes within about two minutes",
                    session(1).to_string().as_str(),
                ],
                Some("web UI"),
            ),
            (
                NotThePersons::SteerMayBeOfASession(session(1), 41),
                ErrorCode::CommandRefused,
                &[
                    "only the person turns steer",
                    "no other program around it",
                    "or end that session",
                    "the process 41 with more rights than the daemon",
                    session(1).to_string().as_str(),
                ],
                Some("web UI"),
            ),
            (
                NotThePersons::PromptOfASession(session(1), 41),
                ErrorCode::CommandRefused,
                &[
                    "The prompt",
                    "a terminal that no session started",
                    "hive open",
                    "or end that session",
                    "the process 41, which runs the session ",
                    session(1).to_string().as_str(),
                ],
                None,
            ),
            (
                NotThePersons::BudgetOfASession(session(1), 41),
                ErrorCode::CommandRefused,
                &[
                    "sets a budget",
                    "a terminal that no session started",
                    "or end that session",
                    "the process 41, which runs the session ",
                    session(1).to_string().as_str(),
                ],
                Some("web UI"),
            ),
            (
                NotThePersons::BudgetUntold,
                ErrorCode::CommandRefused,
                &["sets a budget", "a terminal that no session started"],
                Some("web UI"),
            ),
            (
                NotThePersons::HeldUnheld(session(1)),
                ErrorCode::CommandRefused,
                &[
                    "that budget holds or may hold",
                    "use it once, and then send it again",
                    "End one that is still named after that",
                    session(1).to_string().as_str(),
                ],
                Some("web UI"),
            ),
            (
                NotThePersons::BudgetMayBeOfASession(session(1), 41),
                ErrorCode::CommandRefused,
                &[
                    "Type the same command by itself in a terminal that no session started",
                    "was not opened as administrator",
                    "or end that session",
                    "the process 41 with more rights than the daemon",
                    session(1).to_string().as_str(),
                ],
                Some("web UI"),
            ),
            (
                NotThePersons::PromptUntold,
                ErrorCode::CommandRefused,
                &["the prompt", "in the web UI, which hive open opens"],
                Some("a terminal"),
            ),
            (
                NotThePersons::PromptMayBeOfASession(session(1), 41),
                ErrorCode::CommandRefused,
                &[
                    "the prompt",
                    "Type the same command by itself in a terminal that no session started and that was not opened as administrator, with no other program around it",
                    "in the web UI, which hive open opens",
                    "the process 41 with more rights than the daemon",
                    session(1).to_string().as_str(),
                ],
                None,
            ),
            (
                NotThePersons::PromptedUnheld(session(1)),
                ErrorCode::CommandRefused,
                &[
                    "the prompt",
                    "in the web UI, which hive open opens",
                    session(1).to_string().as_str(),
                ],
                Some("a terminal"),
            ),
            (
                NotThePersons::CommandOfASession(Commanded::Launch, session(1), 41),
                ErrorCode::CommandRefused,
                &[
                    "The launch",
                    "only the person launches a session",
                    "Send it in a terminal that no session started",
                    "or end that session",
                    "the process 41, which runs the session ",
                    session(1).to_string().as_str(),
                ],
                Some("the web UI"),
            ),
            (
                NotThePersons::CommandOfASession(Commanded::Stop(session(2)), session(1), 41),
                ErrorCode::CommandRefused,
                &[
                    "The stop",
                    "only the person stops a session",
                    "a terminal that no session started, or in the web UI, which hive open opens there",
                    "the process 41, which runs the session ",
                    session(1).to_string().as_str(),
                ],
                None,
            ),
            (
                NotThePersons::CommandUntold(Commanded::Launch),
                ErrorCode::CommandRefused,
                &[
                    "the launch",
                    "a terminal that no session started",
                    "where that is refused too, in one that ssh opens there",
                ],
                Some("the web UI"),
            ),
            (
                NotThePersons::CommandUntold(Commanded::Interrupt(session(2))),
                ErrorCode::CommandRefused,
                &["the interrupt", "in the web UI, which hive open opens"],
                Some("a terminal"),
            ),
            (
                NotThePersons::CommandOfASession(rotation(), session(1), 41),
                ErrorCode::CommandRefused,
                &[
                    "The rotation comes",
                    "only the person rotates an agent",
                    "Send it in a terminal that no session started",
                    "the process 41, which runs the session ",
                ],
                Some("the web UI"),
            ),
            (
                NotThePersons::CommandUntold(rotation()),
                ErrorCode::CommandRefused,
                &["the rotation", "a terminal that no session started"],
                Some("the web UI"),
            ),
            (
                NotThePersons::StartUnheld(rotation(), session(1)),
                ErrorCode::CommandRefused,
                &["the rotation", "use it once, and then rotate again"],
                Some("the web UI"),
            ),
            (
                NotThePersons::CommandOfASession(Commanded::Continue(session(2)), session(1), 41),
                ErrorCode::CommandRefused,
                &[
                    "The return to a session comes",
                    "only the person goes on with a session that ended",
                    "Send it in a terminal that no session started",
                ],
                Some("the web UI"),
            ),
            (
                NotThePersons::StartUnheld(Commanded::Continue(session(2)), session(1)),
                ErrorCode::CommandRefused,
                &[
                    "the return to a session",
                    "use it once, and then send it again",
                ],
                Some("the web UI"),
            ),
            (
                NotThePersons::StartUnheld(Commanded::Launch, session(1)),
                ErrorCode::CommandRefused,
                &[
                    "the launch",
                    "use it once, and then launch again",
                    "End one that is still named after that",
                    "open nowhere any more",
                    "look at the sessions first: what it starts may run already",
                    session(1).to_string().as_str(),
                ],
                Some("the web UI"),
            ),
            (
                NotThePersons::CommandOfASession(Commanded::Decide(proposal()), session(1), 41),
                ErrorCode::CommandRefused,
                &[
                    "The decision",
                    "only the person decides a proposal",
                    "a terminal that no session started, or in the web UI, which hive open opens there",
                    session(1).to_string().as_str(),
                ],
                None,
            ),
            (
                NotThePersons::DecisionUnheld(session(1)),
                ErrorCode::CommandRefused,
                &[
                    "the decision",
                    "in the web UI, which hive open opens",
                    session(1).to_string().as_str(),
                ],
                Some("a terminal"),
            ),
            (
                NotThePersons::CommandOfASession(Commanded::OrderAccounts, session(1), 41),
                ErrorCode::CommandRefused,
                &[
                    "The new order of the accounts",
                    "only the person changes the order of their accounts",
                    "a terminal that no session started, or in the web UI, which hive open opens there",
                    session(1).to_string().as_str(),
                ],
                None,
            ),
            (
                NotThePersons::OrderUnheld(Commanded::SkipAccount, session(1)),
                ErrorCode::CommandRefused,
                &[
                    "Only the person leaves an account out",
                    "the skip of an account may come from there",
                    "in the web UI, which hive open opens",
                    session(1).to_string().as_str(),
                ],
                Some("a terminal"),
            ),
            (
                NotThePersons::CommandMayBeOfASession(Commanded::Launch, session(1), 41),
                ErrorCode::CommandRefused,
                &[
                    "the launch",
                    "Type the same command by itself in a terminal that no session started and that was not opened as administrator, with no other program around it",
                    "or end that session",
                    "the process 41 with more rights than the daemon",
                    session(1).to_string().as_str(),
                ],
                Some("the web UI"),
            ),
        ] {
            let refused = not.refuses();
            assert_eq!(refused.error, code, "{not:?}");
            for named in names {
                assert!(refused.message.contains(named), "{not:?}: {refused:?}");
            }
            if let Some(no_way) = not_names {
                assert!(!refused.message.contains(no_way), "{not:?}: {refused:?}");
            }
        }
    }

    /// A session of which the watch knows no process can have made itself a page, and no page of the web UI sets a
    /// budget, so the credential of one says no more of the sender than the token does.
    #[test]
    fn a_budget_with_the_credential_of_a_page_is_judged_as_one_with_the_token() {
        let asked = Persons::Budget(None);
        let mut senders = vec![Whose::Session(session(1), 41), Whose::NoSession];
        for why in WHYS {
            let arounds = [Around::Silent, Around::Names(7), Around::Unread];
            senders.extend(arounds.map(|around| Whose::Unplaced(why, around)));
            senders.push(Whose::Untold(why));
        }
        for closed in [None, Some((session(3), 43))] {
            for unheld in [None, Some(session(2))] {
                let by_a_page = |whose| not_the_persons_by_a_page(whose, asked, unheld, closed);
                for whose in &senders {
                    let as_typed = not_the_persons(*whose, asked, unheld, closed);
                    assert_eq!(by_a_page(*whose), as_typed, "{whose:?}, {unheld:?}");
                }
                let untold = by_a_page(Whose::Untold(Untold::Gone));
                assert_eq!(untold, Some(NotThePersons::BudgetUntold));
                let not_held = unheld.map(NotThePersons::HeldUnheld);
                assert_eq!(by_a_page(Whose::NoSession), not_held);
            }
        }
    }

    #[test]
    fn a_command_is_refused_to_a_session_to_nobody_and_on_the_item_of_one_that_is_not_held() {
        for (asked, of_a_session, untold, not_held) in [
            (
                item(),
                NotThePersons::OfASession(session(1), 41),
                NotThePersons::Untold,
                NotThePersons::AskerUnheld(session(2)),
            ),
            (
                Persons::Confirms(Confirms::Rules),
                NotThePersons::ConfirmsOfASession(Confirms::Rules, session(1), 41),
                NotThePersons::ConfirmsUntold(Confirms::Rules),
                NotThePersons::ConfirmsUnheld(Confirms::Rules, session(2)),
            ),
            (
                Persons::Steer { on: true },
                NotThePersons::SteerOfASession(session(1), 41),
                NotThePersons::SteerUntold,
                NotThePersons::SteerUnheld(session(2)),
            ),
            (
                Persons::Prompt(session(2)),
                NotThePersons::PromptOfASession(session(1), 41),
                NotThePersons::PromptUntold,
                NotThePersons::PromptedUnheld(session(2)),
            ),
            (
                Persons::Budget(None),
                NotThePersons::BudgetOfASession(session(1), 41),
                NotThePersons::BudgetUntold,
                NotThePersons::HeldUnheld(session(2)),
            ),
        ] {
            let judged = |whose, unheld| not_the_persons(whose, asked, unheld, None);
            let of_no_session = [Whose::NoSession]
                .into_iter()
                .chain(WHYS.map(|why| Whose::Unplaced(why, Around::Unread)));
            for whose in of_no_session {
                assert_eq!(judged(whose, None), None, "{asked:?}, {whose:?}");
                assert_eq!(
                    judged(whose, Some(session(2))),
                    Some(not_held),
                    "{asked:?}, {whose:?}"
                );
            }
            for unheld in [None, Some(session(2))] {
                assert_eq!(
                    judged(Whose::Session(session(1), 41), unheld),
                    Some(of_a_session),
                    "{asked:?}: also about another session than its own, or about nobody's item"
                );
            }
            for why in WHYS {
                let judged = judged(Whose::Untold(why), None);
                assert_eq!(judged, Some(untold), "{asked:?}, {why:?}");
            }
        }
    }

    /// The decision of a proposal is refused to a session, and to a terminal while the watch knows no
    /// process of a live one. So are the two commands on the order of the accounts. The web UI is a way that is open then, and it needs a browser that the system names.
    #[test]
    fn a_decision_of_a_proposal_is_refused_to_a_session_and_the_web_ui_stays_open() {
        let unheld = |command| match command {
            Commanded::Decide(_) => NotThePersons::DecisionUnheld(session(2)),
            _ => NotThePersons::OrderUnheld(command, session(2)),
        };
        for command in [
            Commanded::Decide(proposal()),
            Commanded::SkipAccount,
            Commanded::OrderAccounts,
        ] {
            keeps_the_web_ui_open(command, unheld(command));
        }
    }

    /// Looks at whom `command` is refused to, with the refusal `of_the_unknown` while the watch knows no process of the
    /// second session.
    fn keeps_the_web_ui_open(command: Commanded, of_the_unknown: NotThePersons) {
        let asked = Persons::Command(command);
        assert!(asked.asked_of_a_page() && asked.judged_as_a_start() && !command.starts());
        let (own, other) = (Whose::Session(session(1), 41), Some(session(2)));
        let of_a_session = Some(NotThePersons::CommandOfASession(command, session(1), 41));
        for unheld in [None, other] {
            assert_eq!(not_the_persons(own, asked, unheld, None), of_a_session);
            assert_eq!(
                not_the_persons_by_a_page(own, asked, unheld, None),
                of_a_session
            );
        }
        let not_placed = WHYS.map(|why| Whose::Unplaced(why, Around::Silent));
        for whose in [Whose::NoSession].into_iter().chain(not_placed) {
            assert_eq!(not_the_persons(whose, asked, None, None), None, "{whose:?}");
            assert_eq!(
                not_the_persons(whose, asked, other, None),
                Some(of_the_unknown),
                "{whose:?}"
            );
            assert_eq!(not_the_persons_by_a_page(whose, asked, other, None), None);
        }
        for why in WHYS {
            let whose = Whose::Untold(why);
            let untold = Some(NotThePersons::CommandUntold(command));
            assert_eq!(not_the_persons(whose, asked, None, None), untold, "{why:?}");
            let by_a_page = not_the_persons_by_a_page(whose, asked, other, None);
            assert_eq!(by_a_page, Some(NotThePersons::UntoldByAPage(asked, why)));
        }
    }

    /// A launch, an interrupt and a stop are refused to every process of a session and to a sender that
    /// nobody names, and so are a rotation and the return to a session. While the watch knows no process of
    /// a live session, a command that starts one is refused to every terminal, and the person can still
    /// interrupt and stop.
    #[test]
    fn a_command_on_a_session_is_refused_to_a_session_and_a_launch_while_one_is_not_known() {
        let (stop, interrupt) = (
            Commanded::Stop(session(2)),
            Commanded::Interrupt(session(2)),
        );
        let starts = [
            Commanded::Launch,
            rotation(),
            Commanded::Continue(session(2)),
        ];
        for command in starts.into_iter().chain([interrupt, stop]) {
            let starts = starts.contains(&command);
            let asked = Persons::Command(command);
            let judged = |whose, unheld| not_the_persons(whose, asked, unheld, None);
            for unheld in [None, Some(session(2))] {
                for own in [session(1), session(2)] {
                    assert_eq!(
                        judged(Whose::Session(own, 41), unheld),
                        Some(NotThePersons::CommandOfASession(command, own, 41)),
                        "{command:?}"
                    );
                }
                for why in WHYS {
                    assert_eq!(
                        judged(Whose::Untold(why), unheld),
                        Some(NotThePersons::CommandUntold(command)),
                        "{command:?}, {why:?}"
                    );
                }
            }
            let not_held = starts.then_some(NotThePersons::StartUnheld(command, session(2)));
            let of_no_session = [Whose::NoSession]
                .into_iter()
                .chain(WHYS.map(|why| Whose::Unplaced(why, Around::Unread)));
            let by_a_page = |whose, unheld| not_the_persons_by_a_page(whose, asked, unheld, None);
            for why in WHYS {
                let refused = if starts {
                    NotThePersons::CommandUntold(command)
                } else {
                    NotThePersons::UntoldByAPage(asked, why)
                };
                assert_eq!(
                    by_a_page(Whose::Untold(why), None),
                    Some(refused),
                    "{command:?}, {why:?}"
                );
            }
            assert_eq!(
                by_a_page(Whose::Session(session(1), 41), None),
                Some(NotThePersons::CommandOfASession(command, session(1), 41)),
                "{command:?}"
            );
            for whose in of_no_session {
                assert_eq!(by_a_page(whose, None), None, "{command:?}, {whose:?}");
                assert_eq!(
                    by_a_page(whose, Some(session(2))),
                    not_held,
                    "{command:?}, {whose:?}"
                );
                assert_eq!(judged(whose, None), None, "{command:?}, {whose:?}");
                assert_eq!(
                    judged(whose, Some(session(2))),
                    not_held,
                    "{command:?}, {whose:?}"
                );
            }
        }
    }

    /// They all say the same way out. The person who typed the command as administrator is told that such a
    /// terminal is none, and does not open the next one to be refused in the same words.
    #[test]
    fn whoever_may_be_a_session_with_more_rights_is_told_to_leave_the_terminal_of_an_administrator()
    {
        for may_be in [
            NotThePersons::MayBeOfASession(session(1), 41),
            NotThePersons::ConfirmsMayBeOfASession(Confirms::Rules, session(1), 41),
            NotThePersons::ConfirmsMayBeOfASession(Confirms::Moves, session(1), 41),
            NotThePersons::PromptMayBeOfASession(session(1), 41),
            NotThePersons::PageMayBeOfASession(session(1), 41),
            NotThePersons::ConversationMayBeOfASession(session(1), 41),
        ] {
            let says = may_be.refuses().message;
            let way = "by itself in a terminal that no session started and that was not opened as administrator, with no other program around it";
            assert!(says.contains(way), "{may_be:?}: {says}");
        }
    }

    /// With the credential of a page an answer, a confirmation and a prompt are judged as an interrupt and
    /// a stop are. The person
    /// is behind it where the system names a process of no session, also for a session that is not known, and
    /// where a program of another user or a hidden one of no session holds the connection. A session is
    /// refused, and so is a sender that nobody names, in words that say what to do.
    #[test]
    fn what_comes_with_the_credential_of_a_page_is_the_persons_only_where_no_session_can_have_sent_it()
     {
        let below = Untold::HiddenBelow(session(1), 41);
        for (asked, what) in [
            (item(), "answer"),
            (Persons::Confirms(Confirms::Rules), "confirmation"),
            (Persons::Confirms(Confirms::Moves), "confirmation"),
            // The door takes no page for it (`Takes::Installation`), and this stands behind the door.
            (Persons::Confirms(Confirms::Losses), "confirmation"),
            (Persons::Prompt(session(2)), "prompt"),
            (
                Persons::Command(Commanded::Interrupt(session(2))),
                "interrupt",
            ),
            (Persons::Command(Commanded::Stop(session(2))), "stop"),
        ] {
            assert!(asked.asked_of_a_page(), "{asked:?}");
            let judged = |whose| not_the_persons_by_a_page(whose, asked, Some(session(2)), None);
            let placed = [
                Whose::NoSession,
                Whose::Unplaced(Untold::Gone, Around::Unread),
            ];
            let elsewhere = [Untold::AnotherUsers, Untold::Hidden].map(Whose::Untold);
            for whose in placed.into_iter().chain(elsewhere) {
                assert_eq!(judged(whose), None, "{asked:?}, {whose:?}");
            }
            let words = |whose| {
                let refusal = judged(whose).expect("it is refused").refuses();
                assert_eq!(
                    refusal.error,
                    ErrorCode::CommandRefused,
                    "{asked:?}, {whose:?}"
                );
                refusal.message
            };
            let of_a_session = words(Whose::Session(session(1), 41));
            assert!(
                of_a_session.contains("a process of a session"),
                "{of_a_session}"
            );
            let named = session(1).to_string();
            for (why, says) in [
                (Untold::Gone, &["Send it again."][..]),
                (Untold::Unanswered, &["Send it again."]),
                (
                    Untold::Refused,
                    &["a browser on the machine of the daemon", "ssh"],
                ),
                (
                    below,
                    &["the process 41", named.as_str(), "end that session"],
                ),
            ] {
                let words = words(Whose::Untold(why));
                // It works on every system, whatever the system keeps from the daemon. A browser at the machine
                // may be one of the login whose programs all hide, and is not named where one hides.
                let terminal = if why == below {
                    "from a terminal that ssh opens on the machine of the daemon and that no session started"
                } else {
                    "that no session started, which ssh opens from another machine too"
                };
                for says in says.iter().chain([&what, &terminal]) {
                    assert!(words.contains(says), "{says:?}, {why:?}: {words}");
                }
                assert!(why != below || !words.contains("browser"), "{words}");
                // A terminal sends the person here where a session is not known, but for an interrupt and a stop.
                let circle = why != below && !matches!(asked, Persons::Command(_));
                let once = words.contains("use that session once");
                assert_eq!(once, circle, "{asked:?}, {why:?}: {words}");
            }
            // The token gains nothing by it: nobody that the system does not name is the person with that.
            for why in [Untold::AnotherUsers, Untold::Hidden, below] {
                let judged = not_the_persons(Whose::Untold(why), asked, None, None);
                assert!(judged.is_some(), "{asked:?}, {why:?}");
            }
        }
    }

    /// A session with more rights than the daemon runs as another user on Linux, and so does all that it
    /// starts. So while one runs, a program of another user may be its own: it gets no page and no conversation,
    /// and the credential of a page does not make it the person's.
    #[test]
    fn a_program_of_another_user_is_refused_while_a_session_with_more_rights_runs() {
        let more = Some((session(1), 41));
        for step in [Persons::Code, Persons::Page, Persons::Conversation] {
            let judged =
                |more| not_the_persons(Whose::Untold(Untold::AnotherUsers), step, None, more);
            let words = judged(more).expect("a refusal").refuses().message;
            assert!(words.contains("the process 41 with more rights"), "{words}");
            assert_eq!(judged(None), None, "{step:?}");
        }
        let stop = Persons::Command(Commanded::Stop(session(2)));
        for asked in [
            item(),
            Persons::Confirms(Confirms::Rules),
            Persons::Prompt(session(2)),
            stop,
        ] {
            let judged =
                |why, more| not_the_persons_by_a_page(Whose::Untold(why), asked, None, more);
            let refused = judged(Untold::AnotherUsers, more).expect("a refusal");
            let words = refused.refuses().message;
            assert!(words.contains("the process 41 with more rights"), "{words}");
            assert_eq!(judged(Untold::AnotherUsers, None), None, "{asked:?}");
            // Where such a session is one of this user, its harness hides as well, so no program of its login is
            // told as one that hides below no session.
            assert_eq!(judged(Untold::Hidden, more), None, "{asked:?}");
        }
    }

    /// While a session runs with more rights than the daemon, a sender that was not placed and whose
    /// environment does not read may be its own, and is refused what only the person does. One of
    /// which the environment reads is taken, and so is one whose climb came to its end. Where no
    /// such session runs, nothing that does not read refuses anybody.
    #[test]
    fn a_sender_that_may_be_a_session_with_more_rights_is_refused_while_that_one_runs() {
        let (closed, unheld) = (Some((session(1), 41)), Some(session(2)));
        let arounds = [
            Around::Silent,
            Around::Names(7),
            Around::Empty,
            Around::Unread,
        ];
        for (asked, may_be) in [
            (item(), NotThePersons::MayBeOfASession(session(1), 41)),
            (
                Persons::Confirms(Confirms::Rules),
                NotThePersons::ConfirmsMayBeOfASession(Confirms::Rules, session(1), 41),
            ),
            (
                Persons::Steer { on: false },
                NotThePersons::SteerMayBeOfASession(session(1), 41),
            ),
            (
                Persons::Prompt(session(2)),
                NotThePersons::PromptMayBeOfASession(session(1), 41),
            ),
            (
                Persons::Command(Commanded::Launch),
                NotThePersons::CommandMayBeOfASession(Commanded::Launch, session(1), 41),
            ),
            (
                Persons::Command(Commanded::Stop(session(2))),
                NotThePersons::CommandMayBeOfASession(Commanded::Stop(session(2)), session(1), 41),
            ),
            (
                Persons::Command(Commanded::Decide(proposal())),
                NotThePersons::CommandMayBeOfASession(
                    Commanded::Decide(proposal()),
                    session(1),
                    41,
                ),
            ),
            (
                Persons::Command(Commanded::SkipAccount),
                NotThePersons::CommandMayBeOfASession(Commanded::SkipAccount, session(1), 41),
            ),
            (
                Persons::Command(Commanded::OrderAccounts),
                NotThePersons::CommandMayBeOfASession(Commanded::OrderAccounts, session(1), 41),
            ),
            (
                Persons::Budget(None),
                NotThePersons::BudgetMayBeOfASession(session(1), 41),
            ),
            (
                Persons::Code,
                NotThePersons::PageMayBeOfASession(session(1), 41),
            ),
            (
                Persons::Page,
                NotThePersons::PageMayBeOfASession(session(1), 41),
            ),
            (
                Persons::Conversation,
                NotThePersons::ConversationMayBeOfASession(session(1), 41),
            ),
        ] {
            for why in WHYS {
                for around in arounds {
                    let whose = Whose::Unplaced(why, around);
                    let unread = matches!(around, Around::Empty | Around::Unread);
                    let refused = unread.then_some(may_be);
                    assert_eq!(
                        not_the_persons(whose, asked, None, closed),
                        refused,
                        "{asked:?}, {whose:?}"
                    );
                    assert_eq!(not_the_persons(whose, asked, None, None), None, "{whose:?}");
                }
            }
            let ended = not_the_persons(Whose::NoSession, asked, None, closed);
            assert_eq!(ended, None, "{asked:?}, typed by itself");
        }
        let unplaced = Whose::Unplaced(Untold::Gone, Around::Unread);
        for (asked, not_held) in [
            (item(), NotThePersons::AskerUnheld(session(2))),
            (
                Persons::Confirms(Confirms::Rules),
                NotThePersons::ConfirmsUnheld(Confirms::Rules, session(2)),
            ),
            (
                Persons::Steer { on: true },
                NotThePersons::SteerUnheld(session(2)),
            ),
            (
                Persons::Prompt(session(2)),
                NotThePersons::PromptedUnheld(session(2)),
            ),
            (Persons::Budget(None), NotThePersons::HeldUnheld(session(2))),
        ] {
            assert_eq!(
                not_the_persons(unplaced, asked, unheld, closed),
                Some(not_held),
                "a terminal is no way out here"
            );
        }
        let below = Whose::Session(session(3), 43);
        assert_eq!(
            not_the_persons(below, item(), unheld, closed),
            Some(NotThePersons::OfASession(session(3), 43))
        );
    }

    /// A sender that ended, and one that does not say what started it where the system does not either, ran on
    /// this machine and may be a session's. So nothing that only the person does is taken from it, with the
    /// token and with the credential of a page, and whatever else is known of the sessions. What a page sends
    /// of one that ended is refused with the word to send it again.
    #[test]
    fn a_sender_that_ended_or_does_not_say_what_started_it_is_refused_all_that_only_the_person_does()
     {
        let stop = Commanded::Stop(session(2));
        let decision = Commanded::Decide(proposal());
        for (asked, ended) in [
            (item(), NotThePersons::Untold),
            (
                Persons::Confirms(Confirms::Rules),
                NotThePersons::ConfirmsUntold(Confirms::Rules),
            ),
            (Persons::Steer { on: true }, NotThePersons::SteerUntold),
            (Persons::Steer { on: false }, NotThePersons::SteerUntold),
            (Persons::Prompt(session(2)), NotThePersons::PromptUntold),
            (
                Persons::Command(Commanded::Launch),
                NotThePersons::CommandUntold(Commanded::Launch),
            ),
            (Persons::Command(stop), NotThePersons::CommandUntold(stop)),
            (
                Persons::Command(decision),
                NotThePersons::CommandUntold(decision),
            ),
            (
                Persons::Command(Commanded::SkipAccount),
                NotThePersons::CommandUntold(Commanded::SkipAccount),
            ),
            (
                Persons::Command(Commanded::OrderAccounts),
                NotThePersons::CommandUntold(Commanded::OrderAccounts),
            ),
            (Persons::Budget(None), NotThePersons::BudgetUntold),
            (Persons::Code, NotThePersons::PageUntold(Untold::Ended)),
            (Persons::Page, NotThePersons::PageUntold(Untold::Ended)),
            (
                Persons::Conversation,
                NotThePersons::ConversationUntold(Untold::Ended),
            ),
        ] {
            for (why, refused) in [
                (Untold::Ended, ended),
                (Untold::Bare, NotThePersons::Bare(asked)),
            ] {
                let sent_by_a_page = match asked {
                    Persons::Steer { .. }
                    | Persons::Budget(_)
                    | Persons::Code
                    | Persons::Page
                    | Persons::Conversation => false,
                    Persons::Command(command) => !command.starts(),
                    Persons::Item(_) | Persons::Confirms(_) | Persons::Prompt(_) => true,
                };
                let by_a_page = if sent_by_a_page && why == Untold::Ended {
                    NotThePersons::UntoldByAPage(asked, why)
                } else {
                    refused
                };
                for unheld in [None, Some(session(2))] {
                    for closed in [None, Some((session(3), 43))] {
                        let whose = Whose::Untold(why);
                        let judged = not_the_persons(whose, asked, unheld, closed);
                        assert_eq!(judged, Some(refused), "{asked:?}, {why:?}");
                        if asked.asked_of_a_page() {
                            let judged = not_the_persons_by_a_page(whose, asked, unheld, closed);
                            assert_eq!(judged, Some(by_a_page), "{asked:?} of a page, {why:?}");
                        }
                    }
                }
            }
        }
    }

    /// The way to a page and a conversation are refused to a session, and where the system names no process
    /// because the program that sent the request ended, which may be a session's whose child waits for the
    /// answer. They are open to a sender that a program of another user or a hidden one stands for, as a
    /// browser on another machine has it.
    #[test]
    fn a_page_and_a_conversation_are_refused_to_a_session_and_to_what_one_may_have_left_behind() {
        let of_a_page = NotThePersons::PageOfASession(session(1), 41);
        let of_a_conversation = NotThePersons::ConversationOfASession(session(1), 41);
        let page: fn(Untold) -> _ = NotThePersons::PageUntold;
        let conversation: fn(Untold) -> _ = NotThePersons::ConversationUntold;
        for (step, refused, untold) in [
            (Persons::Code, of_a_page, page),
            (Persons::Page, of_a_page, page),
            (Persons::Conversation, of_a_conversation, conversation),
        ] {
            let judged = |whose| not_the_persons(whose, step, None, None);
            assert_eq!(
                judged(Whose::Session(session(1), 41)),
                Some(refused),
                "{step:?}"
            );
            assert_eq!(judged(Whose::NoSession), None, "{step:?}");
            for why in WHYS {
                // A browser that a harness started which ended since is the person's again.
                for around in [Around::Unread, Around::Silent, Around::Names(41)] {
                    let unplaced = Whose::Unplaced(why, around);
                    assert_eq!(judged(unplaced), None, "{step:?}, {unplaced:?}");
                }
            }
            for why in [
                Untold::Gone,
                Untold::Ended,
                Untold::Unanswered,
                Untold::HiddenBelow(session(1), 41),
            ] {
                assert_eq!(
                    judged(Whose::Untold(why)),
                    Some(untold(why)),
                    "{step:?}, {why:?}"
                );
            }
            // macOS says no more of a tunnel. On Linux nothing of the person's is refused so.
            let refused = (!cfg!(target_os = "macos")).then_some(untold(Untold::Refused));
            assert_eq!(judged(Whose::Untold(Untold::Refused)), refused, "{step:?}");
            for why in [Untold::AnotherUsers, Untold::Hidden] {
                assert_eq!(judged(Whose::Untold(why)), None, "{step:?}, {why:?}");
            }
        }
    }

    /// Who sent a request, for everything that the system may say: the agent of the session whose
    /// process holds it, whatever else is known, and the person exactly where a launch is theirs, but
    /// for a browser that the system does not name and a program that a harness started which runs no session
    /// that is known. Where any live session is not known, or one with
    /// more rights may have sent it, it is nobody's.
    #[test]
    fn a_sender_is_the_person_where_a_launch_is_theirs_and_an_agent_by_its_process_alone() {
        let arounds = [
            Around::Silent,
            Around::Bare,
            Around::Names(7),
            Around::Empty,
            Around::Unread,
        ];
        let on_this_node = [
            Untold::Ended,
            Untold::Bare,
            Untold::AnotherUsers,
            Untold::Hidden,
            Untold::HiddenBelow(session(5), 45),
        ];
        let unplaced = WHYS
            .into_iter()
            .flat_map(|why| arounds.map(|around| Whose::Unplaced(why, around)));
        let all: Vec<Whose> = [Whose::Session(session(1), 41), Whose::NoSession]
            .into_iter()
            .chain(WHYS.map(Whose::Untold))
            .chain(on_this_node.map(Whose::Untold))
            .chain(unplaced)
            .collect();
        let launch = Persons::Command(Commanded::Launch);
        for unheld in [None, Some(session(2))] {
            for closed in [None, Some((session(3), 43))] {
                let known = |runs: &[SessionId]| Sessions {
                    runs: runs.to_vec(),
                    unheld: unheld.into_iter().collect(),
                    learns: Learns::ByUse,
                    closed,
                };
                for whose in &all {
                    let told = Told::from(*whose);
                    let of = |by_a_page| sender_of(told, by_a_page, known(&[session(4)]));
                    let (sender, of_a_page) = (of(false), of(true));
                    let case = format!("{whose:?}, {unheld:?}, {closed:?}");
                    let theirs = not_the_persons(*whose, launch, unheld, closed).is_none();
                    let of_a_harness = matches!(whose, Whose::Unplaced(_, Around::Names(_)));
                    // Below a harness that no session names it is neither an agent nor the person, and so it
                    // is where nothing says what started it, with either credential.
                    let hides = *whose == Whose::Untold(Untold::Hidden);
                    let of = |shown, hidden| if hides { hidden } else { shown };
                    for (below, unsure) in [
                        (
                            Below::Harness(9),
                            of(Unsure::BelowAHarness(9), Unsure::Hides(Some(9))),
                        ),
                        (Below::Unshown, of(Unsure::Bare, Unsure::Hides(None))),
                    ] {
                        let told = Told { below, ..told };
                        for (by_a_page, before) in [(false, &sender), (true, &of_a_page)] {
                            let nobody = match before {
                                Sender::Unknown(Unsure::BelowAHarness(_))
                                    if below == Below::Unshown =>
                                {
                                    before.clone()
                                }
                                Sender::Person
                                | Sender::Agent { .. }
                                | Sender::Unknown(Unsure::BelowAHarness(_) | Unsure::Untold) => {
                                    Sender::Unknown(unsure.clone())
                                }
                                Sender::Unknown(_) => before.clone(),
                            };
                            let sent = sender_of(told, by_a_page, known(&[session(4)]));
                            assert_eq!(sent, nobody, "{case}, {below:?}, page {by_a_page}");
                        }
                    }
                    assert_eq!(sender == Sender::Person, theirs && !of_a_harness, "{case}");
                    match whose {
                        Whose::Session(..) => {
                            // Of the sessions that the process was named for it is the one that runs now.
                            let agent = Sender::Agent {
                                session: session(4),
                            };
                            assert_eq!(sender, agent, "{case}");
                            let page = Unsure::PageOfASession(session(1), 41);
                            assert_eq!(of_a_page, Sender::Unknown(page), "{case}");
                            for runs in [&[][..], &[session(1), session(4)]] {
                                let unsure = Unsure::OfAProcess {
                                    process: 41,
                                    named_for: session(1),
                                    runs: runs.to_vec(),
                                };
                                let sender = sender_of(told, false, known(runs));
                                assert_eq!(sender, Sender::Unknown(unsure), "{case}");
                            }
                        }
                        Whose::Untold(Untold::Bare) => {
                            let nobody = Sender::Unknown(Unsure::Bare);
                            assert_eq!((&sender, &of_a_page), (&nobody, &nobody), "{case}");
                        }
                        // With the credential of a page alone a browser of another machine may have sent it.
                        Whose::Untold(why) => {
                            let nobody = Sender::Unknown(Unsure::Untold);
                            assert_eq!(sender, nobody, "{case}");
                            let page = match (why, closed) {
                                (Untold::AnotherUsers, Some((session, process))) => {
                                    Sender::Unknown(Unsure::MayBeOfASession(session, process))
                                }
                                (Untold::AnotherUsers | Untold::Hidden, _) => Sender::Person,
                                _ => nobody,
                            };
                            assert_eq!(of_a_page, page, "{case}");
                        }
                        Whose::NoSession | Whose::Unplaced(..) => {
                            assert_eq!(sender, of_a_page, "{case}: a page alone makes nobody");
                            let may_be = closed.filter(|_| {
                                matches!(whose, Whose::Unplaced(_, Around::Empty | Around::Unread))
                            });
                            let expected = match (unheld, may_be) {
                                (Some(unheld), _) => {
                                    Sender::Unknown(Unsure::Unheld(vec![unheld], Learns::ByUse))
                                }
                                (None, Some((session, process))) => {
                                    Sender::Unknown(Unsure::MayBeOfASession(session, process))
                                }
                                (None, None) if of_a_harness => {
                                    Sender::Unknown(Unsure::BelowAHarness(7))
                                }
                                (None, None) => Sender::Person,
                            };
                            assert_eq!(sender, expected, "{case}");
                        }
                    }
                }
            }
        }
    }

    /// The refusal where nobody is named says which session is in the way, every one of them, and a way that
    /// works from where the sender stands: no page is sent to a terminal alone, nor a terminal of a session
    /// that is not known.
    #[test]
    fn a_refusal_of_a_sender_names_the_session_and_a_way_that_works() {
        let (one, two) = (session(1).to_string(), session(2).to_string());
        let of_a_process = |runs: &[SessionId]| Unsure::OfAProcess {
            process: 41,
            named_for: session(1),
            runs: runs.to_vec(),
        };
        let both = vec![session(1), session(2)];
        for (unsure, names) in [
            (
                Unsure::Unasked,
                &["did not ask who sent this, so nothing is done"][..],
            ),
            (
                Unsure::PageOfASession(session(1), 41),
                &[
                    "the process 41, which runs the session ",
                    &one,
                    "a browser that no session started",
                    "hive open --print",
                    "or end that session",
                ],
            ),
            (
                of_a_process(&[]),
                &[
                    "the process 41",
                    &one,
                    "use that session once, and then send this again",
                    "a terminal that no session started",
                    "the web UI",
                ],
            ),
            (
                of_a_process(&both),
                &[
                    "the process 41, which runs 2 live sessions",
                    &one,
                    &two,
                    "End the harness that runs there",
                    "a terminal that no session started",
                    "the web UI",
                ],
            ),
            (Unsure::Untold, &["in the web UI, which hive open opens"]),
            (
                Unsure::Bare,
                &[
                    "every script of Git Bash, its ssh, every program of Cygwin",
                    "a terminal that was opened as administrator",
                    "open the tunnel with the ssh of Windows and not with that of Git Bash",
                    "Send it again.",
                    "send it with the command hive",
                    "a terminal that no session started and that was not opened as administrator",
                    "the web UI",
                ],
            ),
            (
                Unsure::Hides(Some(41)),
                &[
                    "does not show its connections",
                    "below a harness, the process 41",
                    "a terminal that ssh opens on the machine of the daemon",
                    "end that harness",
                ],
            ),
            (
                Unsure::Hides(None),
                &[
                    "the system does not say what started",
                    "a terminal that ssh opens on the machine of the daemon",
                ],
            ),
            (
                Unsure::BelowAHarness(41),
                &[
                    "a harness started, the process 41",
                    "a terminal that no session started",
                    "a browser that no session started",
                    "by its next hook, and its agent sends this again then",
                ],
            ),
            (
                Unsure::Unheld(both, Learns::ByUse),
                &[
                    "which process runs 2 sessions",
                    &one,
                    &two,
                    "so this may come from there",
                    "use it once, and then send it again",
                ],
            ),
            (
                Unsure::Unheld(vec![session(1)], Learns::Soon),
                &[&one, "within two minutes, so send it again then"],
            ),
            (
                Unsure::MayBeOfASession(session(1), 41),
                &[
                    "the process 41 with more rights than the daemon",
                    &one,
                    "was not opened as administrator",
                    "the web UI",
                    "or end that session",
                ],
            ),
        ] {
            let Problem { error, message, .. } = unsure.refuses();
            assert_eq!(error, ErrorCode::CommandRefused, "{unsure:?}");
            for name in names {
                assert!(message.contains(name), "{unsure:?}: {name}: {message}");
            }
        }
    }

    /// What a page sends is taken where a program of another user or one that hides holds its connection, and
    /// that is said of each command, and of nothing that is refused or whose sender the system names.
    #[test]
    fn what_a_page_sends_by_a_program_that_the_system_does_not_name_is_said() {
        let stop = Persons::Command(Commanded::Stop(session(3)));
        for (asked, what) in [
            (item(), "a command on the item"),
            (
                Persons::Confirms(Confirms::Rules),
                "a confirmation of the standing rules",
            ),
            (
                Persons::Confirms(Confirms::Moves),
                "a confirmation of where a project stands",
            ),
            (Persons::Prompt(session(3)), "a prompt into the session"),
            (stop, "a stop of the session"),
        ] {
            for (why, by) in [
                (Untold::AnotherUsers, "a program of another user"),
                (Untold::Hidden, "no process shows its connection"),
            ] {
                let said = not_named(Whose::Untold(why), asked).expect("a line");
                assert!(said.contains(what) && said.contains(by), "{said}");
            }
            for whose in [
                Whose::NoSession,
                Whose::Unplaced(Untold::Gone, Around::Unread),
                Whose::Untold(Untold::Gone),
                Whose::Untold(Untold::HiddenBelow(session(1), 41)),
            ] {
                assert_eq!(not_named(whose, asked), None, "{asked:?}, {whose:?}");
            }
        }
        let hidden = Whose::Untold(Untold::Hidden);
        assert_eq!(not_named(hidden, Persons::Page), None, "no command");
    }

    #[test]
    fn a_sender_that_was_not_placed_is_said_of_a_command_and_of_nothing_else() {
        for (around, says) in [
            (Around::Silent, "its environment names no harness"),
            (
                Around::Names(41),
                "its environment names the process 41, which runs no session",
            ),
            (Around::Empty, "its environment is empty"),
            (Around::Unread, "its environment does not read"),
        ] {
            let unplaced = Whose::Unplaced(Untold::Gone, around);
            let said = not_placed(unplaced, item()).expect("a line");
            assert!(said.contains("a process above it ended"), "{said}");
            assert!(said.contains(says), "{said}");
            let prompt = Persons::Prompt(session(3));
            let said = not_placed(unplaced, prompt).expect("a line");
            assert!(
                said.contains(&format!("a prompt into the session {}", session(3))),
                "{said}"
            );
            assert!(said.contains(says), "{said}");
            for (command, named) in [
                (Commanded::Launch, "a launch of a session".to_owned()),
                (
                    Commanded::Interrupt(session(3)),
                    format!("an interrupt of the session {}", session(3)),
                ),
                (
                    Commanded::Stop(session(3)),
                    format!("a stop of the session {}", session(3)),
                ),
                (rotation(), "a rotation of the agent ".to_owned()),
                (
                    Commanded::Continue(session(3)),
                    format!("the return to the session {}", session(3)),
                ),
                (
                    Commanded::Decide(proposal()),
                    format!("a decision of the proposal {}", proposal()),
                ),
                (Commanded::SkipAccount, "a skip of an account".to_owned()),
                (
                    Commanded::OrderAccounts,
                    "a new order of the accounts".to_owned(),
                ),
            ] {
                let said = not_placed(unplaced, Persons::Command(command)).expect("a line");
                assert!(said.contains(&named), "{said}");
            }
            let said = not_placed(unplaced, Persons::Confirms(Confirms::Rules)).expect("a line");
            assert!(
                said.contains("a confirmation of the standing rules"),
                "{said}"
            );
            assert_eq!(not_placed(unplaced, Persons::Page), None);
            assert_eq!(not_placed(unplaced, Persons::Conversation), None);
        }
        for whose in [
            Whose::NoSession,
            Whose::Session(session(1), 41),
            Whose::Untold(Untold::Gone),
        ] {
            assert_eq!(not_placed(whose, item()), None, "{whose:?}");
        }
    }
}
