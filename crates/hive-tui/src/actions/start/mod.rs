//! The form that starts a new session from the terminal UI (B38), with the words of `hive steer launch`.
//!
//! `n` opens it. It takes the project, the folder, the tier and the brief of a launch, `POST /v1/sessions`.
//!
//! - **The project** is that of the marked row at first. The arrows left and right go to the next one, and
//!   letters narrow them to the paths that hold these letters. The project for unfiled work is none of them
//!   ([`UNFILED`]), and on a marked row of it none is chosen at first.
//! - **The folder** may stay empty: the daemon then takes the only one that the project has on its node, and
//!   refuses the launch where it has several. A folder that is typed goes as the id of its workspace, which is
//!   made of the node and the path ([`Folder::workspace`]), so the path is written whole, as the project file
//!   names it.
//! - **The tier** may stay with the router.
//! - **The brief** takes several lines, as a prompt does.
//!
//! Enter in the brief asks once more, and a second Enter sends, once it rests for longer than any keyboard waits
//! before it repeats a key that is held. A paste that comes as keys into the brief goes in whole, its line feeds
//! and tabs too, also where one of these is its first key. The project and the tier stay as they are under one,
//! and the folder takes its first line.
//!
//! The form stays until the daemon answered: after a refusal it says why. What was written stands there again
//! when it is opened later, until the daemon recorded a launch of it, also one whose form was closed meanwhile.
//! A launch that has no answer yet is not sent again, and one of which nobody knows whether the daemon took it
//! goes out again only after the form said so and where to look.
//!
//! Once the daemon recorded a launch, its events are read for the decision of the router. Where a budget lowered the
//! tier, a line says so under the name of the launch ([`became`]), and where nobody can say, that is said. Where the
//! decision names an account of the person's list, the accounts are read once as well, and the same line says of one
//! that pays by an API key that each request costs money there, and what is counted there today. They are read
//! again each time that something happens until the session started. Where it did not, that stands in the place of what
//! was said of the launch before. What the launch was sent with is kept beside the form: one that is opened with
//! nothing written holds it, and one that stands open is changed by the person alone, who swaps the two with ctrl+t.

pub mod became;

use became::Stands;

use core::cell::RefCell;
use std::collections::BTreeSet;

use hive_api::contract::command::Accepted;
use hive_api::contract::launch::LaunchBody;
use hive_api::contract::live::EventPage;
use hive_api::contract::views::{AccountPage, Installation, ProjectView};
use hive_core::account::AccountKind;
use hive_core::event::EventId;
use hive_core::id::{NodeId, ProjectId, SessionId};
use hive_core::place::Folder;
use hive_core::placement::{AccountRef, Tier};
use hive_core::time::Timestamp;
use serde_json::Value;

use super::chat::{HELD_MS, PROMPT_MOST, Pace, is_too_long, question, text::Text};
use super::inbox::hints;
use crate::cockpit::Undone;
use crate::draw::layout::{most_width_of, wrap};
use crate::extend::{Ask, Panel, PanelStep, Said};
use crate::load::Asked;
use crate::page::Page;
use crate::page::needs::plain;
use crate::page::words;
use crate::view::Selected;
use crate::view::keys::Key;

/// The tiers in the order in which the keys go through them, each as the files write it. The first one leaves the
/// tier to the router.
const TIERS: [(Option<Tier>, &str); 6] = [
    (None, "(as the rules of the project say)"),
    (Some(Tier::Deep), "deep"),
    (Some(Tier::Standard), "standard"),
    (Some(Tier::Fast), "fast"),
    (Some(Tier::Bulk), "bulk"),
    (Some(Tier::Max), "max"),
];

/// The rows of the brief that are in sight.
const ROWS: usize = 6;

/// Those beside a sentence of the form, which has to be whole in a window of 20 rows with them.
const ROWS_BESIDE: usize = 3;

/// The routes that the form reads, one after the other.
const PROJECTS: &str = "/v1/projects";
const INSTALLATION: &str = "/v1/installation";

/// The route of the accounts, which is read where a launch goes onto one of the list.
const ACCOUNTS: &str = "/v1/accounts";

/// The path of the project in which the home files the work of a folder that no project file declares. No session
/// is launched there, since a launch takes a folder that a project file declares.
pub const UNFILED: &str = "unfiled";

/// The projects in which a session can be launched, by their paths. A person may give a project of their own the
/// path of the one for unfiled work. No answer says then which is which, so both stay.
fn launchable(projects: Vec<ProjectView>) -> Vec<(String, ProjectId)> {
    let unfiled = projects.iter().filter(|view| view.path == UNFILED);
    let is_told = unfiled.count() == 1;
    let mut left: Vec<_> = (projects.into_iter())
        .filter(|view| !(is_told && view.path == UNFILED))
        .map(|view| (view.path, view.project.id))
        .collect();
    left.sort();
    left
}

/// The sentences of the form, in the words of the command line where that says the same.
pub mod says {
    /// The brief holds nothing.
    pub const EMPTY: &str = "The brief is empty.";
    /// The daemon recorded the launch.
    pub const LAUNCHED: &str = "The launch is recorded, and the daemon now starts the session. It comes into RUNS: mark it there, and c opens its conversation.";
    /// It goes to the daemon.
    pub const SENDING: &str = "Sending the launch.";
    /// Before a launch is sent.
    pub const WORKS: &str = "It works there by itself, and asks you in the inbox where it needs a permission. A budget can lower its tier or refuse it. Where none holds it, only you stop what it spends.";
    /// The folder is no path.
    pub const NO_FOLDER: &str =
        "The folder is not a whole path. Write it as the project file names it, or leave it empty.";
    /// The node of a folder was not read yet.
    pub const NO_NODE: &str = "Hive does not know its node yet, so it cannot name the folder to the daemon. Try again in a moment, or leave the folder empty.";
    /// No project is chosen, or the projects were not read yet.
    pub const NO_PROJECT: &str = "No project is chosen.";
    /// The home names no project.
    pub const NO_PROJECT_YET: &str = "No project is named yet. The file projects/<name>/project.toml in the home of Hive names one, with its folder as the path of a [[workspace]]. hive check gives the id for it.";
    /// The project of what was written is gone.
    pub const PROJECT_LEFT: &str =
        "The project that this was written for is not in the list. Choose one.";
    /// A paste came as keys into the project or the tier, which take none.
    pub const PASTE_THERE: &str =
        "A paste goes into the brief. Go there with tab, and paste it there. Nothing changed here.";
    /// A paste of several lines came as keys into the folder.
    pub const ONE_LINE: &str =
        "Only the brief takes a paste of several lines. Go there with tab, and paste it there.";
    /// What stands in the form was sent from a form that was closed since.
    pub const UNDER_WAY: &str =
        "This launch was sent and has no answer yet, so it is not sent again.";
    /// It was recorded while the form was open again.
    pub const RECORDED: &str = "This launch is recorded, and its session comes into RUNS. Change something to launch another one, or close the form with esc.";
    /// Nobody knows what became of it.
    pub const MAY_STAND: &str = "Nobody knows whether the daemon took the launch. Look for a new session in RUNS, and again after some seconds, before you launch once more: a second launch would be a second session on the same files.";

    /// The event of the launch did not say which session it is, so nobody can ask what the router decided for it.
    pub const TIER_NOT_KNOWN: &str = "It is not known whether a budget lowered the tier. hive why says what the new session runs on.";

    /// The start of a launch failed, said in a form that is open: the page and what stands on it are behind it.
    pub const EARLIER_FAILED: &str =
        "An earlier launch did not start: see logs/daemon.log in the home of Hive.";
    /// What a launch was sent with that did not start, or what was swapped for it, is kept beside this form.
    pub const BESIDE: &str = "Another brief of yours waits: ctrl+t swaps the two.";

    /// The launch has no answer, and what came in its place.
    pub fn not_known(why: &str) -> String {
        format!("{MAY_STAND} What you wrote stays in the form. No answer came: {why}")
    }

    /// Nothing of the launch went out.
    pub fn not_sent(why: &str) -> String {
        format!("Not sent: {why}. What you wrote stays in the form.")
    }

    /// The brief is too long to be sent.
    pub fn too_long() -> String {
        format!(
            "The brief is longer than {} KiB, the most that is sent at once. Put it into a file of the folder, and name that file in the brief.",
            super::PROMPT_MOST / 1024
        )
    }

    /// How a refusal begins while steer is off.
    pub const STEER_IS_OFF: &str = "The setting steer of the installation is off";

    /// The daemon refused the launch. Where steer is off, the person hears how they turn it on.
    pub fn not_launched(why: &str) -> String {
        let is_off = why.starts_with(STEER_IS_OFF);
        let on = if is_off {
            " You turn it on with hive steer on, in a terminal."
        } else {
            ""
        };
        format!("Not launched. {why}{on}")
    }
}

/// What the person wrote, which outlives the form.
#[derive(Clone, Default)]
struct Draft {
    project: Option<ProjectId>,
    folder: Text,
    tier: usize,
    brief: Text,
    /// Whether the start of a launch of it failed, and it was not launched since.
    failed: bool,
}

impl Draft {
    /// Whether something was written that a launch would carry.
    fn is_written(&self) -> bool {
        !self.brief.is_blank() || !self.folder.is_blank()
    }

    /// Whether a launch of the other one is a launch of the same.
    fn is(&self, other: &Self) -> bool {
        (self.project, self.tier) == (other.project, other.tier)
            && self.folder.as_str().trim() == other.folder.as_str().trim()
            && self.brief.as_str() == other.brief.as_str()
    }
}

/// A launch that was sent, which outlives the form too.
struct Sent {
    /// The name of its call, which no other launch of this terminal has.
    what: String,
    draft: Draft,
    /// Whether its question said that an earlier launch may stand.
    warned: bool,
    end: End,
}

/// What became of a launch that was sent.
#[derive(Clone, PartialEq, Eq, Debug)]
enum End {
    UnderWay,
    Recorded,
    /// The daemon may have taken it.
    NotKnown,
    /// The daemon did not take it, with what is said of that.
    NotTaken(String),
}

thread_local! {
    /// What was written in the form that was left last. The cockpit hands every key on one thread.
    static DRAFT: RefCell<Draft> = RefCell::default();
    /// What waits beside the form: what a launch was sent with whose start failed, and what the person swapped for it.
    static BESIDE: RefCell<Vec<Draft>> = const { RefCell::new(Vec::new()) };
    /// The launches that were sent, the last one last.
    static SENT: RefCell<Vec<Sent>> = const { RefCell::new(Vec::new()) };
    /// The names that the launches of this terminal had. What was said of one may still stand under its name, and goes
    /// where the start of another one of that name fails.
    static NAMED: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
    /// The launches that the daemon recorded and of which it is asked what became of them, the one that was asked of
    /// last behind the others.
    static ASKED_OF: RefCell<Vec<Recorded>> = const { RefCell::new(Vec::new()) };
}

/// A launch that the daemon recorded, until its session started or did not.
struct Recorded {
    /// The name of its call.
    what: String,
    event: EventId,
    /// What it was sent with.
    draft: Draft,
    /// The session, once its event was read.
    session: Option<SessionId>,
    /// Whether nothing more is said of its tier: the decision was read, or the daemon gave an answer that does not say
    /// it. What is said of it once is never taken back by a later sentence.
    tier_told: bool,
    /// Whether an answer is under way.
    asked: bool,
    /// The account of the list that it was placed on, until it is read how that one pays.
    on: Option<On>,
}

/// The account of a launch, until the accounts are read.
struct On {
    account: AccountRef,
    /// What is said of its tier, which goes into one line with who pays.
    tier: Option<String>,
    /// Whether the session started, so that nothing more is read of it.
    started: bool,
}

/// What is said of who pays on `account`, where that is an API key by the accounts of `page`.
fn who_pays(page: &AccountPage, account: &AccountRef) -> Option<String> {
    let view = page.items.iter().find(|one| one.reference == *account)?;
    let listed = view.account.as_ref();
    let listed = listed.filter(|one| one.kind == AccountKind::Api)?;
    Some(format!(
        "{} {} is counted there today.",
        became::pays(&plain(listed.name.as_str())),
        words::money(&view.today)
    ))
}

/// Hears which event records the call of a launch.
pub(super) fn recorded(what: &str, accepted: &Accepted) {
    let is = |sent: &&Sent| sent.what == what && sent.end == End::UnderWay;
    let draft = SENT.with_borrow(|sent| sent.iter().find(is).map(|sent| sent.draft.clone()));
    if let Some(draft) = draft {
        ASKED_OF.with_borrow_mut(|all| {
            all.push(Recorded {
                what: what.to_owned(),
                event: accepted.event,
                draft,
                session: None,
                tier_told: false,
                asked: false,
                on: None,
            });
        });
    }
}

/// Keeps what was written beside the form, once.
fn keeps_beside(draft: Draft) {
    BESIDE.with_borrow_mut(
        |beside| match beside.iter_mut().find(|other| other.is(&draft)) {
            Some(other) => other.failed |= draft.failed,
            None => beside.push(draft),
        },
    );
}

/// Whether the daemon answered a read, so that the same read would say no more. One that it was too busy for, or that
/// did not reach it, is no answer.
fn is_answer(answer: &Result<Vec<u8>, Asked>) -> bool {
    match answer {
        Ok(_) => true,
        Err(Asked::Refused { status, .. }) => *status < 500,
        Err(_) => false,
    }
}

/// The route to read next of a launch that was recorded: its event, which names the session, then what became of
/// that session, and the accounts where one of the list takes it.
pub(super) fn reads() -> Option<String> {
    ASKED_OF.with_borrow_mut(|all| {
        let one = all.iter_mut().find(|one| !one.asked)?;
        one.asked = true;
        Some(match one.session {
            None => format!("/v1/events/{}", one.event),
            Some(_) if one.on.is_some() => ACCOUNTS.to_owned(),
            Some(session) => format!(
                "/v1/events?session={session}&kind={}&limit=100",
                became::KINDS
            ),
        })
    })
}

/// Takes the answer to the route that was read last. Gives what is said of the launch: that a budget lowered its tier,
/// or that the daemon does not say whether one did, one of the two and once, who pays where that is an API key, in the
/// same line, and that its session did not start. What it
/// was sent with then waits beside the form, unless somebody stopped the session. A read without an answer is made again
/// as something happens, and nothing is said of it.
pub(super) fn read(answer: Result<Vec<u8>, Asked>) -> Option<Said> {
    ASKED_OF.with_borrow_mut(|all| {
        let at = all.iter().position(|one| one.asked)?;
        let mut one = all.remove(at);
        one.asked = false;
        let what = one.what.clone();
        let is_answered = is_answer(&answer);
        let body = answer.ok();
        let Some(session) = one.session else {
            let event = body.and_then(|body| serde_json::from_slice::<Value>(&body).ok());
            one.session = event.and_then(|event| {
                let session = event["item"]["event"]["session"].as_str()?;
                session.parse().ok()
            });
            // An answer that names no session never names one.
            let is_unnamed = one.session.is_none() && is_answered;
            if !is_unnamed {
                all.push(one);
            }
            let said = says::TIER_NOT_KNOWN.to_owned();
            return is_unnamed.then_some(Said { what, said });
        };
        if let Some(on) = one.on.take_if(|_| is_answered) {
            let page = body.and_then(|body| serde_json::from_slice::<AccountPage>(&body).ok());
            let pays = page.and_then(|page| who_pays(&page, &on.account));
            if !on.started {
                all.push(one);
            }
            let said: Vec<String> = on.tier.into_iter().chain(pays).collect();
            let said = said.join(" ");
            return (!said.is_empty()).then_some(Said { what, said });
        }
        if one.on.is_some() {
            all.push(one);
            return None;
        }
        let page = body.and_then(|body| serde_json::from_slice::<EventPage>(&body).ok());
        let stands = page.as_ref().map(Stands::of);
        if let Some(said) = stands.as_ref().and_then(Stands::failed) {
            // What was written may be launched again, also from a form that still stands open with it.
            SENT.with_borrow_mut(|sent| sent.retain(|sent| sent.what != what));
            let said = if said == became::NOT_STARTED {
                one.draft.failed = true;
                keeps_beside(one.draft);
                format!("{said} {}", became::GIVEN_BACK)
            } else {
                said.to_owned()
            };
            return Some(Said { what, said });
        }
        let said = match &stands {
            _ if one.tier_told => None,
            None => is_answered.then(|| became::not_told(session)),
            Some(stands) => stands.decided.as_ref().and_then(|chosen| {
                let runs = became::dial(&chosen.model, chosen.effort.as_ref(), plain);
                became::lowered(session, chosen, &runs, "")
            }),
        };
        let started = stands.as_ref().is_some_and(|stands| stands.started);
        let account = stands.and_then(|stands| stands.decided?.account);
        let listed = account.filter(|on| !one.tier_told && matches!(on, AccountRef::Listed { .. }));
        one.tier_told |= is_answered;
        if let Some(account) = listed {
            one.on = Some(On {
                account,
                tier: said,
                started,
            });
            all.push(one);
            return None;
        }
        if !started {
            all.push(one);
        }
        said.map(|said| Said { what, said })
    })
}

/// Whether `said` says that the session of a launch never started, which stood as one that starts before.
pub(super) fn has_failed(said: &Said) -> bool {
    [became::NOT_STARTED, became::STOPPED]
        .iter()
        .any(|failed| said.said.starts_with(failed))
}

/// Hears how the call of a launch ended, also with the form closed. Gives what is said of it, or `None` for a call
/// that is none and for the words that the cockpit has for a refusal.
pub(super) fn answered(what: &str, answer: &Result<(), Undone>) -> Option<String> {
    SENT.with_borrow_mut(|sent| {
        let at = (sent.iter()).position(|sent| sent.what == what && sent.end == End::UnderWay)?;
        let (end, said) = match answer {
            Ok(()) => (End::Recorded, Some(says::LAUNCHED.to_owned())),
            Err(Undone::NotKnown(why)) => (End::NotKnown, Some(says::not_known(why))),
            Err(Undone::NotSent(why)) => {
                let said = says::not_sent(why);
                (End::NotTaken(plain(&said)), Some(said))
            }
            Err(Undone::Refused(_, why) | Undone::Conflict(why)) => {
                (End::NotTaken(says::not_launched(&plain(why))), None)
            }
        };
        sent[at].end = end;
        if sent[at].end == End::Recorded {
            // What was written has its session.
            DRAFT.with_borrow_mut(|kept| {
                if kept.is(&sent[at].draft) {
                    *kept = Draft::default();
                }
            });
            BESIDE.with_borrow_mut(|beside| beside.retain(|kept| !kept.is(&sent[at].draft)));
            // The person launched it knowing of the earlier ones that may stand, so these are asked of no more.
            if sent[at].warned {
                let project = sent[at].draft.project;
                let later = sent.split_off(at);
                sent.retain(|other| other.end != End::NotKnown || other.draft.project != project);
                sent.extend(later);
            }
        }
        said
    })
}

/// Where a brief stands that was not sent, if there is one. One that is under way is a call without an answer.
pub(super) fn holds_words() -> Option<&'static str> {
    let holds = |kept: &Draft| {
        let is_under_way = |sent: &Sent| sent.end == End::UnderWay && sent.draft.is(kept);
        !kept.brief.is_blank() && !SENT.with_borrow(|sent| sent.iter().any(is_under_way))
    };
    let is_held = DRAFT.with_borrow(holds) || BESIDE.with_borrow(|all| all.iter().any(holds));
    is_held.then_some("for a new session")
}

/// The parts of the form in their order.
const PARTS: [Part; 4] = [Part::Project, Part::Folder, Part::Tier, Part::Brief];

/// A part of the form.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    Project,
    Folder,
    Tier,
    Brief,
}

/// The form.
pub struct Start {
    draft: Draft,
    part: Part,
    /// The path of the project of the marked row.
    marked: Option<String>,
    /// The projects by their paths, or why they were not read. `None` until the answer.
    projects: Option<Result<Vec<(String, ProjectId)>, String>>,
    /// The letters that narrow the projects.
    narrowed: String,
    /// Whether a project is chosen without the person: only while nothing is written for one.
    picks: bool,
    node: Option<NodeId>,
    /// Whether the installation was not read, so that it is read again.
    fails: bool,
    /// The route to read next.
    reads: Option<&'static str>,
    /// Whether Enter sends now.
    asks: bool,
    pace: Pace,
    /// When the key that comes now was read.
    read_at: Option<Timestamp>,
    /// Whether that key came at once with the one before it, as those of a paste.
    at_once: bool,
    /// The project, the letters that narrow and the tier from before the last letter that came alone: it may be
    /// the first one of a paste, which changes none of them.
    before: (Option<ProjectId>, String, usize),
    /// When the last Enter was read.
    entered: Option<Timestamp>,
    /// Whether the Enter that comes now may be the one before it, still held down.
    is_held: bool,
    /// What the last key is in the brief, where it left the brief: it may be the first key of a paste.
    left: Option<&'static str>,
    sending: bool,
    held: Option<String>,
}

impl Start {
    /// The form, with the project of the marked row.
    pub fn new(selected: Option<&Selected>, page: &Page) -> Self {
        let run = selected.and_then(|selected| match selected {
            Selected::NeedsYou(need) => (page.needs_you.iter())
                .find(|row| row.need == *need)
                .and_then(|row| row.run),
            row => row.run(),
        });
        let marked = run.and_then(|run| page.runs.iter().find(|block| block.run == run));
        let mut draft = DRAFT.with_borrow(Clone::clone);
        if !draft.is_written() {
            // What waits beside the form goes into one in which nothing is written, the first one first.
            draft = BESIDE.with_borrow_mut(|beside| {
                let first = (!beside.is_empty()).then(|| beside.remove(0));
                first.unwrap_or_default()
            });
            DRAFT.set(draft.clone());
        }
        // A project stays with what was written for it. Where nothing was, that of the marked row counts.
        let picks = !draft.is_written();
        // What was said of these was said by the form before.
        SENT.with_borrow_mut(|sent| {
            sent.retain(|sent| matches!(sent.end, End::UnderWay | End::NotKnown));
        });
        Self {
            before: (draft.project, String::new(), draft.tier),
            draft,
            part: Part::Project,
            marked: marked.map(|block| block.row.project.clone()),
            projects: None,
            narrowed: String::new(),
            picks,
            node: None,
            fails: false,
            reads: Some(PROJECTS),
            asks: false,
            pace: Pace::default(),
            read_at: None,
            at_once: false,
            entered: None,
            is_held: false,
            left: None,
            sending: false,
            held: None,
        }
    }

    /// The place of the first of those that wait beside this form and are another brief than the one in it.
    fn beside(&self) -> Option<usize> {
        let is_other = |other: &Draft| !other.is(&self.draft);
        BESIDE.with_borrow(|beside| beside.iter().position(is_other))
    }

    /// Takes out of what waits beside the form what stands in it, which is not kept twice.
    fn takes_own(&mut self) {
        BESIDE.with_borrow_mut(|beside| {
            if let Some(at) = beside.iter().position(|other| other.is(&self.draft)) {
                self.draft.failed |= beside.remove(at).failed;
            }
        });
    }

    /// What the form says while it takes keys: that the start of what it holds or of what waits beside it failed, and
    /// that another brief waits.
    fn of_beside(&self) -> String {
        if self.sending || self.asks {
            return String::new();
        }
        let has_failed =
            self.draft.failed || BESIDE.with_borrow(|beside| beside.iter().any(|one| one.failed));
        let says = [
            has_failed.then_some(says::EARLIER_FAILED),
            self.beside().map(|_| says::BESIDE),
        ];
        let says: Vec<&str> = says.into_iter().flatten().collect();
        says.join(" ")
    }

    /// Takes what waits beside the form, and keeps what was written here in its place, unless that has its session.
    fn swaps(&mut self) {
        let Some(at) = self.beside() else { return };
        let is_kept = self.draft.is_written() && self.sent() != Some(End::Recorded);
        let other = BESIDE.with_borrow_mut(|beside| beside.remove(at));
        let mine = core::mem::replace(&mut self.draft, other);
        if is_kept {
            keeps_beside(mine);
        }
        // It was written for its project, and the letters were typed for another one.
        self.picks = false;
        self.narrowed.clear();
    }

    /// The projects whose path holds the letters that were typed.
    fn projects(&self) -> Vec<&(String, ProjectId)> {
        self.projects_with(&self.narrowed)
    }

    /// The projects whose path holds these letters.
    fn projects_with(&self, letters: &str) -> Vec<&(String, ProjectId)> {
        let all = self.projects.as_ref().and_then(|read| read.as_ref().ok());
        let holds = |path: &str| path.to_lowercase().contains(&letters.to_lowercase());
        let all = all.map(Vec::as_slice).unwrap_or_default();
        all.iter().filter(|(path, _)| holds(path)).collect()
    }

    /// The project that is chosen without the person among those with these letters: that of the marked row, else
    /// the first one. Where the marked row is of a project that is not offered, none is chosen before the person
    /// writes a letter or presses an arrow, since the first of the list has nothing to do with what they look at.
    fn first_with(&self, letters: &str) -> Option<ProjectId> {
        let left = self.projects_with(letters);
        let is_offered = |marked: &String| left.iter().any(|(path, _)| path == marked);
        if letters.is_empty() && !self.marked.as_ref().is_none_or(is_offered) {
            return None;
        }
        let of = |(path, _): &&&(String, ProjectId)| Some(path) == self.marked.as_ref();
        let first = left.iter().find(of).or(left.first());
        first.map(|(_, id)| *id)
    }

    /// The path of the chosen project.
    fn project(&self) -> Option<&str> {
        let chosen = self.draft.project?;
        let all = self.projects.as_ref()?.as_ref().ok()?;
        let of = |(_, id): &&(String, ProjectId)| *id == chosen;
        all.iter().find(of).map(|(path, _)| path.as_str())
    }

    /// Goes to the next project of those that the letters leave, or to the one before.
    fn next_project(&mut self, on: bool) {
        let left = self.projects();
        let at = left
            .iter()
            .position(|(_, id)| Some(*id) == self.draft.project);
        let next = match (at, on) {
            (None, _) => 0,
            (Some(at), true) => (at + 1) % left.len().max(1),
            (Some(at), false) => at.checked_sub(1).unwrap_or(left.len().saturating_sub(1)),
        };
        if let Some((_, id)) = left.get(next) {
            self.draft.project = Some(*id);
        }
    }

    /// Goes to the part after this one, or to the one before.
    fn next_part(&mut self, on: bool) {
        let at = PARTS
            .iter()
            .position(|part| *part == self.part)
            .unwrap_or(0);
        let next = if on { at + 1 } else { at + PARTS.len() - 1 };
        self.part = PARTS[next % PARTS.len()];
    }

    /// What became of the last launch that was sent of what stands in the form.
    fn sent(&self) -> Option<End> {
        let same = |sent: &&Sent| sent.draft.is(&self.draft);
        SENT.with_borrow(|sent| sent.iter().rev().find(same).map(|sent| sent.end.clone()))
    }

    /// Whether nobody knows what became of a launch to the project that stands in the form, of this brief or of
    /// another one: its session would work on the same files.
    fn may_stand(&self) -> bool {
        let is_open =
            |sent: &Sent| sent.end == End::NotKnown && sent.draft.project == self.draft.project;
        SENT.with_borrow(|sent| sent.iter().any(is_open))
    }

    /// Says why a launch does not go. What became of the launch that stands in the form is said by the form as
    /// long as it holds, so it is not kept as a sentence that its answer would leave behind.
    fn not_asked(&mut self, why: String) {
        let is_said = matches!(self.sent(), Some(End::UnderWay | End::Recorded));
        self.held = (!is_said).then_some(why);
    }

    /// The call of the launch, or why it does not go.
    fn ask(&self) -> Result<Ask, String> {
        match self.sent() {
            Some(End::UnderWay) => return Err(says::UNDER_WAY.to_owned()),
            Some(End::Recorded) => return Err(says::RECORDED.to_owned()),
            Some(End::NotKnown | End::NotTaken(_)) | None => {}
        }
        let (Some(project), Some(path)) = (self.draft.project, self.project()) else {
            return Err(says::NO_PROJECT.to_owned());
        };
        if self.draft.brief.is_blank() {
            return Err(says::EMPTY.to_owned());
        }
        if is_too_long(self.draft.brief.as_str()) {
            return Err(says::too_long());
        }
        let folder = self.draft.folder.as_str().trim();
        let workspace = if folder.is_empty() {
            None
        } else {
            let folder = Some(folder).filter(|folder| is_whole(folder));
            let folder = folder.and_then(|folder| Folder::new(folder).ok());
            let folder = folder.ok_or_else(|| says::NO_FOLDER.to_owned())?;
            let node = self.node.ok_or_else(|| says::NO_NODE.to_owned())?;
            Some(folder.workspace(node))
        };
        let brief = self.draft.brief.as_str().to_owned();
        let body = LaunchBody {
            workspace,
            tier: TIERS[self.draft.tier].0,
            ..LaunchBody::new(project, brief)
        };
        // Its end is heard by this name, and what became of it is said under it, so no other launch of this terminal
        // has it.
        let name = format!("launch of a session in {path}");
        let mut what = name.clone();
        NAMED.with_borrow(|named| {
            for n in 2.. {
                if !named.contains(&what) {
                    break;
                }
                what = format!("{name} ({n})");
            }
        });
        Ok(Ask {
            what,
            method: "POST",
            target: "/v1/sessions".to_owned(),
            body: serde_json::to_vec(&body).unwrap_or_default(),
        })
    }

    /// Takes the time of a key, and goes back to the brief where the key that left it was the first of a paste.
    /// Whether the key now is one of a paste that is done with it.
    fn is_of_paste(&mut self, key: Key) -> bool {
        let read = self.read_at.take();
        let at_once = read.is_some_and(|read| self.pace.takes(key, read));
        self.at_once = at_once;
        if key == Key::Enter {
            self.is_held = match (self.entered, read) {
                // A clock that was set back since tells nothing of the time between.
                (Some(last), Some(read)) => {
                    (read.since(last)).is_none_or(|gap| gap.as_millis() < HELD_MS)
                }
                _ => false,
            };
            self.entered = read;
        }
        if !at_once {
            self.held = None;
        }
        if let Some(letter) = self.left.take().filter(|_| at_once) {
            (self.asks, self.part) = (false, Part::Brief);
            self.draft.brief.insert(letter);
        }
        at_once && self.pastes(key)
    }

    /// A key of a paste that is a letter in the brief, though a person who types means another thing by it. In
    /// another part it goes nowhere, so that a paste does not run on through the parts.
    fn pastes(&mut self, key: Key) -> bool {
        let letter = match key {
            Key::Enter => "\n",
            Key::Tab => "\t",
            _ => return false,
        };
        match self.part {
            Part::Project | Part::Tier => self.takes_back(),
            Part::Folder => self.held = Some(says::ONE_LINE.to_owned()),
            Part::Brief if !self.draft.brief.insert(letter) => {
                self.held = Some(super::chat::says::PASTE_TOO_LONG.to_owned());
            }
            Part::Brief => {}
        }
        true
    }

    /// Remembers the project and the tier as they stand.
    fn remembers(&mut self) {
        self.before = (self.draft.project, self.narrowed.clone(), self.draft.tier);
    }

    /// Takes back what the first letter of a paste did to the project or the tier, and says where a paste goes.
    fn takes_back(&mut self) {
        (self.draft.project, self.narrowed, self.draft.tier) = self.before.clone();
        self.held = Some(says::PASTE_THERE.to_owned());
    }

    /// An Enter that does nothing, and says so. It may still be the first key of a paste.
    fn too_soon(&mut self) {
        self.held = Some(question::says::TOO_SOON.to_owned());
        self.left = (self.part == Part::Brief).then_some("\n");
    }

    /// A key of a part. A letter of a paste changes neither the project nor the tier, and nothing goes into the
    /// folder after the first line of one.
    fn types(&mut self, key: Key) {
        let is_letter = matches!(key, Key::Char(_) | Key::Space);
        let is_after_a_line = || self.held.as_deref() == Some(says::ONE_LINE);
        match self.part {
            Part::Project | Part::Tier if is_letter && self.at_once => self.takes_back(),
            Part::Project | Part::Tier if is_letter => {
                self.remembers();
                self.acts(key);
            }
            Part::Folder if is_letter && self.at_once && is_after_a_line() => {}
            _ => {
                self.acts(key);
                self.remembers();
            }
        }
    }

    /// What a key of the person does in a part.
    fn acts(&mut self, key: Key) {
        match (self.part, key) {
            (_, Key::Ctrl('t')) => self.swaps(),
            (part, Key::Tab) => {
                self.left = (part == Part::Brief).then_some("\t");
                self.next_part(true);
            }
            (_, Key::BackTab) => self.next_part(false),
            (Part::Brief, Key::Up) if !self.draft.brief.go(false, WIDE) => self.next_part(false),
            (Part::Brief, Key::Down) => {
                self.draft.brief.go(true, WIDE);
            }
            (Part::Brief, Key::Up) => {}
            (_, Key::Up) if self.part != Part::Project => self.next_part(false),
            (_, Key::Down) => self.next_part(true),
            (Part::Brief, key) => {
                self.draft.brief.edits(key);
            }
            (Part::Folder, Key::Line | Key::Ctrl('j')) => {}
            (Part::Folder, key) => {
                self.draft.folder.edits(key);
            }
            (Part::Tier, Key::Left) => {
                self.draft.tier = (self.draft.tier + TIERS.len() - 1) % TIERS.len();
            }
            (Part::Tier, Key::Right | Key::Space) => {
                self.draft.tier = (self.draft.tier + 1) % TIERS.len();
            }
            (Part::Project, Key::Left | Key::Right) => self.next_project(key == Key::Right),
            (Part::Project, key) => {
                match key {
                    Key::Char(letter) => self.narrowed.push(letter),
                    Key::Backspace | Key::Ctrl('h') => {
                        self.narrowed.pop();
                    }
                    Key::Ctrl('u' | 'w') => self.narrowed.clear(),
                    _ => return,
                }
                let left = self.projects();
                let stays = left.iter().any(|(_, id)| Some(*id) == self.draft.project);
                if !stays && let Some((_, first)) = left.first() {
                    self.draft.project = Some(*first);
                }
            }
            _ => {}
        }
    }

    /// Keeps what was written for the form that is opened next.
    fn keeps(&self) {
        // What has its session already is not offered again.
        let is_done = self.sent() == Some(End::Recorded);
        DRAFT.set(if is_done {
            Draft::default()
        } else {
            self.draft.clone()
        });
    }

    /// The lines of the project.
    fn of_project(&self) -> String {
        match (&self.projects, self.project()) {
            (None, _) => "(the projects are being read)".to_owned(),
            (Some(Err(why)), _) => format!("The projects were not read: {}.", plain(why)),
            (Some(Ok(all)), _) if all.is_empty() => says::NO_PROJECT_YET.to_owned(),
            (Some(Ok(_)), path) => {
                let left = self.projects().len();
                let narrowed = if self.narrowed.is_empty() {
                    String::new()
                } else {
                    format!(", with \"{}\"", plain(&self.narrowed))
                };
                let choice = format!("({left} to choose from{narrowed})");
                match path {
                    Some(path) => format!("{}  {choice}", plain(path)),
                    None => format!("none  {choice} {}", says::PROJECT_LEFT),
                }
            }
        }
    }
}

/// The width by which the arrows go through the brief, which is that of its rows.
const WIDE: u16 = 66;

/// Whether a text is a path from the root of a file system on, of Windows or of another system.
fn is_whole(path: &str) -> bool {
    let windows = |path: &str| {
        let mut letters = path.chars();
        letters
            .next()
            .is_some_and(|drive| drive.is_ascii_alphabetic())
            && letters.next() == Some(':')
            && matches!(letters.next(), Some('\\' | '/'))
    };
    path.starts_with(['/', '\\']) || windows(path)
}

impl Panel for Start {
    fn title(&self) -> String {
        "a new session of Claude Code".to_owned()
    }

    fn lines(&self, width: u16) -> Vec<String> {
        let mut lines = Vec::new();
        let mut part = |part: Part, name: &str, says: &str| {
            let mark = if self.part == part && !self.asks {
                ">"
            } else {
                " "
            };
            let lead = format!("{mark} {name:<8} ");
            let room = width.saturating_sub(most_width_of(&lead));
            let mut rows = wrap(says, room);
            if rows.is_empty() {
                rows.push(String::new());
            }
            for (at, row) in rows.into_iter().enumerate() {
                let lead = if at == 0 {
                    lead.clone()
                } else {
                    " ".repeat(lead.len())
                };
                lines.push(format!("{lead}{row}"));
            }
        };
        part(Part::Project, "project", &self.of_project());
        let on = self.part == Part::Folder && !self.asks;
        let folder = if on {
            let (rows, ..) = self.draft.folder.rows(u16::MAX, 1);
            let shown = rows.into_iter().map(|row| {
                let cursor = row.cursor.unwrap_or_default();
                format!("{}_{}{}", row.before, cursor.trim_end(), row.after)
            });
            shown.collect()
        } else if self.draft.folder.is_empty() {
            "(the only one that the project has on this node)".to_owned()
        } else {
            plain(self.draft.folder.as_str())
        };
        part(Part::Folder, "folder", &folder);
        part(Part::Tier, "tier", TIERS[self.draft.tier].1);
        part(Part::Brief, "brief", "");
        let sent = self.sent().filter(|_| !self.sending);
        let is_open = !self.sending && self.may_stand();
        let before = match &sent {
            Some(End::UnderWay) => Some(says::UNDER_WAY),
            Some(End::Recorded) => Some(says::RECORDED),
            Some(End::NotTaken(said)) => Some(said.as_str()),
            Some(End::NotKnown) | None => is_open.then_some(says::MAY_STAND),
        };
        let said = self.held.as_deref().or(before.filter(|_| !self.asks));
        let beside = self.of_beside();
        let most = if said.is_some() || is_open {
            ROWS_BESIDE
        } else {
            ROWS
        };
        let writes = self.part == Part::Brief && !self.asks;
        let (rows, above, below) = self
            .draft
            .brief
            .rows(WIDE.min(width.saturating_sub(5)), most);
        for row in rows {
            let cursor = row.cursor.filter(|_| writes);
            let cursor = cursor.map_or_else(String::new, |on| format!("_{}", on.trim_end()));
            lines.push(format!("  > {}{cursor}{}", row.before, row.after));
        }
        if above + below > 0 {
            lines.push(format!("    ({} rows more of the brief)", above + below));
        }
        lines.push(String::new());
        if let Some(said) = said {
            lines.extend(wrap(said, width));
        }
        if !beside.is_empty() {
            lines.extend(wrap(&beside, width));
        }
        let keys = if self.sending {
            says::SENDING
        } else if self.asks {
            let asked = if is_open {
                says::MAY_STAND
            } else {
                says::WORKS
            };
            lines.extend(wrap(asked, width));
            "enter launches it  another key goes back"
        } else {
            match self.part {
                Part::Project => {
                    "left right another project  letters narrow them  tab or enter goes on  esc closes"
                }
                Part::Folder => "tab or enter goes on  esc closes, and what you wrote stays",
                Part::Tier => {
                    "left right another tier  tab or enter goes on  esc closes, and what you wrote stays"
                }
                Part::Brief => {
                    "enter is done  ctrl+j a new line  tab goes on  esc closes, and what you wrote stays"
                }
            }
        };
        lines.extend(hints(keys, width));
        lines
    }

    fn reads(&mut self) -> Option<String> {
        self.reads.take().map(str::to_owned)
    }

    fn hears(&mut self, _: &Page) -> bool {
        // What was not read is asked for again as the page changes, which a daemon that is back brings.
        if matches!(self.projects, Some(Err(_))) {
            (self.projects, self.fails) = (None, false);
            self.reads = Some(PROJECTS);
        } else if core::mem::take(&mut self.fails) {
            self.reads = Some(INSTALLATION);
        }
        false
    }

    fn read(&mut self, answer: Result<Vec<u8>, Asked>) -> bool {
        if self.projects.is_none() {
            let body = answer.map_err(|asked| crate::cockpit::why(&asked));
            let read = body.and_then(|body| {
                let body: Option<Value> = serde_json::from_slice(&body).ok();
                let items = body.and_then(|mut body| {
                    serde_json::from_value::<Vec<ProjectView>>(body["items"].take()).ok()
                });
                let items = items.ok_or_else(|| "the answer does not read".to_owned())?;
                Ok(launchable(items))
            });
            let is_read = read.is_ok();
            self.projects = Some(read);
            // What was written for one project goes to no other one unless the person says so.
            if is_read && !self.picks && self.project().is_none() {
                (self.draft.project, self.before.0) = (None, None);
                self.keeps();
            } else if is_read && self.project().is_none() {
                // A paste may be under way while the list comes, and its first letter chooses no project.
                self.before.0 = self.first_with(&self.before.1);
                self.draft.project = self.first_with(&self.narrowed);
                self.keeps();
            }
            self.reads = Some(INSTALLATION);
        } else {
            let read = answer.ok();
            let read = read.and_then(|body| serde_json::from_slice::<Installation>(&body).ok());
            self.fails = read.is_none();
            self.node = read.map(|installation| installation.node).or(self.node);
        }
        false
    }

    fn conflicts(&mut self, why: &str) {
        self.sending = false;
        self.held = Some(says::not_launched(&plain(why)));
        SENT.with_borrow_mut(|sent| sent.retain(|sent| !matches!(sent.end, End::NotTaken(_))));
    }

    fn refused(&mut self, _: u16, why: &str) -> bool {
        self.conflicts(why);
        true
    }

    fn read_at(&mut self, read: Timestamp) {
        self.read_at = Some(read);
    }

    fn on_key(&mut self, key: Key) -> PanelStep {
        self.takes_own();
        if self.is_of_paste(key) {
            self.keeps();
            return PanelStep::Stay;
        }
        if core::mem::take(&mut self.asks) {
            if key != Key::Enter {
                return PanelStep::Stay;
            }
            if self.is_held {
                self.asks = true;
                self.too_soon();
                return PanelStep::Settle;
            }
            return match self.ask() {
                Ok(ask) => {
                    let warned = self.may_stand();
                    self.sending = true;
                    self.draft.failed = false;
                    self.keeps();
                    NAMED.with_borrow_mut(|named| named.insert(ask.what.clone()));
                    SENT.with_borrow_mut(|sent| {
                        sent.push(Sent {
                            what: ask.what.clone(),
                            draft: self.draft.clone(),
                            warned,
                            end: End::UnderWay,
                        });
                    });
                    PanelStep::Send(ask)
                }
                Err(why) => {
                    self.not_asked(why);
                    PanelStep::Stay
                }
            };
        }
        match key {
            Key::Enter if self.part == Part::Brief => match self.ask() {
                Ok(_) => {
                    (self.asks, self.left) = (true, Some("\n"));
                    return PanelStep::Settle;
                }
                Err(why) => self.not_asked(why),
            },
            Key::Enter => {
                self.next_part(true);
                self.remembers();
            }
            key => self.types(key),
        }
        self.keeps();
        PanelStep::Stay
    }

    fn passed(&mut self, key: Key) -> bool {
        if self.sending {
            return false;
        }
        if !self.is_of_paste(key) {
            // Enter of the person waits until the question was in sight, and another key goes back.
            if key == Key::Enter {
                self.too_soon();
                return true;
            }
            self.asks = false;
            self.types(key);
        }
        self.keeps();
        true
    }

    fn on_paste(&mut self, text: &str) -> bool {
        if self.sending {
            return false;
        }
        self.takes_own();
        self.held = None;
        // The project and the tier take no words, so these are the brief's.
        if matches!(self.part, Part::Project | Part::Tier) {
            self.part = Part::Brief;
        }
        let taken = match self.part {
            // One line: a path that is pasted often ends with one.
            Part::Folder => self
                .draft
                .folder
                .insert(text.trim_end().lines().next().unwrap_or_default()),
            Part::Project | Part::Tier | Part::Brief => self.draft.brief.insert(text),
        };
        self.asks = false;
        if !taken {
            self.held = Some(super::chat::says::PASTE_TOO_LONG.to_owned());
        }
        self.keeps();
        true
    }
}

#[cfg(test)]
mod tests;
