//! The budgets that the person set by a command, as the log holds them, the ones that were reached,
//! and what the start of each run says ([`Told`], a projection of `budget.set`, `budget.reached` and
//! `run.started`).
//!
//! - **The budget of a place** is the last one that the person set there, by the time of the event
//!   and then by its id, whatever the order in which the events came. One that was set with no cap
//!   was taken away. These budgets stand beside the caps of the project files
//!   (`hive_router::enforce::files`) and replace none.
//! - **The time of an event** of a budget is the one of the clock, or right after the last one of its place where
//!   the clock was set back since, and where a hook names an earlier time ([`Told::after`]). What a projection
//!   holds may not hang on the position of an event in the log, so the times say in which order these were written.
//! - **An account** is the listed one where the person's list carries the fingerprint that the event
//!   names. A budget of an account that no list names holds no work, since no work is placed there.
//! - **A budget is reached once** for a run, or for a budget and a day, until its cap changes. So a
//!   refusal names the event that stands ([`Told::reached`]), and one is written only where none
//!   does. The event names the cap, by which a budget of a project file and one of a command at the
//!   same place are two. One of a command that the person gave another cap since has none that
//!   stands, also where the person set the first cap again. A run that took another one in has a budget by
//!   each of the two names, and one that stands stays while either of them is that cap.
//! - **A run** is known by its start: its project, when it began and the run that started it
//!   ([`Told::run`]). Of two starts the earlier stands, as in the tree. The tree forgets a run once it folded, a day after its end, while a budget of a
//!   run above it still counts what it spent.
//!
//! The events of a run that folded stay here: there are few, one for each word of the person, one for
//! each budget and day that was reached, and one for each run.

use std::collections::BTreeMap;

use hive_core::account::Account;
use hive_core::cost::Money;
use hive_core::event::budget::BudgetPlace;
use hive_core::event::{Data, EventId, ReadEvent};
use hive_core::id::{AccountId, ProjectId, RunId};
use hive_core::placement::AccountRef;
use hive_core::time::Timestamp;
use hive_router::budget::{Budget, Place};
use hive_store::contract::{Projection, Reads, Stored};
use hive_store::log::fold::{Group, Key, Parted};
use hive_store::projections::cost::day::{Day, Zone};
use hive_store::projections::cost::lines::listed;
use uuid::Uuid;

/// The kinds that [`Told`] reads.
pub const KINDS: &[&str] = &["budget.reached", "budget.set", "run.started"];

/// What the log tells of the budgets: each event of the first two kinds that this build reads, by its
/// id, and each run that started.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Told {
    events: BTreeMap<EventId, One>,
    /// The starts of each run with their events, the earliest first.
    runs: BTreeMap<RunId, Vec<(Uuid, Run)>>,
    /// The run of each start.
    starts: BTreeMap<Uuid, RunId>,
}

/// What the start of a run says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Run {
    /// Its project.
    pub project: ProjectId,
    /// When it started.
    pub at: Timestamp,
    /// The run that started it.
    pub parent: Option<RunId>,
}

/// One event of a budget.
#[derive(Clone, PartialEq, Debug)]
struct One {
    at: Timestamp,
    /// The run of its envelope, which is the place of a budget of a run.
    run: Option<RunId>,
    place: BudgetPlace,
    what: What,
}

/// What it says of the budget.
#[derive(Clone, PartialEq, Debug)]
enum What {
    /// The person set it to this cap, or took it away.
    Set(Option<Money>),
    /// It was reached at this cap, on the day that starts then, or in its run.
    Reached { cap: Money, from: Option<Timestamp> },
}

impl One {
    /// Its place as the enforcement weighs it, or `None` for an account that no list names.
    fn place(&self, accounts: &[Account]) -> Option<Place> {
        match &self.place {
            BudgetPlace::Run {} => self.run.map(Place::Run),
            BudgetPlace::Project { project } => Some(Place::Project(*project)),
            BudgetPlace::Account { account } => match listed(accounts, account) {
                AccountRef::Listed { account } => Some(Place::Account(account)),
                AccountRef::Fingerprint { .. } => None,
            },
        }
    }

    /// The cap that the person set, where it is such an event.
    fn set(&self) -> Option<Option<Money>> {
        match self.what {
            What::Set(cap) => Some(cap),
            What::Reached { .. } => None,
        }
    }
}

/// The place where the work of `place` counts, by the run that each run `counts` as.
fn counted(place: Place, counts: impl Fn(RunId) -> RunId) -> Place {
    match place {
        Place::Run(run) => Place::Run(counts(run)),
        Place::Project(_) | Place::Account(_) => place,
    }
}

impl Told {
    /// The budgets that stand of the places that `holds` takes, with the person's list of `accounts`, in
    /// the order of their places.
    pub fn budgets(&self, accounts: &[Account], holds: impl Fn(&Place) -> bool) -> Vec<Budget> {
        let mut last: BTreeMap<Place, ((Timestamp, EventId), Option<Money>)> = BTreeMap::new();
        for (id, one) in &self.events {
            let (Some(place), Some(cap)) = (one.place(accounts), one.set()) else {
                continue;
            };
            if !holds(&place) {
                continue;
            }
            let when = (one.at, *id);
            let held = last.entry(place).or_insert((when, cap));
            if held.0 < when {
                *held = (when, cap);
            }
        }
        last.into_iter()
            .filter_map(|(place, (_, cap))| Some(Budget { place, cap: cap? }))
            .collect()
    }

    /// The event that says that `budget` was reached on `day`, or in its run where it names none, or
    /// `None` where none stands (the module doc). `zone` is the one of the installation, in which a
    /// day starts. An event of a run is one of the run that it `counts` as: a run may have been taken into
    /// another one since.
    pub fn reached(
        &self,
        budget: &Budget,
        day: Option<Day>,
        (zone, accounts): (&Zone, &[Account]),
        counts: impl Fn(RunId) -> RunId,
    ) -> Option<EventId> {
        let from = day.map(|day| zone.span(day).0);
        let counted = |place| counted(place, &counts);
        let mut here: Vec<(Timestamp, EventId, Place, &What)> = (self.events.iter())
            .filter_map(|(id, one)| Some((one.at, *id, one.place(accounts)?, &one.what)))
            .filter(|(_, _, place, _)| counted(*place) == counted(budget.place))
            .collect();
        here.sort_by_key(|(at, id, ..)| (*at, *id));
        let says = What::Reached {
            cap: budget.cap,
            from,
        };
        let mut stands = None;
        // The cap that the person set last, up to the event at hand, for each place by its own name.
        let mut set = BTreeMap::new();
        for (_, id, place, what) in here {
            match what {
                // Another cap ends what was said of the one before it, where that one was the
                // person's by a command and not one of a project file.
                What::Set(cap) => {
                    let before = set.insert(place, *cap);
                    let holds = set.values().any(|one| *one == Some(budget.cap));
                    if before == Some(Some(budget.cap)) && !holds {
                        stands = None;
                    }
                }
                said if *said == says => stands = stands.or(Some(id)),
                What::Reached { .. } => {}
            }
        }
        stands
    }

    /// The time of the event that is written `now` of the budget of `place`, a run being the one that it `counts`
    /// as: `now`, or right after the last one that the log holds of it where that is no earlier (the module doc).
    pub fn after(
        &self,
        now: Timestamp,
        place: Place,
        accounts: &[Account],
        counts: impl Fn(RunId) -> RunId,
    ) -> Timestamp {
        let place = counted(place, &counts);
        let here = self.events.values().filter(|one| {
            let of = one.place(accounts);
            of.is_some_and(|of| counted(of, &counts) == place)
        });
        let last = here.map(|one| one.at).max();
        let last = last.filter(|last| *last >= now);
        last.map_or(now, |last| {
            Timestamp::from_unix_millis(last.unix_millis() + 1).unwrap_or(last)
        })
    }

    /// Whether the log holds the start of a run of `project`, or an event of a budget of it.
    pub fn names_project(&self, project: ProjectId) -> bool {
        let mut runs = self.runs.values().flatten();
        runs.any(|(_, run)| run.project == project)
            || self.is_place(&BudgetPlace::Project { project })
    }

    /// Whether the log holds an event of a budget of `account`, by its id.
    pub fn names_account(&self, account: AccountId) -> bool {
        let account = AccountRef::Listed { account };
        self.is_place(&BudgetPlace::Account { account })
    }

    fn is_place(&self, place: &BudgetPlace) -> bool {
        self.events.values().any(|one| one.place == *place)
    }

    /// What the start of `run` says, or `None` where the log holds none.
    pub fn run(&self, run: RunId) -> Option<Run> {
        self.runs.get(&run)?.first().map(|(_, run)| *run)
    }

    fn take(&mut self, stored: &Stored) {
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        if let (Data::RunStarted(started), Some(run)) = (&event.data, event.run) {
            let started = Run {
                project: started.project,
                at: event.at,
                parent: started.parent,
            };
            let id = stored.event.id();
            let starts = self.runs.entry(run).or_default();
            starts.push((id, started));
            starts.sort_by_key(|(id, one)| (one.at, *id));
            self.starts.insert(id, run);
            return;
        }
        let (place, what) = match &event.data {
            Data::BudgetSet(set) => (&set.budget, What::Set(set.cap)),
            Data::BudgetReached(reached) => (
                &reached.budget,
                What::Reached {
                    cap: reached.cap,
                    from: reached.day.map(|day| day.from),
                },
            ),
            _ => return,
        };
        let one = One {
            at: event.at,
            run: event.run,
            place: place.clone(),
            what,
        };
        self.events.insert(event.id, one);
    }
}

impl Projection for Told {
    fn name(&self) -> &'static str {
        "budgets"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, stored: &Stored) {
        self.take(stored);
    }

    /// The text that comes again stands for its id, whatever its kind.
    fn replace(&mut self, stored: &Stored) -> bool {
        let again = stored.event.id();
        self.events
            .retain(|id, _| id.as_bytes() != again.as_bytes());
        if let Some(run) = self.starts.remove(&again)
            && let Some(starts) = self.runs.get_mut(&run)
        {
            starts.retain(|(id, _)| *id != again);
            if starts.is_empty() {
                self.runs.remove(&run);
            }
        }
        self.take(stored);
        true
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

/// It keeps what it holds of a group that folds: a budget and the start of a run count on after the end
/// of the run, for a run below it and for its sum. So it holds nothing for the sake of a group, and it
/// takes each event that comes again in place ([`Projection::replace`]).
impl Parted for Told {
    fn forget(&mut self, _: &Group) {}

    fn holds(&self, _: &Key) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use hive_core::account::{AccountFields, AccountKind};
    use hive_core::id::{AccountId, ProjectId};
    use hive_store::contract::suite::check_order_of_arrival;
    use hive_store::contract::{MemoryStore, Store, StoreId, Writer, catch_up, rebuild};

    use super::*;

    /// Where the rules are stated.
    const RULES: &str = "the module doc of crates/hive/src/daemon/placing/budgets.rs";

    /// A fingerprint that the account `api` of the person's list carries.
    const FINGERPRINT: &str = "3f9a0c12b7e4d561";

    fn id<T: core::str::FromStr>(n: u32) -> T {
        format!(
            "019af463-8f9b-7{:03x}-8203-0405060708{:02x}",
            n >> 8,
            n & 0xff
        )
        .parse()
        .unwrap_or_else(|_| panic!("the id {n} of a test reads"))
    }

    fn money(dollars: u64) -> Money {
        Money::from_micros(dollars * 1_000_000).expect("an amount of a test")
    }

    fn run() -> String {
        r#"{"kind":"run"}"#.to_owned()
    }

    fn project() -> String {
        format!(
            r#"{{"kind":"project","project":"{}"}}"#,
            id::<ProjectId>(0x700)
        )
    }

    /// The text of the event `n` at the minute `minute`, of the kind `kind` with `data`, in the run
    /// of the tests where `place` is one.
    fn text(n: u32, minute: u32, kind: &str, place: &str, data: &str) -> String {
        let in_run = if place == run() {
            format!(r#""{}""#, id::<RunId>(0x200))
        } else {
            "null".to_owned()
        };
        let actor = if kind == "budget.set" {
            format!(
                r#"{{"kind":"person","person":"{}"}}"#,
                id::<uuid::Uuid>(0x501)
            )
        } else {
            "null".to_owned()
        };
        format!(
            r#"{{"id":"{}","at":"2030-01-02T08:{minute:02}:00.000Z","node":"{}","source":"hive","run":{in_run},"agent":null,"session":null,"turn":null,"actor":{actor},"kind":"{kind}","version":1,"data":{{"budget":{place},{data}}}}}"#,
            id::<EventId>(0x100 + n),
            id::<uuid::Uuid>(0x500),
        )
    }

    fn set(n: u32, minute: u32, place: &str, cap: Option<u64>) -> String {
        let cap = cap.map_or_else(|| "null".to_owned(), |cap| (cap * 1_000_000).to_string());
        let data = format!(r#""cap":{cap},"unit":"money""#);
        text(n, minute, "budget.set", place, &data)
    }

    fn reached(n: u32, minute: u32, place: &str, cap: u64, day: Option<u32>) -> String {
        let day = day.map_or_else(
            || "null".to_owned(),
            |day| {
                format!(
                    r#"{{"from":"2030-01-{day:02}T00:00:00.000Z","until":"2030-01-{:02}T00:00:00.000Z"}}"#,
                    day + 1
                )
            },
        );
        let cap = cap * 1_000_000;
        let data = format!(r#""day":{day},"cap":{cap},"unit":"money","spent":{cap},"unpriced":0"#);
        text(n, minute, "budget.reached", place, &data)
    }

    /// The text of the event `n` at the minute `minute`: the start of the run `run` below another one.
    fn started(n: u32, minute: u32, run: u32, above: u32) -> String {
        let person = format!(r#"{{"kind":"agent","agent":"{}"}}"#, id::<Uuid>(0x502));
        let data = format!(
            r#"{{"project":"{}","name":"run-{n}","trigger":"run","parent":"{}","step":null,"loop":null,"shape":null,"ticket":null,"owner":"{}"}}"#,
            id::<ProjectId>(0x700),
            id::<RunId>(above),
            id::<Uuid>(0x501),
        );
        format!(
            r#"{{"id":"{}","at":"2030-01-02T08:{minute:02}:00.000Z","node":"{}","source":"hive","run":"{}","agent":null,"session":null,"turn":null,"actor":{person},"kind":"run.started","version":1,"data":{data}}}"#,
            id::<EventId>(0x100 + n),
            id::<Uuid>(0x500),
            id::<RunId>(run),
        )
    }

    fn store() -> MemoryStore {
        MemoryStore::new(StoreId::from_uuid(id(0x600)))
    }

    /// What a store that holds `texts` tells, each appended alone.
    fn told(texts: &[String]) -> Told {
        let mut store = store();
        for text in texts {
            store
                .append(vec![text.clone()])
                .unwrap_or_else(|why| panic!("the store takes {text}: {why:?}"));
        }
        let mut told = Told::default();
        rebuild(&mut told, &store.reader()).expect("the store in memory reads");
        assert_eq!(told.events.len(), texts.len(), "each text of a test reads");
        told
    }

    /// The person's list: the account `api`, with [`FINGERPRINT`].
    fn accounts() -> Vec<Account> {
        let account = Account::new(AccountFields {
            id: id::<AccountId>(0x800),
            name: "api".parse().expect("a name"),
            provider: "anthropic".parse().expect("a provider"),
            kind: AccountKind::Api,
            fingerprint: Some(FINGERPRINT.to_owned().try_into().expect("a fingerprint")),
            tags: Vec::new(),
        });
        vec![account.expect("an account of a test")]
    }

    fn at(place: Place, cap: u64) -> Budget {
        Budget {
            place,
            cap: money(cap),
        }
    }

    fn day(n: u32) -> Option<Day> {
        // 2030-01-01 is the day 21915 from 1970-01-01.
        Some(Day::from_unix_days(21_914 + i64::from(n)))
    }

    #[test]
    fn the_last_that_the_person_set_at_a_place_stands_and_one_with_no_cap_was_taken_away() {
        let (of_run, of_project) = (
            Place::Run(id::<RunId>(0x200)),
            Place::Project(id::<ProjectId>(0x700)),
        );
        let texts = [
            // Two of one minute stand in the order of their ids.
            set(2, 10, &project(), Some(80)),
            set(1, 10, &project(), Some(50)),
            set(3, 5, &project(), Some(20)),
            set(4, 20, &run(), Some(9)),
        ];
        assert_eq!(
            told(&texts).budgets(&[], |_| true),
            [at(of_run, 9), at(of_project, 80)],
            "{RULES}"
        );
        let mut taken = texts.to_vec();
        taken.push(set(5, 30, &project(), None));
        assert_eq!(
            told(&taken).budgets(&[], |_| true),
            [at(of_run, 9)],
            "{RULES}"
        );
        taken.push(set(6, 40, &project(), Some(70)));
        assert_eq!(
            told(&taken).budgets(&[], |_| true),
            [at(of_run, 9), at(of_project, 70)],
            "{RULES}"
        );
    }

    #[test]
    fn an_account_is_the_listed_one_that_carries_the_fingerprint_and_one_of_no_list_holds_nothing()
    {
        let by_print = format!(
            r#"{{"kind":"account","account":{{"kind":"fingerprint","fingerprint":"{FINGERPRINT}"}}}}"#
        );
        let by_id = format!(
            r#"{{"kind":"account","account":{{"kind":"listed","account":"{}"}}}}"#,
            id::<AccountId>(0x800)
        );
        let of_account = Place::Account(id::<AccountId>(0x800));
        let texts = [
            set(1, 10, &by_id, Some(50)),
            set(2, 20, &by_print, Some(80)),
        ];
        let told = told(&texts);
        assert_eq!(
            told.budgets(&accounts(), |_| true),
            [at(of_account, 80)],
            "{RULES}"
        );
        assert_eq!(told.budgets(&[], |_| true), [at(of_account, 50)], "{RULES}");
    }

    #[test]
    fn a_reached_budget_is_the_first_that_says_so_of_its_day_and_its_cap() {
        let of_project = Place::Project(id::<ProjectId>(0x700));
        let texts = [
            reached(2, 12, &project(), 80, Some(2)),
            reached(1, 14, &project(), 80, Some(2)),
            reached(3, 13, &project(), 50, Some(2)),
            reached(4, 15, &run(), 9, None),
        ];
        let told = told(&texts);
        let stands = |budget: Budget, day: Option<Day>| {
            told.reached(&budget, day, (&Zone::utc(), &[]), |run| run)
        };
        assert_eq!(stands(at(of_project, 80), day(2)), Some(id(0x102)));
        assert_eq!(stands(at(of_project, 50), day(2)), Some(id(0x103)));
        assert_eq!(stands(at(of_project, 60), day(2)), None, "another cap");
        assert_eq!(stands(at(of_project, 80), day(1)), None, "another day");
        let of_run = at(Place::Run(id::<RunId>(0x200)), 9);
        assert_eq!(stands(of_run, None), Some(id(0x104)));
        let other = at(Place::Run(id::<RunId>(0x201)), 9);
        assert_eq!(stands(other, None), None, "another run");
    }

    #[test]
    fn another_cap_ends_what_was_said_of_the_persons_budget_and_not_of_one_of_a_file() {
        let of_project = Place::Project(id::<ProjectId>(0x700));
        let stands = |texts: &[String], cap: u64| {
            told(texts).reached(&at(of_project, cap), day(2), (&Zone::utc(), &[]), |run| run)
        };
        let mut texts = vec![
            set(1, 10, &project(), Some(80)),
            reached(2, 12, &project(), 80, Some(2)),
            // The file of the project has a cap of its own.
            reached(3, 13, &project(), 50, Some(2)),
            // The same cap again changes nothing.
            set(4, 14, &project(), Some(80)),
        ];
        assert_eq!(stands(&texts, 80), Some(id(0x102)), "{RULES}");
        texts.push(set(5, 20, &project(), Some(100)));
        texts.push(set(6, 30, &project(), Some(80)));
        assert_eq!(stands(&texts, 80), None, "it was raised since: {RULES}");
        assert_eq!(stands(&texts, 50), Some(id(0x103)), "one of a file");
        texts.push(reached(7, 31, &project(), 80, Some(2)));
        assert_eq!(stands(&texts, 80), Some(id(0x107)), "{RULES}");
        texts.push(set(8, 40, &project(), None));
        texts.push(set(9, 50, &project(), Some(80)));
        assert_eq!(stands(&texts, 80), None, "it was taken away since: {RULES}");
    }

    /// A run that was taken into another one has a budget by each name. What was said of a cap stands while one of
    /// them is that cap, so no second event says it.
    #[test]
    fn another_cap_ends_nothing_while_the_run_has_the_same_one_by_its_other_name() {
        let (own, into) = (id::<RunId>(0x200), id::<RunId>(0x201));
        let of_the_other = |text: String| text.replace(&own.to_string(), &into.to_string());
        let counts = |run| if run == own { into } else { run };
        let stands = |texts: &[String]| {
            let budget = at(Place::Run(into), 9);
            told(texts).reached(&budget, None, (&Zone::utc(), &[]), counts)
        };
        let mut texts = vec![
            set(1, 10, &run(), Some(9)),
            of_the_other(set(2, 11, &run(), Some(9))),
            reached(3, 12, &run(), 9, None),
            set(4, 13, &run(), Some(20)),
        ];
        assert_eq!(stands(&texts), Some(id(0x103)), "{RULES}");
        texts.push(of_the_other(set(5, 14, &run(), None)));
        assert_eq!(stands(&texts), None, "neither is that cap: {RULES}");
    }

    /// The log names a project by a run of it as well as by a budget, and an account by its own id alone.
    #[test]
    fn a_project_and_an_account_are_named_by_what_the_log_holds_of_them() {
        let listed = |n| {
            format!(
                r#"{{"kind":"account","account":{{"kind":"listed","account":"{}"}}}}"#,
                id::<AccountId>(n)
            )
        };
        let told = told(&[
            set(1, 10, &project(), None),
            reached(2, 11, &listed(0x800), 9, Some(2)),
            set(3, 12, &run(), Some(9)),
        ]);
        let projects = [0x700, 0x701].map(|n| told.names_project(id(n)));
        assert_eq!(projects, [true, false], "{RULES}");
        let named = [0x800, 0x801].map(|n| told.names_account(id(n)));
        assert_eq!(named, [true, false], "{RULES}");
        let mut begun = Told::default();
        let mut store = store();
        let text = started(4, 13, 0x200, 0x201);
        store.append(vec![text]).expect("the store takes a start");
        rebuild(&mut begun, &store.reader()).expect("the store in memory reads");
        let projects = [0x700, 0x701].map(|n| begun.names_project(id(n)));
        assert_eq!(projects, [true, false], "{RULES}");
    }

    /// Each event of a budget stands after all that the log says of it by then, so the order of the times is the
    /// one in which they were written. What the log says of another place moves no time.
    #[test]
    fn the_next_event_of_a_budget_stands_after_all_that_the_log_says_of_its_place() {
        let minute = |minute: u32, more: i64| {
            let at: Timestamp =
                (format!("2030-01-02T08:{minute:02}:00.000Z").parse()).expect("a time");
            Timestamp::from_unix_millis(at.unix_millis() + more).expect("a time")
        };
        let of_project = Place::Project(id::<ProjectId>(0x700));
        let (own, into) = (id::<RunId>(0x200), id::<RunId>(0x201));
        let told = told(&[
            set(1, 10, &project(), Some(80)),
            reached(2, 12, &project(), 80, Some(2)),
            set(3, 20, &run(), Some(9)),
        ]);
        let itself = |run| run;
        let after = |now, place| told.after(now, place, &[], itself);
        for (now, then) in [
            (minute(11, 0), minute(12, 1)),
            (minute(12, 0), minute(12, 1)),
            (minute(13, 0), minute(13, 0)),
        ] {
            assert_eq!(after(now, of_project), then, "{RULES}");
        }
        let now = minute(13, 0);
        assert_eq!(after(now, Place::Run(own)), minute(20, 1), "{RULES}");
        assert_eq!(after(now, Place::Run(into)), now, "another run: {RULES}");
        // A run that was taken into another one counts as that one.
        let joined = |run| if run == own { into } else { run };
        let after = told.after(now, Place::Run(into), &[], joined);
        assert_eq!(after, minute(20, 1), "{RULES}");
    }

    #[test]
    fn what_the_log_tells_does_not_hang_on_the_order_in_which_it_came() {
        let texts = [
            set(1, 10, &project(), Some(80)),
            set(2, 20, &run(), None),
            reached(3, 12, &project(), 80, Some(2)),
            // The same id comes again as another cap.
            set(1, 9, &project(), Some(70)),
            // Two starts of one run, and an id that is of another kind when it comes again.
            started(4, 1, 0x210, 0x211),
            started(5, 2, 0x210, 0x212),
            started(2, 3, 0x213, 0x210),
            set(5, 4, &run(), Some(9)),
        ];
        check_order_of_arrival(store, Told::default, Told::clone, &texts);
    }

    /// The first event of an id is the one with the earlier time, as the store holds it.
    #[test]
    fn an_event_that_comes_again_as_another_kind_says_nothing_any_more_of_what_it_was() {
        let mut store = store();
        let mut told = Told::default();
        let mut reached = None;
        let mut comes = |text: String| {
            store.append(vec![text]).expect("the store takes a text");
            let reader = store.reader();
            let caught = catch_up(&mut told, &reader, reached.as_ref());
            reached = caught.expect("the store in memory reads");
            told.clone()
        };
        let of_run = id::<RunId>(0x210);
        assert_eq!(
            comes(set(1, 20, &project(), Some(80)))
                .budgets(&[], |_| true)
                .len(),
            1
        );
        let as_run = comes(started(1, 10, 0x210, 0x211));
        assert_eq!(
            as_run.budgets(&[], |_| true),
            [],
            "the cap is no more: {RULES}"
        );
        let above = as_run.run(of_run).map(|run| run.parent);
        assert_eq!(above, Some(Some(id(0x211))), "{RULES}");
        let as_cap = comes(set(1, 5, &project(), Some(50)));
        assert_eq!(as_cap.run(of_run), None, "the run is no more: {RULES}");
        assert_eq!(as_cap.budgets(&[], |_| true).len(), 1, "{RULES}");
    }

    #[test]
    fn of_two_starts_of_a_run_the_earlier_says_what_it_is() {
        for order in [[0, 1], [1, 0]] {
            let texts = [started(1, 20, 0x210, 0x211), started(2, 10, 0x210, 0x212)];
            let mut store = store();
            for n in order {
                let text = texts[n].clone();
                store.append(vec![text]).expect("the store takes a text");
            }
            let mut told = Told::default();
            rebuild(&mut told, &store.reader()).expect("the store in memory reads");
            let above = told.run(id(0x210)).and_then(|run| run.parent);
            assert_eq!(above, Some(id(0x212)), "{order:?}: {RULES}");
        }
    }
}
