//! How many requests the sessions of each project sent a day, and at which prices, as the saving of a
//! proposal is reckoned by ([`super::measure`]).
//!
//! It is a fold of the requests that ended since a point in time. A request that read something from the cache
//! read the opening block from it. One that read nothing and wrote to the cache wrote the opening block, as the
//! first of a session does and each that finds the cache cold. One that did neither is left out: nothing says
//! what it paid the opening block at.
//!
//! So the saving is an estimate. What is left out makes it smaller. The mean of a day is rounded to the nearest
//! for each project, model and price by itself, which can make it larger where the requests are few: four in a
//! week are told as one a day.
//!
//! The price is that of the model today, under no condition, since the saving is one of the days to come. A model
//! that the table does not price is left out. No price is guessed.

use std::collections::BTreeMap;
use std::num::NonZeroU64;

use hive_core::cost::{Money, PriceTable, TokenClass, TokenCounts};
use hive_core::event::{Data, EventId, ReadEvent};
use hive_core::id::{ProjectId, RunId};
use hive_core::placement::DialSetting;
use hive_core::time::Timestamp;
use hive_store::contract::{Projection, Reads, Stored};

use super::measure::Load;

/// The kinds of events that the fold reads.
pub const KINDS: &[&str] = &["run.started", "model_request.completed"];

/// The requests since a point in time.
pub struct Requests {
    since: Timestamp,
    projects: BTreeMap<RunId, ProjectId>,
    /// Each by the id of its event, so that one that comes again counts once.
    each: BTreeMap<EventId, (RunId, DialSetting, TokenClass)>,
}

impl Requests {
    /// No request, for a fold of those that ended at `since` or later.
    pub fn since(since: Timestamp) -> Self {
        Self {
            since,
            projects: BTreeMap::new(),
            each: BTreeMap::new(),
        }
    }

    /// The requests of a day of each project, as a mean of `days`, at the prices of `prices` at `now`.
    pub fn loads(&self, days: NonZeroU64, prices: &PriceTable, now: Timestamp) -> Vec<Load> {
        let mut counts: BTreeMap<(ProjectId, &str, TokenClass), (&DialSetting, u64)> =
            BTreeMap::new();
        for (run, model, class) in self.each.values() {
            if let Some(project) = self.projects.get(run) {
                let count = counts.entry((*project, model.as_str(), *class));
                count.or_insert((model, 0)).1 += 1;
            }
        }
        let priced = counts.into_iter().filter_map(|(of, (model, count))| {
            let (project, _, class) = of;
            let row = prices.row(model, class, now, &[], 0).ok()??;
            // To the nearest: a project with a request a week has none a day.
            let a_day = count.saturating_add(days.get() / 2) / days;
            let none = (0, Money::ZERO);
            let of_the_price = (a_day, row.per_million);
            let (reads, writes) = match class {
                TokenClass::CacheRead {} => (of_the_price, none),
                _ => (none, of_the_price),
            };
            (a_day > 0).then_some(Load {
                project,
                reads: reads.0,
                read: reads.1,
                writes: writes.0,
                written: writes.1,
            })
        });
        priced.collect()
    }
}

/// The class of the tokens at which a request paid the opening block, `None` where nothing says it. Of several
/// lifetimes it is the longest, since what stands first in the prompt is kept the longest.
fn paid_at(tokens: &TokenCounts) -> Option<TokenClass> {
    if tokens.cache_read.get() > 0 {
        return Some(TokenClass::CacheRead {});
    }
    // Those that were written stand with the shortest lifetime first.
    let lifetime = tokens.cache_write.last()?.lifetime;
    Some(TokenClass::CacheWrite { lifetime })
}

impl Projection for Requests {
    fn name(&self) -> &'static str {
        "requests-a-day"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, event: &Stored) {
        let ReadEvent::Read(event) = &event.event else {
            return;
        };
        let Some(run) = event.run else {
            return;
        };
        match &event.data {
            Data::RunStarted(started) => {
                self.projects.insert(run, started.project);
            }
            Data::ModelRequestCompleted(request) if event.at >= self.since => {
                match paid_at(&request.tokens) {
                    Some(class) => {
                        let one = (run, request.model.clone(), class);
                        self.each.insert(event.id, one);
                    }
                    None => {
                        self.each.remove(&event.id);
                    }
                }
            }
            _ => {}
        }
    }

    fn reset(&mut self) {
        *self = Self::since(self.since);
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use hive_core::clock::Draw;
    use hive_store::contract::{
        Entry, MemoryStore, Reader as _, Scope, Store as _, StoreId, Writer as _, rebuild,
    };
    use serde_json::{Value, json};

    use super::*;

    const DAY: i64 = 24 * 60 * 60 * 1_000;
    const WEEK: NonZeroU64 = NonZeroU64::new(7).expect("it is not zero");

    /// The time `day` days after the first, on which the log begins.
    fn day(day: i64) -> Timestamp {
        Timestamp::from_unix_millis(1_900_000_000_000 + day * DAY).expect("a time")
    }

    fn made(n: usize) -> String {
        format!("019a3c00-0000-7000-8000-{n:012x}")
    }

    /// A load: its project, its reads and its writes.
    type Of = (ProjectId, (u64, Money), (u64, Money));

    #[derive(Default)]
    struct Log(Vec<String>);

    impl Log {
        /// A run of a project, both by a number.
        fn run(&mut self, run: usize, project: usize) {
            let data = json!({
                "project": made(project), "name": "one", "trigger": "person", "parent": null, "step": null,
                "loop": null, "shape": null, "ticket": null, "owner": made(9),
            });
            let actor = json!({ "kind": "person", "person": made(9) });
            self.push(run, day(0), "run.started", (actor, 1), data);
        }

        /// So many requests of a run, each with what it read from the cache and what it wrote with a lifetime.
        fn asked(
            &mut self,
            times: usize,
            at: Timestamp,
            of: (usize, &str),
            tokens: (u64, &[(u64, u64)]),
        ) {
            let (run, model) = of;
            let written = tokens.1.iter();
            let written: Vec<Value> = written
                .map(|(lifetime, tokens)| json!({ "lifetime": lifetime, "tokens": tokens }))
                .collect();
            let tokens =
                json!({ "input": 1, "output": 1, "cache_read": tokens.0, "cache_write": written });
            let billing = json!({ "conditions": [], "uses": [], "uses_unreported": true });
            for _ in 0..times {
                let data = json!({ "harness_id": null, "model": model, "tokens": tokens, "billing": billing });
                self.push(run, at, "model_request.completed", (Value::Null, 2), data);
            }
        }

        fn push(
            &mut self,
            run: usize,
            at: Timestamp,
            kind: &str,
            (actor, version): (Value, u32),
            data: Value,
        ) {
            let is_run = kind == "run.started";
            let of = |n: usize| (!is_run).then(|| made(n));
            let event = json!({
                "id": made(0x9000 + self.0.len()), "at": at, "node": made(8), "source": "hive",
                "run": made(0x100 + run), "agent": of(5), "session": of(6), "turn": of(7),
                "actor": actor, "kind": kind, "version": version, "data": data,
            });
            let text = event.to_string();
            let read = ReadEvent::from_text(serde_json::from_str(&text).expect("JSON"));
            assert!(matches!(read, Ok(ReadEvent::Read(_))), "{read:?}");
            self.0.push(text);
        }

        /// A store with the log alone.
        fn stored(&self) -> MemoryStore {
            let mut store = MemoryStore::new(StoreId::new(Draw::given(day(0), [7; 10])));
            store.append(self.0.clone()).expect("the store appends");
            store
        }

        /// Gives the fold each event of the log once more, whatever it read before.
        fn again(&self, requests: &mut Requests) {
            let page = NonZeroUsize::new(100).expect("it is not zero");
            let read = self.stored().reader().read(&Scope::All, None, page);
            let read = read.expect("the store reads");
            assert!(!read.more, "the log is one page");
            for event in read.entries.iter().filter_map(Entry::event) {
                requests.apply(event);
            }
        }

        /// The loads of the week before the eighth day.
        fn loads(&self) -> Vec<Of> {
            let mut requests = Requests::since(day(1));
            rebuild(&mut requests, &self.stored().reader()).expect("the store reads");
            of_the_week(&requests)
        }
    }

    fn of_the_week(requests: &Requests) -> Vec<Of> {
        let loads = requests.loads(WEEK, &prices(), day(8)).into_iter();
        let shown = loads.map(|one| {
            (
                one.project,
                (one.reads, one.read),
                (one.writes, one.written),
            )
        });
        shown.collect()
    }

    fn dollars(text: &str) -> Money {
        Money::from_dollars(text).expect("an amount")
    }

    fn project(n: usize) -> ProjectId {
        made(n).parse().expect("an id")
    }

    /// A table with one model, whose price of a read falls on the seventh day, and with another one that has a
    /// price in the fast mode alone.
    fn prices() -> PriceTable {
        let row = |model: &str, class: Value, from: Timestamp, price: u64| {
            json!({
                "model": model, "class": class, "conditions": [], "prompt_above": null, "from": from,
                "per_million": price,
            })
        };
        let read = || json!({ "kind": "cache_read" });
        let write = |lifetime: u64| json!({ "kind": "cache_write", "lifetime": lifetime });
        let mut fast = row("quick-model", read(), day(0), 100_000);
        fast["conditions"] = json!([{ "name": "speed", "setting": "fast" }]);
        let table = json!({
            "as_of": day(0), "neutral": [], "uses": [],
            "tokens": [
                row("deep-model", read(), day(0), 900_000),
                row("deep-model", read(), day(7), 500_000),
                row("deep-model", write(300_000), day(0), 6_250_000),
                row("deep-model", write(3_600_000), day(0), 10_000_000),
                fast,
            ],
        });
        serde_json::from_value(table).expect("a table")
    }

    const NONE: (u64, Money) = (0, Money::ZERO);

    #[test]
    fn the_requests_of_a_day_are_told_with_the_price_that_each_paid_the_opening_block_at() {
        let mut log = Log::default();
        log.run(1, 1);
        log.run(2, 2);
        log.run(3, 1);
        let deep = "deep-model";
        log.asked(70, day(2), (1, deep), (9_000, &[(300_000, 40)]));
        log.asked(14, day(3), (3, deep), (9_000, &[]));
        // Written, with the longer of two lifetimes, and with one alone.
        log.asked(
            21,
            day(4),
            (1, deep),
            (0, &[(300_000, 40), (3_600_000, 9_000)]),
        );
        log.asked(7, day(4), (1, deep), (0, &[(300_000, 40)]));
        log.asked(7, day(5), (2, deep), (9_000, &[]));
        assert_eq!(
            log.loads(),
            [
                (project(1), (12, dollars("0.5")), NONE),
                (project(1), NONE, (1, dollars("6.25"))),
                (project(1), NONE, (3, dollars("10"))),
                (project(2), (1, dollars("0.5")), NONE),
            ]
        );
    }

    /// The events of the logs have the same ids, so each request comes again, with another text.
    #[test]
    fn a_request_that_comes_again_counts_once_and_by_its_last_text() {
        let of = |tokens: (u64, &[(u64, u64)])| {
            let mut log = Log::default();
            log.run(1, 1);
            log.asked(7, day(2), (1, "deep-model"), tokens);
            log
        };
        let read = of((9_000, &[]));
        let mut requests = Requests::since(day(1));
        for _ in 0..2 {
            read.again(&mut requests);
            let one_a_day = (project(1), (1, dollars("0.5")), NONE);
            assert_eq!(of_the_week(&requests), [one_a_day]);
        }
        of((0, &[(300_000, 40)])).again(&mut requests);
        let written = (project(1), NONE, (1, dollars("6.25")));
        assert_eq!(of_the_week(&requests), [written]);
        of((0, &[])).again(&mut requests);
        assert_eq!(of_the_week(&requests), [], "it says no price any more");
        // A fold that begins anew forgets what it read.
        read.again(&mut requests);
        let empty = Log::default().stored();
        rebuild(&mut requests, &empty.reader()).expect("the store reads");
        read.again(&mut requests);
        assert_eq!(of_the_week(&requests).len(), 1);
        rebuild(&mut requests, &empty.reader()).expect("the store reads");
        assert_eq!(of_the_week(&requests), []);
    }

    #[test]
    fn what_says_no_price_or_no_day_is_left_out() {
        let mut log = Log::default();
        log.run(1, 1);
        // Before the week.
        log.asked(70, day(0), (1, "deep-model"), (9_000, &[]));
        // Neither read nor written.
        log.asked(70, day(2), (1, "deep-model"), (0, &[]));
        // A model without a price, and one that has none without a condition.
        log.asked(70, day(2), (1, "other-model"), (9_000, &[]));
        log.asked(70, day(2), (1, "quick-model"), (9_000, &[]));
        // A run that nobody started.
        log.asked(70, day(2), (4, "deep-model"), (9_000, &[]));
        // Three in a week are nearer to none a day, and four to one.
        log.asked(3, day(2), (1, "deep-model"), (9_000, &[]));
        assert_eq!(log.loads(), []);
        log.asked(1, day(1), (1, "deep-model"), (9_000, &[]));
        assert_eq!(log.loads(), [(project(1), (1, dollars("0.5")), NONE)]);
    }
}
