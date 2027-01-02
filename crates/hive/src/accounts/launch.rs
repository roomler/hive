//! The person's order of the accounts as a launch takes it ([`OfOrder`]): the accounts on which a session may
//! start on this node, in the place in which the rules ask each, what a launch asks the person
//! ([`OfOrder::asks`]), and why it starts on none of them ([`OfOrder::refuses`]).
//!
//! The router takes the first account of the list that has headroom, and the budgets may leave one out
//! (`crate::daemon::placing::launch`). So the list holds the person's rules already
//! (`hive_router::accounts::states`): an account that is used up, that is skipped, or that a question of the
//! order keeps the work from has nothing left in it. Nothing here starts a session, writes an event or reads a
//! login.
//!
//! **Once the accounts file lists an account, the list decides.** The default profile of the harness takes a
//! session then only where an account of the list names it, since a session there would leave the order that the
//! person gave, on a login of which Hive knows no account. Where none names it, a refusal says so, with the lines
//! that bring it in ([`UNLISTED`]).
//!
//! **A budget of an account** is no yes to another subscription. The launch says which accounts their own budget leaves
//! out (`crate::enforce::launch::ByBudget`), and the order that knows them ([`OfOrder::beside`]) holds a step away from
//! one as it holds one away from an account that is used up. At `advise` a budget that is not reached keeps the work from
//! its account only while another one takes it, so nobody is asked about leaving that account before the budget is reached.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use hive_claude::launch::env::DEFAULT_PROFILE;
use hive_core::account::Account;
use hive_core::event::placement::Level;
use hive_core::id::{AccountId, NodeId};
use hive_core::name::HarnessName;
use hive_core::place::Folder;
use hive_core::placement::{AccountRef, AccountSource};
use hive_core::time::Timestamp;
use hive_registry::file::Root;
use hive_registry::kinds::accounts::{self, Accounts, ConfigDir, ListedProfile, Strategy};
use hive_registry::problem::{Problem, Severity};
use hive_registry::registry::Snapshot;
use hive_router::accounts::{Choice, Chosen, Order, Passed, Question, Spent, Why, choose, states};
use hive_router::contract::{AccountState, Headroom, Share};

use super::known::Known;
use crate::daemon::placing::launch::Listed;
use crate::enforce::launch::ByBudget;

/// What the person reads where accounts are listed and none of them names the default profile, with the lines that
/// name it, ready to copy.
pub const UNLISTED: &str = "Your own default profile of Claude Code is in no account of the list, so no session starts on it. To bring it in, write these lines into the accounts file, accounts.toml in the home of Hive, below the account that is signed in there:\n\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"~/.claude\"\n";

/// What the accounts file says of the launches of one harness on the node of its home.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct OfFile {
    /// The name of each account.
    names: BTreeMap<AccountId, String>,
    /// The accounts that have a profile of the harness on the node.
    profiled: BTreeSet<AccountId>,
    /// The accounts whose profile is the folder of an account before them in the order, each with that one. A folder is
    /// signed in to one account, and the first that names it is the one that it counts for ([`accounts::keys`]).
    shares: BTreeMap<AccountId, AccountId>,
    /// Whether accounts are listed and none of them names the default profile.
    unlisted: bool,
    /// The accounts file, where it is there and never loaded: nobody knows which accounts it lists.
    unread: Option<String>,
}

/// The accounts file does not load, so there is no order for a launch. It holds the words for the person.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Unread(pub String);

impl OfFile {
    /// What the accounts file of `snapshot` says of the launches of `harness`, for the person whose folder is
    /// `person`. A file that does not load is not one that lists no account. `resolve` is that of [`accounts::keys`].
    pub fn read(
        snapshot: &Snapshot,
        harness: &HarnessName,
        person: Option<&Path>,
        resolve: &dyn Fn(&Folder) -> Option<Folder>,
    ) -> Self {
        if let Some(file) = accounts::of(snapshot) {
            return Self::of(file, harness, person, resolve);
        }
        // A file of this name elsewhere is none: one in a repository, or one of another kind below the home.
        let homes = snapshot.roots().iter().filter_map(|root| match root {
            Root::Home(home) => Some(home.join(accounts::ACCOUNTS_FILE)),
            _ => None,
        });
        let homes: Vec<_> = homes.collect();
        let is_it = |problem: &&Problem| {
            let file = Path::new(&problem.file);
            problem.severity == Severity::Error && homes.iter().any(|home| home == file)
        };
        let unread = snapshot.problems().iter().find(is_it);
        Self {
            unread: unread.map(|problem| problem.file.clone()),
            ..Self::default()
        }
    }

    /// The accounts file where it does not load.
    pub fn unread(&self) -> Option<&str> {
        self.unread.as_deref()
    }

    /// Why no session starts while the accounts file does not load, in words for the person.
    pub fn does_not_load(&self) -> Option<String> {
        self.unread().map(|file| {
            format!("Hive launches nothing here yet: the accounts file {file} does not load, so nobody knows on which account this session may start. The command hive check says what is wrong with it. Once it is mended you can launch this again.")
        })
    }

    /// What `file` says of the launches of `harness`, for the person whose folder is `person`. A profile on another
    /// node is none here. Whether one is the default profile is told by the folders to which both lead, and by their
    /// text where one of them leads to none.
    pub fn of(
        file: &Accounts,
        harness: &HarnessName,
        person: Option<&Path>,
        resolve: &dyn Fn(&Folder) -> Option<Folder>,
    ) -> Self {
        let all = || file.listed.iter();
        let here = |of: &&ListedProfile| of.harness == *harness;
        let default = ConfigDir::Person(DEFAULT_PROFILE.to_owned()).folder(person);
        let leads = default.as_ref().and_then(resolve);
        let is_default = |folder: &Folder| {
            default.as_ref().is_some_and(|default| folder == default)
                || leads.is_some() && resolve(folder) == leads
        };
        let names_it = all()
            .flat_map(|one| one.profiles.iter().filter(here))
            .filter_map(|of| of.config_dir.folder(person))
            .any(|folder| is_default(&folder));
        let leads_to = |of: &ListedProfile| {
            let folder = of.config_dir.folder(person)?;
            resolve(&folder)
        };
        let mut first_of: Vec<(Folder, AccountId)> = Vec::new();
        let mut shares = BTreeMap::new();
        for one in all() {
            let id = one.account.id;
            let all_here = || one.profiles.iter().filter(here);
            // A session starts on the first profile of an account.
            let starts_in = all_here().next().and_then(leads_to);
            let holder = first_of
                .iter()
                .find(|(known, _)| Some(known) == starts_in.as_ref());
            shares.extend(holder.map(|(_, first)| (id, *first)));
            first_of.extend(all_here().filter_map(leads_to).map(|folder| (folder, id)));
        }
        Self {
            shares,
            names: all()
                .map(|one| (one.account.id, one.account.name.to_string()))
                .collect(),
            profiled: all()
                .filter(|one| one.profiles.iter().any(|of| here(&of)))
                .map(|one| one.account.id)
                .collect(),
            unlisted: default.is_some() && !file.listed.is_empty() && !names_it,
            unread: None,
        }
    }

    /// The names of the accounts that have no profile of the harness on this node, in the order of their ids.
    pub fn without_a_profile(&self) -> Vec<&str> {
        let lacks = |one: &(&AccountId, &String)| !self.profiled.contains(one.0);
        let lacking = self.names.iter().filter(lacks);
        lacking.map(|(_, name)| name.as_str()).collect()
    }

    /// Why no session starts on `account` where its profile leads to the folder of an account before it in the file, in
    /// words that follow its name.
    pub fn shares(&self, account: AccountId) -> Option<String> {
        let first = self.names.get(self.shares.get(&account)?)?;
        Some(format!(
            "has the folder of the account {} as its profile, and the login there counts for that one",
            first
        ))
    }

    /// Whether accounts are listed and none of them names the default profile ([`UNLISTED`]).
    pub fn lacks_the_default(&self) -> bool {
        self.unlisted
    }

    /// Whether a session of an account can start here by what the file says: it has a profile whose login is its own.
    fn takes(&self, account: AccountId) -> bool {
        self.profiled.contains(&account) && !self.shares.contains_key(&account)
    }
}

/// The order at one time, for the sessions of one harness on the node of the daemon.
#[derive(Clone, Debug)]
pub struct OfOrder {
    known: Known,
    file: OfFile,
    node: NodeId,
    harness: HarnessName,
    /// The accounts that their own budget leaves out of this launch, and the level at which it is asked
    /// ([`OfOrder::beside`]).
    spent: Vec<ByBudget>,
    level: Level,
    /// The accounts on which no session can start here, each with why, in words that follow its name.
    cannot: BTreeMap<AccountId, String>,
}

impl OfOrder {
    /// The order as `known` has it, for the sessions of `harness` on `node`, of whose launches `file` says what the
    /// accounts file does.
    ///
    /// # Errors
    ///
    /// The accounts file does not load. It is never taken for one that lists nobody, whose launches start on the default
    /// profile.
    pub fn new(
        known: Known,
        file: OfFile,
        node: NodeId,
        harness: HarnessName,
    ) -> Result<Self, Unread> {
        match file.does_not_load() {
            Some(words) => Err(Unread(words)),
            None => Ok(Self {
                known,
                file,
                node,
                harness,
                spent: Vec::new(),
                level: Level::Enforce,
                cannot: BTreeMap::new(),
            }),
        }
    }

    /// The same order where no session can start on the accounts of `cannot`, each with why, in words that follow its
    /// name. They are passed over as one without a profile on this node.
    pub fn without(self, cannot: BTreeMap<AccountId, String>) -> Self {
        Self { cannot, ..self }
    }

    /// What the person reads beside a launch at `at` that goes on `on`: each account before that one on which no session
    /// can start here, or that its budget leaves out, and why. `None` where the order would have it on another one, as at
    /// `advise` where the budget of a project is what sent it back to an account that has too little left.
    pub fn passes_over(
        &self,
        on: AccountId,
        at: Timestamp,
        allowed: &dyn Fn(&Account) -> bool,
    ) -> Option<String> {
        let chosen = goes(self.chooses(at, allowed)).filter(|chosen| chosen.account == on)?;
        let is_said = |one: &&Passed| match &one.why {
            Why::NoProfile => true,
            Why::UsedUp(past) => past.window.is_none(),
            _ => false,
        };
        let all: Vec<String> = (chosen.passed.iter().filter(is_said))
            .map(|one| self.passed(one))
            .collect();
        (!all.is_empty()).then(|| {
            format!(
                "In your order the session starts on {}: {}.",
                self.named(chosen.account),
                all.join("; ")
            )
        })
    }

    /// The same order for a launch at `level`, where `spent` is every account of the list that its own budget leaves out.
    /// A budget is no yes to the other subscription: the rule between two of them holds for a step that it makes too. So
    /// whoever places a launch places it by what this gives.
    pub fn beside(self, level: Level, spent: &[ByBudget]) -> Self {
        Self {
            spent: spent.to_vec(),
            level,
            ..self
        }
    }

    /// The budget of an account that leaves it out.
    fn spent(&self, account: AccountId) -> Option<&ByBudget> {
        self.spent.iter().find(|one| one.account == account)
    }

    /// What helps a launch that a budget refuses, beside the words of that refusal: the other subscriptions of the order
    /// that it may not go to without the word of the person. `None` where that holds none back.
    pub fn held_by_a_budget(
        &self,
        at: Timestamp,
        allowed: &dyn Fn(&Account) -> bool,
    ) -> Option<String> {
        let (asks, until, passed) = match self.chooses(at, allowed) {
            Choice::Use(_) => return None,
            Choice::Ask { passed, .. } => (true, None, passed),
            Choice::Hold { until, passed } => (false, until, passed),
            Choice::Nowhere { passed } | Choice::Stop { passed } => (false, None, passed),
        };
        let of_budget = |left: &AccountId| self.spent(*left).is_some();
        let held = passed.iter().find(|one| match &one.why {
            Why::Never { left } | Why::Asked { left } => of_budget(left),
            _ => false,
        })?;
        let helps = match held.why {
            Why::Asked { left } if !self.is_asked(left, at) => String::new(),
            Why::Asked { .. } if asks => " Hive asks you about that step in the inbox, which hive inbox shows, and where you said yes you can launch this again.".to_owned(),
            // The person answered to wait, or nobody answered while the item waited.
            Why::Asked { .. } => {
                let from = until.map(|until| format!(" You can launch this again from {until} on."));
                let from = from.unwrap_or_default();
                format!(" Hive asked you about that step and got no yes, so it stays held.{from}")
            }
            _ => String::new(),
        };
        Some(format!("In your order {}.{helps}", self.passed(held)))
    }

    /// The question that a launch at `at` puts to the person, where the order asks one that is not put yet.
    /// `allowed` says whether the project of the launch may use an account. The session may start on another
    /// account meanwhile, which [`Listed::states`] says. At `advise` nobody is asked about leaving an account whose
    /// budget is not reached, since the work may go on there.
    pub fn asks(&self, at: Timestamp, allowed: &dyn Fn(&Account) -> bool) -> Option<Question> {
        match self.chooses(at, allowed) {
            Choice::Ask {
                question,
                raise: true,
                ..
            } if question.window.is_some() || !self.is_short(question.used_up) => Some(question),
            _ => None,
        }
    }

    /// Why a launch at `at` starts on no account of the list, in words for the person, or `None` where it starts on
    /// one and where no account is listed.
    pub fn refuses(&self, at: Timestamp, allowed: &dyn Fn(&Account) -> bool) -> Option<String> {
        if self.file.names.is_empty() {
            return None;
        }
        let (passed, helps) = match self.chooses(at, allowed) {
            Choice::Use(_)
            | Choice::Ask {
                meanwhile: Some(_), ..
            } => return None,
            Choice::Ask { question, passed, .. }
                if question.window.is_some() || question.until.is_some() =>
            (
                passed,
                "Hive asks you about the next step in the inbox, which hive inbox shows. Once you answered you can launch this again.".to_owned(),
            ),
            Choice::Hold {
                until: Some(until),
                passed,
            } => (passed, format!("You can launch this again from {until} on.")),
            Choice::Stop { passed } => (
                passed,
                "You answered to stop where the order is used up, and that holds until the reset.".to_owned(),
            ),
            Choice::Ask { passed, .. }
            | Choice::Hold { until: None, passed }
            | Choice::Nowhere { passed } => (
                passed,
                "hive accounts shows the order.".to_owned(),
            ),
        };
        let each: Vec<String> = passed.iter().map(|one| self.passed(one)).collect();
        let mut words = format!(
            "Hive launches nothing here: no account of your list takes this session now: {}. {helps}",
            each.join("; ")
        );
        if self.file.unlisted {
            words = format!("{words} {UNLISTED}");
        }
        Some(words)
    }

    /// What gives a launch its account, for the decision in the log: the person's order, or the account with the most
    /// left. The router knows no strategy and records the order.
    pub fn source(&self) -> AccountSource {
        let any = |_: &Account| true;
        (self.known).order(&self.has(), &any, |order| match order.using.strategy {
            Strategy::Priority => AccountSource::Priority {},
            Strategy::MostHeadroom => AccountSource::MostHeadroom {},
        })
    }

    /// An account that was passed over, and why, in words.
    fn passed(&self, one: &Passed) -> String {
        let name = self.named(one.account);
        match &one.why {
            Why::NoProfile => {
                let shares = self.file.shares(one.account);
                let why = shares.as_ref().or_else(|| self.cannot.get(&one.account));
                let why = why.map_or("has no profile of Claude Code on this node", String::as_str);
                format!("{name} {why}")
            }
            Why::NotAllowed => format!("{name} is none that the project may use"),
            Why::Skipped => format!("{name} is skipped, as you said"),
            Why::UsedUp(past) => match past.resets {
                _ if past.window.is_none() => format!("{name} is left out by its budget"),
                Some(resets) => format!("{name} is used up until {resets}"),
                None => format!("{name} is used up"),
            },
            Why::Never { left } => format!(
                "{name} takes no work of {}, since between_subscriptions is never",
                self.named(*left)
            ),
            Why::Asked { left } => {
                let why = match self.spent(*left) {
                    Some(_) => "which its budget leaves out",
                    None => "which is used up",
                };
                let left = self.named(*left);
                format!("{name} takes no work of {left}, {why}, without your yes")
            }
        }
    }

    /// The name of an account of the list, as the person gave it.
    pub fn name(&self, account: AccountId) -> String {
        let name = self.file.names.get(&account);
        name.cloned().unwrap_or_else(|| account.to_string())
    }

    fn named(&self, account: AccountId) -> String {
        format!("the account {}", self.name(account))
    }

    fn chooses(&self, at: Timestamp, allowed: &dyn Fn(&Account) -> bool) -> Choice {
        self.by_the_budgets(at, allowed, choose)
    }

    /// Asks the order with the budgets that count at `at`.
    fn by_the_budgets<T>(
        &self,
        at: Timestamp,
        allowed: &dyn Fn(&Account) -> bool,
        ask: impl FnOnce(&Order<'_>, Timestamp) -> T,
    ) -> T {
        let is_eased = self.is_eased(at, allowed);
        self.with_the_budgets(is_eased, allowed, |order| ask(order, at))
    }

    /// Asks the order with the budgets that leave an account out, or with those alone that are reached.
    fn with_the_budgets<T>(
        &self,
        reached_alone: bool,
        allowed: &dyn Fn(&Account) -> bool,
        ask: impl FnOnce(&Order<'_>) -> T,
    ) -> T {
        let counts = |one: &&ByBudget| one.reached || !reached_alone;
        let spent = |account| {
            let one = self.spent(account).filter(counts)?;
            Some(Spent { until: one.until })
        };
        (self.known).order_beside(&spent, &self.has(), allowed, ask)
    }

    /// Whether the budgets that are reached count alone at `at`. At `advise` one that is not reached leaves its account
    /// out only while another account takes the work.
    fn is_eased(&self, at: Timestamp, allowed: &dyn Fn(&Account) -> bool) -> bool {
        let is_short = self.spent.iter().any(|one| self.is_short(one.account));
        is_short && {
            let choice = self.with_the_budgets(false, allowed, |order| choose(order, at));
            goes(choice).is_none()
        }
    }

    /// Whether the budget of an account leaves too little, and lets the work go on there all the same where no other
    /// account takes it.
    fn is_short(&self, account: AccountId) -> bool {
        self.level == Level::Advise && self.spent(account).is_some_and(|one| !one.reached)
    }

    /// Whether the person is asked at `at` about leaving an account that its budget leaves out.
    fn is_asked(&self, left: AccountId, at: Timestamp) -> bool {
        self.spent(left)
            .and_then(|one| one.until)
            .is_some_and(|until| at < until)
    }

    /// Whether a session of an account can start here.
    fn has(&self) -> impl Fn(AccountId) -> bool + '_ {
        |account| self.file.takes(account) && !self.cannot.contains_key(&account)
    }
}

/// The account on which a session starts by a choice, where one does.
fn goes(choice: Choice) -> Option<Chosen> {
    match choice {
        Choice::Use(chosen)
        | Choice::Ask {
            meanwhile: Some(chosen),
            ..
        } => Some(chosen),
        _ => None,
    }
}

impl Listed for OfOrder {
    fn states(&self, at: Timestamp, allowed: &dyn Fn(&Account) -> bool) -> Vec<AccountState> {
        // A launch starts on the default profile where nobody lists an account.
        if self.file.names.is_empty() {
            return Vec::new();
        }
        let has = self.has();
        let profiles = |account| {
            let here = has(account).then(|| (self.node, self.harness.clone()));
            here.into_iter().collect()
        };
        let mut states = self.by_the_budgets(at, allowed, |order, at| states(order, &profiles, at));
        // Enforcement passes over an account with too little left for the next one that has enough. The order knows
        // nothing of that here, so the one account that it takes is the one with headroom, beside those that a reached
        // budget leaves out and names.
        if self.is_eased(at, allowed) {
            let on = goes(self.chooses(at, allowed)).map(|chosen| chosen.account);
            let stays =
                |account| on == Some(account) || self.spent(account).is_some_and(|one| one.reached);
            for state in &mut states {
                if state.headroom.left_at(at) && !stays(state.account) {
                    state.headroom = Share::new(0).map_or(state.headroom, Headroom::Left);
                }
            }
        }
        states
    }

    /// An account of the list with a profile of its own here is one that the person signed in on this node.
    fn is_own(&self, account: &AccountRef) -> bool {
        matches!(account, AccountRef::Listed { account } if self.file.takes(*account))
    }
}
