//! Whose an answer to an item is: a command of the inbox is the person's, and never that of the
//! processes of a session, and so are the confirmation of the standing rules, which answer for the
//! person from then on, a prompt into a session, which answers "done, awaiting you" by another door,
//! and the way to a page, which answers for the person (`docs/concepts/needs-you.md`).
//!
//! An agent runs as the person's user, so it can read the token of `api.json` and send an answer to
//! its own request as the person. So the socket asks the system, for each command of the inbox and
//! each prompt that carries that token, whose the connection is (`holder.rs`), against every process
//! that was named as the harness of a session and that still runs (`Watched::harnesses`), and the
//! hub refuses the command, `422 command_refused`, where:
//!
//! - the connection comes from the process of a session's harness, from below it, or from a process
//!   that its environment says was started below it;
//! - the system names no process that holds it;
//! - the live session that asked the item, or that the prompt goes to, is one of which the watch
//!   knows no process (`Watched::knows`), as after a start of the daemon and before the next hook of
//!   that session, where its hooks name none that can be a harness, or where the process that they
//!   named ended: no climb would find that session, so nothing tells its processes from the person's.
//!   Of a session that Hive launched, its keeper wrote which process that is, and the watch asks that
//!   record first (`watch/keepers.rs`), so that a restart refuses no prompt of the person. A
//!   confirmation of the standing rules is about no session: every live one may have written the file
//!   that declares them. So it is refused while the watch knows no process of any one of them;
//! - the climb from the sender broke off, the system does not give its environment, and a session
//!   runs whose own process the system does not show the daemon either (`Watched::closed`), as one
//!   that the person started in the terminal of an administrator. What such a session starts has more
//!   rights than the daemon too, and a program such as `timeout` of Git Bash takes it out of the tree,
//!   so then nothing tells it from the person's.
//!
//! A refusal names the process of the harness and the session that the sender is laid to, so that a
//! person who is refused sees what to blame and what to end.
//!
//! A request with the credential of a page is the person's, as only the person's browser holds it,
//! and is not asked of the system.
//!
//! So no session may come to such a credential. While steering is on, the same question stands
//! before both steps of the way to one: the making of a one-time code (`POST /v1/codes`), which the
//! token of `api.json` is enough for, and its use (`POST /v1/open`), since a session can read the
//! file that `hive open` wrote for the browser before the browser does. Each is refused,
//! `403 origin_refused`, where it comes from the processes of a session, or may come from those of
//! one with more rights than the daemon as above, and nowhere else: a browser
//! on the other side of a network of the node is held by no process that the system names. A code
//! whose use was refused is not used up, so the person's page still opens with it. The use is asked
//! about only where the code waits to be used: it needs no credential, and a program that hands in
//! any other code would make the daemon look for nothing. The questions that wait are answered by one
//! look (`holder.rs`), so none of them holds up an answer of the person.
//!
//! No question stands of a page for a session of which the watch knows no process, and none can: a
//! page is for every session, and to refuse it while one of them is not known would lock the person
//! out of all.
//!
//! # A conversation
//!
//! A route that gives the conversation of a session, which its `Serve` names
//! (`parts::Serve::the_persons`), is the person's to read. A conversation is text that no sanitizer
//! saw on its way to another model, it may hold words that steer an agent, and a session has its
//! own already. So the question stands before such a route too, with the setting steer and without
//! it, for a request with the token of `api.json`, and is judged as that of a step on the way to a
//! page is: the request is refused, `403 origin_refused`, where it comes from the processes of a
//! session, whichever conversation it asks for, or may come from those of one with more rights than
//! the daemon, and nowhere else. The door of the socket knows such a route by its `Serve`
//! (`Hub::is_the_persons`), so no other read is asked about. The person who types the command in the
//! shell of a session sends it from a process of that session, so the refusal says where to type it.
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
//! setting steer is the door's from the start of the daemon to its end. So none was given before
//! the question stood, and a daemon that would turn the setting on while it runs has to drop those
//! that it gave.
//!
//! This is a guard against an agent that answers in an ordinary way, and no wall between the
//! processes of one user. The page of the design names the ways past it (`docs/concepts/needs-you.md`,
//! Whose an answer is).

use hive_api::contract::error::{ErrorCode, Problem};
use hive_core::id::SessionId;
use hive_core::needs::NeedsYouId;

use crate::daemon::harness::Around;
use crate::daemon::holder::{Untold, Whose};

/// What of the files a confirmation is about. Whose it is is asked alike for each: every live session may have
/// written them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Confirms {
    /// The standing rules of the inbox.
    Rules,
    /// That a project moved or is gone (`defined/moves.rs`).
    Moves,
}

impl Confirms {
    /// What the person confirms.
    fn what(self) -> &'static str {
        match self {
            Self::Rules => "the standing rules",
            Self::Moves => "where a project stands",
        }
    }

    /// How else than from that terminal it is confirmed, where there is another way.
    fn or_the_page(self) -> &'static str {
        match self {
            Self::Rules => ", or in the web UI, which hive open opens there",
            Self::Moves => "",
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
    /// A prompt into a session.
    Prompt(SessionId),
    /// The making of a one-time code, the first step on the way to the credential of a page.
    Code,
    /// The use of one, the second step.
    Page,
    /// The reading of the conversation of a session.
    Conversation,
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
    /// It is a prompt, and comes from the processes of this session, as an answer does.
    PromptOfASession(SessionId, u32),
    /// It is a prompt, and the system names no process that sent it.
    PromptUntold,
    /// It is a prompt, and the watch knows no process of this live session, to which it goes.
    PromptedUnheld(SessionId),
    /// It is a prompt, and may come from the processes of a session whose harness runs as the process
    /// of this id with more rights than the daemon.
    PromptMayBeOfASession(SessionId, u32),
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
            Self::ConversationOfASession(session, process) => (
                ErrorCode::OriginRefused,
                format!(
                    "Only the person reads a conversation, and this request comes from a process of a session: it belongs to the process {process}, which runs the session {session}. If you typed the command in the shell of that session yourself, run it in a terminal that no session started, or open the conversation in the web UI, which hive open opens there."
                ),
            ),
            Self::ConversationMayBeOfASession(session, process) => (
                ErrorCode::OriginRefused,
                format!(
                    "Only the person reads a conversation, and the system does not say what started the program that asks for it. It may be the session {session}, which runs as the process {process} with more rights than the daemon. Type the same command by itself in a terminal that no session started, with no other program around it, or open the conversation in the web UI, which hive open opens there, or end that session."
                ),
            ),
            Self::OfASession(session, process) => (
                ErrorCode::CommandRefused,
                format!(
                    "The answer comes from a process of a session, and only the person answers an item: it belongs to the process {process}, which runs the session {session}. Answer it in a terminal that no session started, or in the web UI, which hive open opens there, or end that session."
                ),
            ),
            Self::Untold => (
                ErrorCode::CommandRefused,
                "The system names no process that sent the answer, so it may be a session's: answer it in the web UI, which hive open opens.".to_owned(),
            ),
            Self::AskerUnheld(session) => (
                ErrorCode::CommandRefused,
                format!(
                    "The daemon does not know which process runs the session {session}, which asked, so the answer may be its own: answer it in the web UI, which hive open opens."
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
                    Confirms::Moves => "The system names no process that sent the confirmation, so it may be a session's: confirm it once no session runs.",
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
                        Confirms::Moves => "end that session and confirm it then",
                    }
                ),
            ),
            Self::ConfirmsMayBeOfASession(of, session, process) => (
                ErrorCode::CommandRefused,
                format!(
                    "The system does not say what started the program that sent the confirmation. It may be the session {session}, which runs as the process {process} with more rights than the daemon. Type the same command by itself in a terminal that no session started, with no other program around it{}.",
                    of.or_the_page()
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
                    "The daemon does not know which process runs the session {session}, to which the prompt goes, so the prompt may be its own: send it in the web UI, which hive open opens."
                ),
            ),
            Self::PromptMayBeOfASession(session, process) => (
                ErrorCode::CommandRefused,
                format!(
                    "The system does not say what started the program that sent the prompt. It may be the session {session}, which runs as the process {process} with more rights than the daemon. Type the same command by itself in a terminal that no session started and that was not opened as administrator, with no other program around it, or send it in the web UI, which hive open opens there."
                ),
            ),
        };
        Problem::new(code, says)
    }
}

/// Why a request for `asked`, which only the person does, is not taken as the person's, or `None`
/// where it is: `whose` its connection is, the live session that asked the item that it is about, or
/// into which it is a prompt, or any one where it confirms the standing rules, where the watch knows
/// no process of that session, `unheld`, and a session whose harness runs with more rights than the
/// daemon, with the id of its process, where there is one, `closed`.
pub fn not_the_persons(
    whose: Whose,
    asked: Persons,
    unheld: Option<SessionId>,
    closed: Option<(SessionId, u32)>,
) -> Option<NotThePersons> {
    // What the system places nowhere and gives no environment of may be that session's.
    let closed = closed.filter(|_| matches!(whose, Whose::Unplaced(_, Around::Unread)));
    match (asked, whose) {
        (Persons::Code | Persons::Page, Whose::Session(session, process)) => {
            Some(NotThePersons::PageOfASession(session, process))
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
        (Persons::Prompt(_), Whose::Session(session, process)) => {
            Some(NotThePersons::PromptOfASession(session, process))
        }
        (Persons::Prompt(_), Whose::Untold(_)) => Some(NotThePersons::PromptUntold),
        (Persons::Prompt(_), Whose::NoSession | Whose::Unplaced(..)) => (unheld
            .map(NotThePersons::PromptedUnheld))
        .or_else(|| {
            closed.map(|(session, process)| NotThePersons::PromptMayBeOfASession(session, process))
        }),
    }
}

/// What the diagnostics say of a command of the inbox, or of a prompt, that is taken as the person's
/// and whose sender was not placed (the module doc, The person is not locked out), or `None` where it
/// was placed.
pub fn not_placed(whose: Whose, asked: Persons) -> Option<String> {
    let Whose::Unplaced(why, around) = whose else {
        return None;
    };
    let what = match asked {
        Persons::Item(item) => format!("a command on the item {item}"),
        Persons::Confirms(of) => format!("a confirmation of {}", of.what()),
        Persons::Prompt(session) => format!("a prompt into the session {session}"),
        Persons::Code | Persons::Page | Persons::Conversation => return None,
    };
    let why = match why {
        Untold::Gone => "a process above it ended",
        Untold::Refused => "the system does not say what stands above it",
        Untold::Unanswered => "the question of what stands above it failed",
    };
    let around = match around {
        Around::Silent => "its environment names no harness".to_owned(),
        Around::Names(process) => {
            format!("its environment names the process {process}, which runs no session")
        }
        Around::Unread => "its environment does not read".to_owned(),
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
                NotThePersons::AskerUnheld(session(1)),
                ErrorCode::CommandRefused,
                &[
                    "in the web UI, which hive open opens",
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
                    "Type the same command by itself in a terminal that no session started",
                    "no other program around it",
                    "in the web UI, which hive open opens",
                    "the process 41 with more rights than the daemon",
                    session(1).to_string().as_str(),
                ],
                None,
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
                Persons::Prompt(session(2)),
                NotThePersons::PromptOfASession(session(1), 41),
                NotThePersons::PromptUntold,
                NotThePersons::PromptedUnheld(session(2)),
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

    /// While a session runs with more rights than the daemon, a sender that was not placed and whose
    /// environment does not read may be its own, and is refused what only the person does. One of
    /// which the environment reads is taken, and so is one whose climb came to its end. Where no
    /// such session runs, nothing that does not read refuses anybody.
    #[test]
    fn a_sender_that_may_be_a_session_with_more_rights_is_refused_while_that_one_runs() {
        let (closed, unheld) = (Some((session(1), 41)), Some(session(2)));
        let arounds = [Around::Silent, Around::Names(7), Around::Unread];
        for (asked, may_be) in [
            (item(), NotThePersons::MayBeOfASession(session(1), 41)),
            (
                Persons::Confirms(Confirms::Rules),
                NotThePersons::ConfirmsMayBeOfASession(Confirms::Rules, session(1), 41),
            ),
            (
                Persons::Prompt(session(2)),
                NotThePersons::PromptMayBeOfASession(session(1), 41),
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
                    let refused = (around == Around::Unread).then_some(may_be);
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
                Persons::Prompt(session(2)),
                NotThePersons::PromptedUnheld(session(2)),
            ),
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

    #[test]
    fn a_page_and_a_conversation_are_refused_to_a_session_alone() {
        let of_a_page = NotThePersons::PageOfASession(session(1), 41);
        let of_a_conversation = NotThePersons::ConversationOfASession(session(1), 41);
        for (step, refused) in [
            (Persons::Code, of_a_page),
            (Persons::Page, of_a_page),
            (Persons::Conversation, of_a_conversation),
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
                assert_eq!(judged(Whose::Untold(why)), None, "{step:?}, {why:?}");
            }
        }
    }

    #[test]
    fn a_sender_that_was_not_placed_is_said_of_a_command_and_of_nothing_else() {
        for (around, says) in [
            (Around::Silent, "its environment names no harness"),
            (
                Around::Names(41),
                "its environment names the process 41, which runs no session",
            ),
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
