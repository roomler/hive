//! The requests for a permission that a rule refused, for which the inbox raises no item.
//!
//! The harness gets the refusal as the answer to its hook and does not ask the person, so an item
//! would wait for an answer that nobody takes. The request stays open in the log until the harness
//! says what became of it or its turn ends, and every job of the writer asks the inbox which open
//! requests have no item yet. So the writer keeps, for each of those, whether a rule refused it
//! ([`Settled`]): the job of the hook says so of the requests that it takes, and of any other, as
//! after a start of the daemon, the log is read once.
//!
//! In the log the refusal is a `rule.decided` that denied at the point of a permission. The job of
//! a hook writes the decisions right behind the request, in one batch and with the time of the
//! hook, and the decision names no call at that point, so the two are paired by their place: the
//! read begins at the request and ends at the next request of the session or at its first event of
//! another time ([`in_the_log`]). It costs the same however long the session is, since the thread
//! of the writer waits for it. A decision that a rule only reports, or that the harness could not
//! take, refused nothing. A rule that holds a request leaves it to the person, so its item stands.
//!
//! Where the refusal did not reach the harness in time, the hook comes from the spool, and its job
//! takes the refusal back (`ruled.rs`, [`by_the_shim`](crate::daemon::ruled::by_the_shim)). That
//! stands anywhere behind the request, so it is looked up by its id, which derives from the id of
//! the refusal, and no log is read for it. The shim may have refused the request itself, by the rule
//! that closed the point: that decision stands right behind what is taken back, so the read goes on
//! from there.

use std::collections::BTreeMap;
use std::num::NonZeroUsize;

use hive_core::event::rule::{Asked, Done};
use hive_core::event::{Data, Event, EventId, ReadEvent};
use hive_orch::inbox::record::{Inbox, Request};
use hive_rules::contract::Point;
use hive_rules::points;
use hive_store::contract::{Entry, Reader, Scope, StoreError};
use uuid::Uuid;

use crate::daemon::ruled::taken_back_at;

/// The events behind a request that one read of the log gives: more than the rules that decide on
/// one request, so that one read finds the end.
const PAGE: NonZeroUsize = NonZeroUsize::new(64).expect("a page holds events");

/// Whether a rule refused each open request for a permission that has no item.
#[derive(Default, Debug)]
pub struct Settled(BTreeMap<EventId, bool>);

impl Settled {
    /// The job of a hook takes the requests among `events`, and a rule `refused` what passed.
    pub fn take(&mut self, events: &[Event], refused: bool) {
        let requests = events
            .iter()
            .filter(|event| matches!(event.data, Data::PermissionRequested(_)));
        self.0.extend(requests.map(|event| (event.id, refused)));
    }

    /// Looks up in the log each request of `inbox` that has no item and of which nothing is known,
    /// through `read`, and forgets those that need none any more.
    ///
    /// # Errors
    ///
    /// Where a read of the log fails.
    pub fn look_up(
        &mut self,
        inbox: &Inbox,
        mut read: impl FnMut(&Request) -> Result<bool, StoreError>,
    ) -> Result<(), StoreError> {
        let mut open = BTreeMap::new();
        for request in inbox.unasked() {
            let refused = match self.0.get(&request.event) {
                Some(refused) => *refused,
                None => read(request)?,
            };
            open.insert(request.event, refused);
        }
        self.0 = open;
        Ok(())
    }

    /// Whether a rule refused `request`.
    pub fn is_refused(&self, request: EventId) -> bool {
        self.0.get(&request).copied().unwrap_or(false)
    }
}

/// Whether the log that `reader` reads holds the refusal of `request` by a rule, right behind the
/// request (the module doc).
///
/// # Errors
///
/// Where a read fails.
pub fn in_the_log(reader: &dyn Reader, request: &Request) -> Result<bool, StoreError> {
    let Some(asked) = reader.get(Uuid::from_bytes(*request.event.as_bytes()))? else {
        return Ok(false);
    };
    let scope = Scope::Session(request.session);
    let mut after = Some(asked.position);
    'behind: loop {
        let page = reader
            .read(&scope, after.as_ref(), PAGE)
            .map_err(StoreError::new)?;
        for entry in &page.entries {
            let Entry::Event(stored) = entry else {
                continue;
            };
            let ReadEvent::Read(event) = &stored.event else {
                continue;
            };
            if event.at != request.at || matches!(event.data, Data::PermissionRequested(_)) {
                return Ok(false);
            }
            if refuses(event) {
                let Some(back) = taken_back_at(event, reader)? else {
                    return Ok(true);
                };
                after = Some(back);
                continue 'behind;
            }
        }
        if !page.more {
            return Ok(false);
        }
        after = page.until;
    }
}

/// Whether `event` refuses a permission.
fn refuses(event: &Event) -> bool {
    let Data::RuleDecided(decided) = &event.data else {
        return false;
    };
    decided.point == points::stored(Point::PermissionRequested)
        && decided.asked == Asked::Deny
        && matches!(decided.done, Done::Applied | Done::Unreached)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use hive_core::clock::draw;
    use hive_core::event::EventId;
    use hive_core::id::{ProjectId, RunId};
    use hive_core::name::RunName;
    use hive_store::contract::{
        Appended, Counts, Difference, MemoryStore, Page, Position, ReadError, Store, StoreId,
        Stored, Writer,
    };

    use super::*;
    use crate::daemon::stamp::StampClock;
    use crate::rules::ids::RuleEntropy;

    /// An id of the kind `T` from the number `n`.
    fn id<T: core::str::FromStr>(n: u32) -> T {
        format!(
            "019af463-8f9b-7{:03x}-8203-0405060708{:02x}",
            n >> 8,
            n & 0xff
        )
        .parse()
        .unwrap_or_else(|_| panic!("the id {n} of a test reads"))
    }

    /// The text of the event number `n` of the session at the second `second`: of the source
    /// `source`, of the kind `kind` and with `data`.
    fn event(n: u32, second: u32, source: &str, kind: &str, data: &str) -> String {
        format!(
            r#"{{"id":"{}","at":"2030-01-01T08:00:{second:02}.000Z","node":"{}","source":"{source}","run":"{}","agent":"{}","session":"{}","turn":"{}","actor":null,"kind":"{kind}","version":1,"data":{data}}}"#,
            id::<EventId>(n),
            id::<Uuid>(0x500),
            id::<Uuid>(0x200),
            id::<Uuid>(0x300),
            id::<Uuid>(0x400),
            id::<Uuid>(0x600),
        )
    }

    /// The text of the decision number `n` of a rule at the second `second`, at the stored point
    /// `point`: it asked for `asked`, and `done` was done with it.
    fn decided(n: u32, second: u32, point: &str, asked: &str, done: &str) -> String {
        let data = format!(
            r#"{{"rule":"made-up","project":null,"point":"{point}","call":null,"asked":"{asked}","done":"{done}","took":3}}"#
        );
        event(n, second, "hive", "rule.decided", &data)
    }

    /// The text of the request number `n` at the second 20.
    fn asked(n: u32) -> String {
        let data = r#"{"harness_id":null,"tool":"Bash","class":"execute"}"#;
        event(n, 20, "hook", "permission.requested", data)
    }

    /// The request of [`asked`], as the inbox keeps it.
    fn request(n: u32) -> Request {
        Request {
            event: id(n),
            at: "2030-01-01T08:00:20.000Z".parse().expect("a time"),
            run: Some(id(0x200)),
            agent: Some(id(0x300)),
            session: id(0x400),
            turn: id(0x600),
            harness_id: None,
            tool: "Bash".to_owned().try_into().expect("a tool"),
            class: None,
        }
    }

    /// A reader that counts the pages that it gives.
    struct Counting<R>(R, Cell<u32>);

    impl<R: Reader> Reader for Counting<R> {
        fn store(&self) -> StoreId {
            self.0.store()
        }

        fn read(
            &self,
            scope: &Scope,
            after: Option<&Position>,
            limit: NonZeroUsize,
        ) -> Result<Page, ReadError> {
            self.1.set(self.1.get() + 1);
            self.0.read(scope, after, limit)
        }

        fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
            self.0.get(id)
        }

        fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
            self.0.difference(id)
        }

        fn run_named(
            &self,
            project: ProjectId,
            name: &RunName,
        ) -> Result<Option<RunId>, StoreError> {
            self.0.run_named(project, name)
        }

        fn counts(&self) -> Result<Counts, StoreError> {
            self.0.counts()
        }
    }

    /// Whether a log of `texts` holds the refusal of each request of `requests`, and how many pages
    /// were read for them all.
    fn refused(texts: Vec<String>, requests: &[u32]) -> (Vec<bool>, u32) {
        let mut store = MemoryStore::new(StoreId::from_uuid(id(0x800)));
        let took = store.append(texts).expect("the store takes the log");
        for one in &took {
            assert!(matches!(one, Appended::New(_)), "{one:?}");
        }
        let reader = Counting(store.reader(), Cell::new(0));
        let is = (requests.iter())
            .map(|n| in_the_log(&reader, &request(*n)).expect("the log reads"))
            .collect();
        (is, reader.1.get())
    }

    const PERMISSION: &str = "permission.before_ask";

    /// The log tells the refusal of a request by the point and by what was asked and done, and by
    /// its place behind the request: no decision of another time is one, and none before the
    /// request.
    #[test]
    fn a_refusal_in_the_log_stands_behind_its_request() {
        for (case, second, point, ask, done, is) in [
            ("applied", 20, PERMISSION, "deny", "applied", true),
            ("not reached", 20, PERMISSION, "deny", "unreached", true),
            ("not able", 20, PERMISSION, "deny", "unable", false),
            ("held", 20, PERMISSION, "hold", "applied", false),
            (
                "of a call",
                20,
                "tool.before_call",
                "deny",
                "applied",
                false,
            ),
            ("of another time", 21, PERMISSION, "deny", "applied", false),
        ] {
            let texts = vec![asked(1), decided(2, second, point, ask, done)];
            assert_eq!(refused(texts, &[1]).0, [is], "{case}");
        }
        let before = vec![decided(2, 20, PERMISSION, "deny", "applied"), asked(1)];
        assert_eq!(refused(before, &[1]).0, [false], "before the request");
        assert_eq!(refused(Vec::new(), &[1]).0, [false], "no such request");
    }

    /// Two requests of one turn in one millisecond are told apart by their place, whichever of them
    /// was refused.
    #[test]
    fn two_requests_of_one_time_are_told_apart_by_their_place() {
        let deny = |n| decided(n, 20, PERMISSION, "deny", "applied");
        let hold = |n| decided(n, 20, PERMISSION, "hold", "applied");
        let texts = vec![asked(1), deny(2), asked(3), hold(4)];
        assert_eq!(refused(texts, &[1, 3]).0, [true, false]);
        let texts = vec![asked(1), hold(2), asked(3), deny(4)];
        assert_eq!(refused(texts, &[1, 3]).0, [false, true]);
    }

    /// The read costs one page, whatever stands before the request in its session and behind it.
    #[test]
    fn the_read_costs_one_page_of_a_long_session() {
        let pages = u32::try_from(PAGE.get()).expect("a page") * 3;
        let of = |from: u32, second: u32| {
            (from..from + pages)
                .map(move |n| decided(n, second, "tool.before_call", "deny", "applied"))
        };
        for (behind, is) in [
            (Some(decided(2, 20, PERMISSION, "deny", "applied")), true),
            (None, false),
        ] {
            let mut texts: Vec<String> = of(0x1000, 10).collect();
            texts.push(asked(1));
            texts.extend(behind);
            texts.extend(of(0x2000, 30));
            assert_eq!(refused(texts, &[1]), (vec![is], 1));
        }
    }

    /// A refusal that the shim took back refused nothing, wherever in the log that stands. The read
    /// goes on behind it, where the refusal of the shim itself is.
    #[test]
    fn a_refusal_that_the_shim_took_back_refused_nothing() {
        let of = |n: u32| (n..n + 200).map(|n| decided(n, 30, PERMISSION, "deny", "applied"));
        for (own, is, pages) in [
            (None, false, 2),
            (
                Some(decided(3, 20, PERMISSION, "deny", "unreached")),
                true,
                2,
            ),
        ] {
            let made: EventId = id(2);
            let clock = StampClock(request(1).at);
            let back: EventId = draw(&clock, &RuleEntropy::of_the_shim(*made.as_bytes()))
                .expect("an id")
                .id(EventId::new);
            let back = decided(4, 20, PERMISSION, "deny", "unable")
                .replace(&id::<EventId>(4).to_string(), &back.to_string());
            let mut texts = vec![asked(1), decided(2, 20, PERMISSION, "deny", "applied")];
            texts.extend(of(0x1000));
            texts.push(back);
            texts.extend(own);
            texts.extend(of(0x2000));
            assert_eq!(refused(texts, &[1]), (vec![is], pages));
        }
    }

    /// Where more rules decided on one request than a page holds, the read goes on.
    #[test]
    fn a_refusal_behind_more_decisions_than_a_page_holds_is_found() {
        let holds = u32::try_from(PAGE.get()).expect("a page") + 1;
        let mut texts = vec![asked(1)];
        texts.extend(
            (0x1000..0x1000 + holds).map(|n| decided(n, 20, PERMISSION, "hold", "applied")),
        );
        texts.push(decided(2, 20, PERMISSION, "deny", "applied"));
        assert_eq!(refused(texts, &[1]), (vec![true], 2));
    }
}
