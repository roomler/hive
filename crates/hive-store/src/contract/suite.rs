//! The tests every store passes, written once, and the check of the order of arrival that every
//! projection passes.
//!
//! A crate with a store runs the tests with one line in a test module, given a function that makes
//! a new, empty store with an id of its own, and one that makes a copy of a store as a restore
//! leaves it, the same id and the same events: `hive_store::store_suite!(make, copy);`. It names
//! this crate with the feature under its `[dev-dependencies]` alone,
//! `hive-store = { path = "../hive-store", features = ["suite"] }`, so the binary holds no code of
//! the suite and no generator. Each test of the suite becomes a test of that crate by its name, and
//! a test added here later runs there without a change. The store in memory runs them in this
//! crate.
//!
//! A crate with a projection runs [`check_order_of_arrival`] on its own events.
//!
//! The events come from the generators of `hive-core`, events of every kind and texts that a
//! reader keeps unread, and the property tests run from its one configuration,
//! `hive_core::strategy::config()`. Four differences between two events of one id are tests of
//! their own, as `hive-core` names them, since a generator does not make them by chance. A failing
//! test names the rule that the store broke and the doc that states it, says what to mend, and
//! gives the smallest case that shows it.

use core::any::type_name;
use core::fmt::Debug;
use core::num::{NonZeroU64, NonZeroUsize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use hive_core::body::BodyRef;
use hive_core::event::secret::Door;
use hive_core::event::{Data, Event, KindName, ReadEvent, Stated};
use hive_core::id::{AgentId, ProjectId, RunId, SessionId};
use hive_core::name::RunName;
use hive_core::strategy::{self as generate, config};
use proptest::prelude::*;
use proptest::sample::select;
use proptest::strategy::ValueTree;
use proptest::test_runner::{TestCaseError, TestError, TestRunner};
use serde_json::value::RawValue;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::blobs::{BlobError, Blobs, Checked, NoSanitizer, NotPassed, Passed, Sanitizer};
use super::events::{
    Appended, Claim, Counts, Earlier, Entry, KindOrFamily, NotGiven, Part, ReadError, Reader,
    Refusal, Scope, Store, StoreError, Stored,
};
use super::held::{Candidate, held_first};
use super::position::{Position, Stale};
use super::projection::{Projection, Reads, catch_up, rebuild};

/// Makes every test of the suite a test of the calling crate, given a function that makes a new,
/// empty store with an id of its own, and a function that makes a copy of a store as a restore
/// leaves it: the same id, and the same events and changes, which the copy and the store then
/// take apart. The store in memory gives `MemoryStore::copy`.
#[macro_export]
macro_rules! store_suite {
    ($make:expr, $copy:expr) => {
        $crate::store_suite!(@copies $make, $copy;
            a_copy_refuses_the_positions_of_another_copy_after_they_differ,
            a_cursor_across_a_restore_is_stale,
        );
        $crate::store_suite!(@tests $make;
            appending_twice_equals_appending_once,
            a_projection_is_the_same_whatever_order_its_events_arrived_in,
            a_projection_that_takes_an_event_in_place_equals_one_rebuilt,
            a_rebuilt_projection_equals_one_kept_up,
            the_held_event_does_not_depend_on_arrival_order,
            a_part_this_build_cannot_read_stands_after_every_part_it_reads,
            the_held_event_does_not_depend_on_what_this_build_reads,
            a_source_that_this_build_does_not_name_is_placed_by_its_name,
            an_event_is_read_back_as_the_text_that_came,
            an_unread_event_is_kept_as_it_came,
            a_text_that_is_no_event_is_refused_and_the_batch_goes_on,
            events_of_one_id_that_differ_in_source_and_time_are_no_difference,
            a_class_null_in_one_and_named_in_the_other_is_a_difference,
            a_turn_left_out_in_one_is_a_difference,
            a_run_derived_in_one_and_made_in_the_other_is_a_difference,
            a_cache_write_under_another_lifetime_is_a_difference,
            a_read_gives_each_id_once_in_the_order_of_positions,
            a_replaced_event_moves_to_a_new_position,
            a_read_says_when_an_id_comes_again,
            a_read_by_run_or_session_holds_unread_events,
            a_follower_of_a_scope_ends_with_what_a_new_reader_gets,
            the_ids_of_a_scope_are_those_that_a_read_of_it_gives,
            the_events_of_a_kind_are_those_that_a_read_of_every_event_gives,
            a_follower_of_some_kinds_is_given_what_it_needs_of_a_read_of_every_event,
            the_earlier_places_of_an_id_are_those_that_reads_gave,
            every_append_is_answered_and_counted_as_the_rules_say,
            a_reader_sees_every_append_that_returned,
            a_position_reads_back_from_its_text,
            a_position_of_another_store_is_stale,
            a_position_ahead_of_the_store_is_stale,
            a_claimed_name_stays_with_its_run,
            a_start_claims_a_free_name_and_is_kept_under_a_held_one,
            a_start_claims_its_name_whether_its_text_is_held_or_not,
            the_events_held_do_not_depend_on_the_order_of_the_texts,
            a_body_is_stored_only_with_a_pass,
            the_sanitizer_of_phase_one_passes_nothing,
            one_body_put_twice_has_one_reference,
            an_unknown_reference_is_unknown,
        );
    };
    (@copies $make:expr, $copy:expr; $($test:ident),* $(,)?) => {
        $(
            #[test]
            fn $test() {
                $crate::contract::suite::$test($make, $copy);
            }
        )*
    };
    (@tests $make:expr; $($test:ident),* $(,)?) => {
        $(
            #[test]
            fn $test() {
                $crate::contract::suite::$test($make);
            }
        )*
    };
}

/// Where the rules of appending are stated.
const APPEND: &str = "the doc of Writer::append in crates/hive-store/src/contract/events.rs";
/// Where the rules of reading are stated.
const READ: &str = "the doc of Reader::read in crates/hive-store/src/contract/events.rs";
/// Where the rule of the held event is stated.
const HELD: &str = "the doc of held_first in crates/hive-store/src/contract/held.rs";
/// Where the rules of a position are stated.
const POSITION: &str = "the doc of Position in crates/hive-store/src/contract/position.rs";
/// Where the rules of bodies are stated.
const BLOBS: &str = "the doc of Blobs in crates/hive-store/src/contract/blobs.rs";

// The check of the order of arrival, for every projection.

/// Holds a projection to its rule: its state depends on the set of events that a store holds, and
/// never on the order in which they came, the batches they came in, an event that came twice, or
/// the points at which it was caught up.
///
/// It is given a way to make a new, empty store, a way to make a new projection, the state of a
/// projection as a value that compares (two states are equal where the projection says the same),
/// and the texts of events of the kinds the projection reads, as a store takes them: from the
/// generators of `hive-core`, or written by hand for a case that a generator does not make by
/// chance, such as an event that this build keeps unread or one of another version. Any texts
/// will do: two starts of runs under one name are kept as every event is, and a text that is no
/// event is refused by every store alike.
///
/// From the one configuration of the property tests, `hive_core::strategy::config()`, it draws
/// many cases. Each appends the texts in another order, in batches of several sizes, some of them
/// twice, with twins of some under the same id that differ from them in their data or their tree
/// (the four differences between two events of one id that `hive-core` names, and a session left
/// out) and in their source and time, so that an event the projection took is replaced by one
/// that says something else, or is kept out. It catches the projection up ([`catch_up`]) at
/// points in between and at the end. The state kept up must equal the state of a projection
/// rebuilt ([`rebuild`]) from the same store, and the state of one rebuilt from a store that took
/// the same texts in their given order.
///
/// It relies on the store: every change takes a position after every other, every id holds the
/// event that `held_first` puts first, and a reader that follows the store is told when an id
/// comes again. It checks that first, in each case, and where the store breaks it, it names the
/// store and not the projection: run the suite of the store (`store_suite!`) on it.
///
/// A projection that sums or counts passes it without keeping anything by the id of an event:
/// [`catch_up`] rebuilds it where an event comes again. A projection that takes an event in place
/// ([`Projection::replace`]) passes it where it drops what the earlier event of the id gave.
///
/// It panics where the projection or the store breaks its rule, with what it found and the
/// smallest case.
pub fn check_order_of_arrival<S, P, T>(
    make_store: impl Fn() -> S,
    make_projection: impl Fn() -> P,
    state: impl Fn(&P) -> T,
    texts: &[String],
) where
    S: Store,
    P: Projection,
    T: PartialEq + Debug,
{
    arrival(
        "check_order_of_arrival",
        &make_store,
        &make_projection,
        &state,
        Just(texts.to_vec()).boxed(),
    );
}

/// What a failure of the check of the order of arrival starts with where the store and not the
/// projection broke a rule.
const STORE_FAULT: &str = "The store under the check";

/// Has a follower of every event read on, and names the store where it breaks a rule.
fn follow_store(reader: &dyn Reader, follower: &mut Follower) -> Result<(), TestCaseError> {
    follower.follow(reader, None).map_err(|error| {
        TestCaseError::fail(format!(
            "{STORE_FAULT} did not hold for a follower: {}",
            message(error)
        ))
    })
}

/// Holds the store under the check of the order of arrival to what the check relies on, after the
/// texts that came: it holds for each id the event that `held_first` puts first of them, each at
/// a position after the one before, and a follower of every event, which read on after each
/// batch, ends with what a new reader gets.
fn store_relied_on(
    reader: &dyn Reader,
    arrived: &[String],
    follower: &Follower,
) -> Result<(), TestCaseError> {
    let held = read_all(reader, &Scope::All, None, 4096).map_err(|error| {
        TestCaseError::fail(format!("{STORE_FAULT} did not read: {}", message(error)))
    })?;
    let mut by_id: BTreeMap<Uuid, Vec<String>> = BTreeMap::new();
    for text in arrived.iter().filter(|text| is_event(text)) {
        by_id
            .entry(reading(text).event.id())
            .or_default()
            .push(text.clone());
    }
    let mut last: Option<Position> = None;
    let mut seen = BTreeSet::new();
    for stored in &held {
        let id = stored.event.id();
        if !seen.insert(id) || last.is_some_and(|last| stored.position.after(&last) != Some(true)) {
            return fail(format!(
                "{STORE_FAULT} gave the id {id} at {} in a read of every event, after {last:?} or twice. Next: give every change a position after every other, and each id once, at its last change, as {POSITION} states",
                stored.position
            ));
        }
        last = Some(stored.position);
        let first = by_id.get(&id).map(|texts| first_by_rule(texts));
        if first.as_deref() != Some(stored.text.get()) {
            return fail(format!(
                "{STORE_FAULT} holds {} for the id {id}, where held_first puts {first:?} first. Next: hold for each id the event that comes first, as {HELD} states",
                stored.text.get()
            ));
        }
    }
    if seen.len() != by_id.len() {
        return fail(format!(
            "{STORE_FAULT} holds {} ids, and it was given {}. Next: keep every event",
            seen.len(),
            by_id.len()
        ));
    }
    if follower.holds.len() != held.len()
        || held.iter().any(|stored| {
            follower.holds.get(&stored.event.id()).map(String::as_str) != Some(stored.text.get())
        })
    {
        return fail(format!(
            "{STORE_FAULT} left a follower of every event with {:?}, where a new reader gets what the store holds. Next: give a replaced event at a new position with again set, as {READ} states",
            follower.holds
        ));
    }
    Ok(())
}

/// Whether a text is an event that a store keeps.
fn is_event(text: &str) -> bool {
    serde_json::from_str::<Box<RawValue>>(text)
        .ok()
        .is_some_and(|raw| ReadEvent::from_text_stated(raw).is_ok())
}

/// One case of the check of the order of arrival: the order of the texts, with their twins and
/// the texts that come twice, the sizes of the batches, and after which batches the projection is
/// caught up.
#[derive(Clone, Debug)]
struct Arrival {
    texts: Vec<String>,
    arrived: Vec<String>,
    sizes: Vec<usize>,
    caught_up: Vec<bool>,
}

/// The cases of the check of the order of arrival, over the given texts.
fn arrivals(texts: BoxedStrategy<Vec<String>>) -> BoxedStrategy<Arrival> {
    texts
        .prop_flat_map(|texts| {
            let n = texts.len();
            (
                Just(texts),
                proptest::collection::vec(proptest::option::weighted(0.5, different()), n),
                proptest::collection::vec(proptest::bool::weighted(0.3), n),
                proptest::collection::vec(any::<u32>(), 3 * n),
                proptest::collection::vec(1..=5_usize, 1..6),
                proptest::collection::vec(any::<bool>(), 1..6),
            )
        })
        .prop_map(|(texts, twins, again, keys, sizes, caught_up)| {
            let mut all = texts.clone();
            all.extend(
                texts
                    .iter()
                    .zip(&twins)
                    .filter_map(|(text, twin)| twin.as_ref().map(|twin| twin.of(text))),
            );
            all.extend(
                texts
                    .iter()
                    .zip(&again)
                    .filter(|(_, again)| **again)
                    .map(|(text, _)| text.clone()),
            );
            let mut keyed: Vec<(u32, String)> = keys.into_iter().zip(all).collect();
            keyed.sort_by_key(|(key, _)| *key);
            Arrival {
                texts,
                arrived: keyed.into_iter().map(|(_, text)| text).collect(),
                sizes,
                caught_up,
            }
        })
        .boxed()
}

/// The check of the order of arrival over cases of the given texts.
fn arrival<S: Store, P: Projection, T: PartialEq + Debug>(
    test: &str,
    make_store: &dyn Fn() -> S,
    make_projection: &dyn Fn() -> P,
    state: &dyn Fn(&P) -> T,
    texts: BoxedStrategy<Vec<String>>,
) {
    let mut runner = TestRunner::new(config());
    let result = runner.run(&arrivals(texts), |case| {
        let mut store = make_store();
        let reader = store.reader();
        let mut kept = make_projection();
        let mut at = None;
        let mut follower = Follower {
            scope: Scope::All,
            limit: NonZeroUsize::MIN,
            at: None,
            holds: BTreeMap::new(),
        };
        let mut given: Option<Position> = None;
        let mut came: Vec<String> = Vec::new();
        for (batch, caught_up) in batches(&case.arrived, &case.sizes)
            .into_iter()
            .zip(case.caught_up.iter().cycle())
        {
            came.extend(batch.iter().cloned());
            for made in append(&mut store, batch)? {
                if let Appended::New(position) | Appended::Replaced { position, .. } = made {
                    if let Some(before) = given
                        && position.after(&before) != Some(true)
                    {
                        return fail(format!(
                            "{STORE_FAULT} gave the position {position} to a change after it gave {before}. Next: give every change the next position of the store, a replacement too, as {POSITION} states"
                        ));
                    }
                    given = Some(position);
                }
            }
            follow_store(&reader, &mut follower)?;
            if *caught_up {
                at = catch_up(&mut kept, &reader, at.as_ref()).map_err(store_failed)?;
            }
        }
        store_relied_on(&reader, &came, &follower)?;
        catch_up(&mut kept, &reader, at.as_ref()).map_err(store_failed)?;
        let mut rebuilt = make_projection();
        rebuild(&mut rebuilt, &reader).map_err(store_failed)?;
        if state(&kept) != state(&rebuilt) {
            return fail(format!(
                "Caught up as the events came, its state is {:?}, and rebuilt from the same store it is {:?}. Next: where Projection::replace says true, take the event in place of the earlier one of its id and drop what that one gave, or let replace say false, so that catch_up rebuilds; where it says false already, catch_up in crates/hive-store/src/contract/projection.rs gave an event that came again to apply",
                state(&kept),
                state(&rebuilt)
            ));
        }
        let mut given = make_store();
        let given_reader = given.reader();
        append(&mut given, case.texts.clone())?;
        append(&mut given, case.arrived.clone())?;
        let mut in_order = make_projection();
        rebuild(&mut in_order, &given_reader).map_err(store_failed)?;
        if state(&rebuilt) != state(&in_order) {
            return fail(format!(
                "Rebuilt from the events in the order they came, its state is {:?}, and rebuilt from the same events in their given order it is {:?}. Next: make the state a function of the set of events, not of their positions or of the order of apply",
                state(&rebuilt),
                state(&in_order)
            ));
        }
        Ok(())
    });
    if let Err(error) = result {
        let (why, case) = failure(error);
        let name = make_projection().name();
        if why.starts_with(STORE_FAULT) {
            panic!(
                "{test}: the store {} does not keep a rule that the check of the order of arrival relies on, so the check says nothing yet of the projection {name}.\n{why}.\nNext: run the suite of the store (store_suite!) on it, and mend what it names.\nThe smallest case that shows it:\n{case}",
                type_name::<S>()
            );
        }
        panic!(
            "{test}: the projection {name} ({}) does not keep the rule \"its state depends on the set of events a store holds, never on the order in which they came\", which the doc of Projection in crates/hive-store/src/contract/projection.rs states.\n{why}.\nThe smallest case that shows it:\n{case}",
            type_name::<P>()
        );
    }
}

// The tests: projections.

/// A property: the events of a set appended in any order, in any batches, some twice and some
/// with a twin, give a projection that sums the events of each kind, and cannot take an event in
/// place, the same state as a rebuild.
pub fn a_projection_is_the_same_whatever_order_its_events_arrived_in<S: Store>(
    make: impl Fn() -> S,
) {
    arrival(
        "a_projection_is_the_same_whatever_order_its_events_arrived_in",
        &make,
        &Sum::default,
        &Sum::state,
        texts(),
    );
}

/// A property: the same for a projection that keeps the event of each id of the kinds it reads,
/// and takes an event that comes again in place of the earlier one.
pub fn a_projection_that_takes_an_event_in_place_equals_one_rebuilt<S: Store>(
    make: impl Fn() -> S,
) {
    arrival(
        "a_projection_that_takes_an_event_in_place_equals_one_rebuilt",
        &make,
        &Keyed::default,
        &Keyed::state,
        texts(),
    );
}

/// A property: a projection caught up after each batch, and one given a position of another
/// store, equals one rebuilt from the beginning.
pub fn a_rebuilt_projection_equals_one_kept_up<S: Store>(make: impl Fn() -> S) {
    let cases = (texts(), proptest::collection::vec(1..=4_usize, 1..5));
    hold::<S, _>(
        "a_rebuilt_projection_equals_one_kept_up",
        "a projection rebuilt from the beginning equals one kept up",
        "the doc of catch_up in crates/hive-store/src/contract/projection.rs",
        cases,
        |(texts, sizes)| {
            let mut store = make();
            let reader = store.reader();
            let (mut sum, mut keyed) = (Sum::default(), Keyed::default());
            let (mut at_sum, mut at_keyed) = (None, None);
            for batch in batches(texts, sizes) {
                append(&mut store, batch)?;
                at_sum = catch_up(&mut sum, &reader, at_sum.as_ref()).map_err(store_failed)?;
                at_keyed =
                    catch_up(&mut keyed, &reader, at_keyed.as_ref()).map_err(store_failed)?;
            }
            let (mut sum_again, mut keyed_again) = (Sum::default(), Keyed::default());
            rebuild(&mut sum_again, &reader).map_err(store_failed)?;
            rebuild(&mut keyed_again, &reader).map_err(store_failed)?;
            if sum.state() != sum_again.state() || keyed.state() != keyed_again.state() {
                return fail(format!(
                    "Kept up, the projections are {:?} and {:?}, and rebuilt they are {:?} and {:?}. Next: in catch_up, give an event that comes again to Projection::replace and rebuild where it says false, and read each page after the last",
                    sum.state(),
                    keyed.state(),
                    sum_again.state(),
                    keyed_again.state()
                ));
            }
            let mut other = make();
            append(&mut other, texts.clone())?;
            let elsewhere = match read_all(&other.reader(), &Scope::All, None, 512)?.last() {
                Some(last) => last.position,
                None => return Ok(()),
            };
            let mut stale = Sum::default();
            catch_up(&mut stale, &reader, Some(&elsewhere)).map_err(store_failed)?;
            if stale.state() != sum_again.state() {
                return fail(format!(
                    "Caught up from a position of another store, the projection is {:?}, and rebuilt it is {:?}. Next: where a read says that a position is stale, rebuild",
                    stale.state(),
                    sum_again.state()
                ));
            }
            Ok(())
        },
    );
}

// The tests: what is held.

/// A property: any batch appended twice, in one batch or in two, leaves the store as one append
/// of it does: the same events at the same changes, the same counts of what is held, and the
/// second append makes no change.
pub fn appending_twice_equals_appending_once<S: Store>(make: impl Fn() -> S) {
    let cases = (
        texts(),
        proptest::collection::vec(1..=4_usize, 1..5),
        any::<bool>(),
    );
    hold::<S, _>(
        "appending_twice_equals_appending_once",
        "appending a text twice is appending it once",
        APPEND,
        cases,
        |(texts, sizes, one_batch)| {
            let mut once = make();
            for batch in batches(texts, sizes) {
                append(&mut once, batch)?;
            }
            let mut twice = make();
            let second = if *one_batch {
                let mut both = texts.clone();
                both.extend(texts.iter().cloned());
                let made = append(&mut twice, both)?;
                made[texts.len()..].to_vec()
            } else {
                for batch in batches(texts, sizes) {
                    append(&mut twice, batch)?;
                }
                let mut second = Vec::new();
                for batch in batches(texts, sizes) {
                    second.extend(append(&mut twice, batch)?);
                }
                second
            };
            if let Some(change) = second
                .iter()
                .find(|made| matches!(made, Appended::New(_) | Appended::Replaced { .. }))
            {
                return fail(format!(
                    "A text appended a second time gave {change:?}. Next: compare a text with the event its id holds by held_first, and keep it out where it is that text or comes after it"
                ));
            }
            let held = |store: &S| -> Result<Vec<(u64, String)>, TestCaseError> {
                Ok(read_all(&store.reader(), &Scope::All, None, 512)?
                    .into_iter()
                    .map(|stored| (stored.position.change().get(), stored.text.get().to_owned()))
                    .collect())
            };
            let (one, two) = (held(&once)?, held(&twice)?);
            if one != two {
                return fail(format!(
                    "Appended once it holds {one:?}, and appended twice it holds {two:?}. Next: hold one event per id and give a change only to a new id or a replacement"
                ));
            }
            let counts = |store: &S| store.reader().counts().map_err(store_failed);
            let (one, two) = (counts(&once)?, counts(&twice)?);
            if (one.held, one.unread) != (two.held, two.unread) {
                return fail(format!(
                    "Appended once it counts {one:?}, and appended twice {two:?}. Next: count as held each id once"
                ));
            }
            Ok(())
        },
    );
}

/// A property: several events of one id, from several sources, of several versions and of
/// several data, read and unread, appended in any order and batches, leave the id holding the
/// event that `held_first` puts first.
pub fn the_held_event_does_not_depend_on_arrival_order<S: Store>(make: impl Fn() -> S) {
    let cases = (
        text(),
        proptest::collection::vec(variant(), 1..6),
        proptest::collection::vec(any::<u32>(), 7),
        proptest::collection::vec(1..=3_usize, 1..4),
    );
    hold::<S, _>(
        "the_held_event_does_not_depend_on_arrival_order",
        "the event an id holds does not depend on the order in which its events came",
        HELD,
        cases,
        |(base, variants, keys, sizes)| {
            let mut all = vec![base.clone()];
            all.extend(variants.iter().map(|variant| variant.of(base)));
            let first = first_by_rule(&all);
            let mut keyed: Vec<(u32, String)> = keys.iter().copied().zip(all).collect();
            keyed.sort_by_key(|(key, _)| *key);
            let arrived: Vec<String> = keyed.into_iter().map(|(_, text)| text).collect();
            let mut store = make();
            for batch in batches(&arrived, sizes) {
                append(&mut store, batch)?;
            }
            let id = reading(base).event.id();
            let held = store.reader().get(id).map_err(store_failed)?;
            let held = held.map(|stored| stored.text.get().to_owned());
            if held.as_deref() != Some(first.as_str()) {
                return fail(format!(
                    "Given {arrived:?} in this order, the id holds {held:?}, and held_first puts {first:?} first. Next: compare every event of an id with the held one by held_first, and hold the one that comes first, whatever came before"
                ));
            }
            Ok(())
        },
    );
}

/// A property: an event whose text states its source, its time or its version in a form this
/// build does not read stands after the same event that states it in a form this build reads, and
/// the store holds the same event whatever the order of the two.
pub fn a_part_this_build_cannot_read_stands_after_every_part_it_reads<S: Store>(
    make: impl Fn() -> S,
) {
    let unreadable = select(vec![
        ("source", Some(json!("API"))),
        ("source", Some(json!(7))),
        ("source", None),
        ("at", Some(json!("yesterday"))),
        ("at", Some(json!(1))),
        ("at", None),
        ("version", Some(json!("1"))),
        ("version", Some(json!(0))),
        ("version", None),
    ]);
    let cases = (
        generate::unread_text().prop_map(|(text, _)| text),
        unreadable,
        any::<bool>(),
    );
    hold::<S, _>(
        "a_part_this_build_cannot_read_stands_after_every_part_it_reads",
        "a part that a text does not state in a form this build reads stands after every part that is",
        HELD,
        cases,
        |(base, (name, value), readable_first)| {
            let other = edited(base, |fields| set(fields, name, value.clone()));
            let texts = if *readable_first {
                vec![base.clone(), other.clone()]
            } else {
                vec![other.clone(), base.clone()]
            };
            let mut store = make();
            append(&mut store, texts)?;
            let id = reading(base).event.id();
            let held = store.reader().get(id).map_err(store_failed)?;
            let held = held.map(|stored| stored.text.get().to_owned());
            if held.as_deref() != Some(base.as_str()) {
                return fail(format!(
                    "The id holds {held:?}, and {base:?} states its {name} in a form this build reads where {other:?} does not. Next: order a part that Stated gives as None after every part that it gives, as held_first does"
                ));
            }
            Ok(())
        },
    );
}

/// The six named sources, in the order of the held event.
const SIX: [&str; 6] = [
    "hive",
    "launch_stream",
    "hook",
    "telemetry",
    "status_line",
    "transcript_import",
];

/// Where the source of this name stands in the order of the held event: its place among the six,
/// or after them by its name alone. It is written here apart from `held_first`, so that the suite
/// holds a store to the rule and not to that function.
fn place_of(source: &str) -> (usize, &str) {
    match SIX.iter().position(|named| *named == source) {
        Some(at) => (at, ""),
        None => (SIX.len(), source),
    }
}

/// A source as a text states it: one of the six, or any other name of the grammar of a source.
fn source_name() -> BoxedStrategy<String> {
    prop_oneof![
        select(SIX.to_vec()).prop_map(str::to_owned),
        "[a-z][a-z0-9_]{0,63}",
    ]
    .boxed()
}

/// The text with its actor of a kind that a later build adds, which this build does not read.
fn with_a_later_actor(text: &str) -> String {
    edited(text, |fields| {
        let id = fields.get("id").cloned().unwrap_or(Value::Null);
        set(
            fields,
            "actor",
            Some(json!({"kind": "later_team", "later_team": id})),
        );
    })
}

/// Appends two texts of one id in both orders, and holds the store to the one that comes first.
fn holds_first<S: Store>(
    make: &dyn Fn() -> S,
    first: &str,
    second: &str,
    why: &str,
) -> Result<(), TestCaseError> {
    let id = reading(first).event.id();
    for texts in [
        vec![first.to_owned(), second.to_owned()],
        vec![second.to_owned(), first.to_owned()],
    ] {
        let mut store = make();
        append(&mut store, texts.clone())?;
        let held = store.reader().get(id).map_err(store_failed)?;
        let held = held.map(|stored| stored.text.get().to_owned());
        if held.as_deref() != Some(first) {
            return fail(format!(
                "Given {texts:?} in this order, the id holds {held:?}, where {first} comes first: {why}"
            ));
        }
    }
    Ok(())
}

/// A property: two texts of one id and one version from two sources, one of which this build
/// cannot read because its actor is of a kind that a later build adds, leave the id holding the
/// text that comes first by its source, read or not, in either order. The first case is the
/// start of a run from a hook with such an actor, and from the telemetry with an actor this build
/// reads: the start from the hook is held.
pub fn the_held_event_does_not_depend_on_what_this_build_reads<S: Store>(make: impl Fn() -> S) {
    const TEST: &str = "the_held_event_does_not_depend_on_what_this_build_reads";
    let why = "every step of the order reads what the text states of its envelope, and no step reads whether this build reads the event. Next: in held_first, put no event that this build reads before one that it cannot read";
    let start = &draw_of("run.started", 1)[0];
    let from = |text: &str, source: &str| {
        edited(text, |fields| set(fields, "source", Some(json!(source))))
    };
    let (hook, telemetry) = (
        with_a_later_actor(&from(start, "hook")),
        from(start, "telemetry"),
    );
    assert!(
        matches!(reading(&hook).event, ReadEvent::Unread(_))
            && matches!(reading(&telemetry).event, ReadEvent::Read(_)),
        "{TEST}: the start of a run with an actor of a later kind is kept unread, and without it read in full. Next: the data of run.started or the actor changed; mend this case in crates/hive-store/src/contract/suite.rs"
    );
    if let Err(error) = holds_first(&make, &hook, &telemetry, why) {
        panic!(
            "{TEST}: the store {} does not keep the rule \"the event an id holds does not depend on what this build reads\", which {HELD} states.\n{}",
            type_name::<S>(),
            message(error)
        );
    }
    let cases = (
        generate::event_of(generate::data()).prop_map(|event| text_of(&event)),
        source_name(),
        source_name(),
        any::<bool>(),
    );
    hold::<S, _>(
        TEST,
        "the event an id holds does not depend on what this build reads",
        HELD,
        cases,
        |(base, one, other, later_first)| {
            if one == other {
                return Ok(());
            }
            let (one, other) = (from(base, one), from(base, other));
            let (one, other) = if *later_first {
                (with_a_later_actor(&one), other)
            } else {
                (one, with_a_later_actor(&other))
            };
            let source = |text: &str| -> String {
                let value: Value = serde_json::from_str(text).unwrap_or_default();
                value["source"].as_str().unwrap_or_default().to_owned()
            };
            let (first, second) = if place_of(&source(&one)) < place_of(&source(&other)) {
                (one, other)
            } else {
                (other, one)
            };
            holds_first(&make, &first, &second, why)
        },
    );
}

/// A property: of two texts of one id that differ in their source alone, the id holds the one
/// whose source is one of the six named sources before every other, of two of the six the one
/// that comes first in their order, and of two others the one whose name comes first, byte by
/// byte. So the place of a source that is not one of the six depends on its name alone, as an
/// older build that does not know it orders it.
pub fn a_source_that_this_build_does_not_name_is_placed_by_its_name<S: Store>(
    make: impl Fn() -> S,
) {
    let why = "the six named sources first in their order, and every other source by its name alone. Next: in held_first, order a source that is not one of the six by its name, and give no name a place among the six";
    hold::<S, _>(
        "a_source_that_this_build_does_not_name_is_placed_by_its_name",
        "a source that is not one of the six is placed by its name alone",
        HELD,
        (text(), source_name(), source_name()),
        |(base, one, other)| {
            if one == other {
                return Ok(());
            }
            let (first, second) = if place_of(one) < place_of(other) {
                (one, other)
            } else {
                (other, one)
            };
            let from =
                |source: &str| edited(base, |fields| set(fields, "source", Some(json!(source))));
            holds_first(&make, &from(first), &from(second), why)
        },
    );
}

/// A property: an event is read back as the text that came, byte for byte, white space around
/// it left out, and read as the same event and the same statements of its envelope.
pub fn an_event_is_read_back_as_the_text_that_came<S: Store>(make: impl Fn() -> S) {
    let cases = (text(), 0..3_usize);
    hold::<S, _>(
        "an_event_is_read_back_as_the_text_that_came",
        "the store keeps every event as the text that came, byte for byte",
        APPEND,
        cases,
        |(text, form)| {
            let value: Value = serde_json::from_str(text).map_err(|error| {
                TestCaseError::fail(format!("a text of the generators is JSON: {error}"))
            })?;
            let written = match form {
                0 => text.clone(),
                1 => serde_json::to_string_pretty(&value).unwrap_or_else(|_| text.clone()),
                _ => format!(" \n{text}\t"),
            };
            let came = written.trim();
            let mut store = make();
            append(&mut store, vec![written.clone()])?;
            let id = reading(text).event.id();
            let Some(stored) = store.reader().get(id).map_err(store_failed)? else {
                return fail(format!(
                    "The id of {came:?} holds no event. Next: append an event whose id the store does not hold as new"
                ));
            };
            if stored.text.get() != came {
                return fail(format!(
                    "It gives back {:?} for {came:?}. Next: keep the text as it came, white space around it left out",
                    stored.text.get()
                ));
            }
            let expected = reading(came);
            if stored.event != expected.event || stored.stated != expected.stated {
                return fail(format!(
                    "It gives back {:?} with {:?}, and the text reads as {:?} with {:?}. Next: read the text with ReadEvent::from_text_stated and keep both",
                    stored.event, stored.stated, expected.event, expected.stated
                ));
            }
            Ok(())
        },
    );
}

/// A property: an event of a kind this build does not know, of a later version, or of data this
/// build does not read, is held unread, as its text, and counted as unread.
pub fn an_unread_event_is_kept_as_it_came<S: Store>(make: impl Fn() -> S) {
    hold::<S, _>(
        "an_unread_event_is_kept_as_it_came",
        "an event this build cannot read in full is kept as it came",
        APPEND,
        generate::unread_text(),
        |(text, why)| {
            let mut store = make();
            let made = append(&mut store, vec![text.clone()])?;
            if !matches!(made.as_slice(), [Appended::New(_)]) {
                return fail(format!(
                    "Appending it gave {made:?}. Next: keep an event this build cannot read ({why:?}) as new, never refuse it"
                ));
            }
            let reader = store.reader();
            let id = reading(text).event.id();
            let stored = reader.get(id).map_err(store_failed)?;
            match stored
                .as_ref()
                .map(|stored| (&stored.event, stored.text.get()))
            {
                Some((ReadEvent::Unread(unread), kept))
                    if kept == text && unread.text() == text => {}
                other => {
                    return fail(format!(
                        "It holds {other:?} for an event this build cannot read ({why:?}). Next: keep it as ReadEvent::Unread, with its text as it came"
                    ));
                }
            }
            let counts = reader.counts().map_err(store_failed)?;
            if (counts.held, counts.unread) != (1, 1) {
                return fail(format!(
                    "It counts {counts:?}. Next: count the event as held and as unread"
                ));
            }
            Ok(())
        },
    );
}

/// A property: a text that is not JSON, and a JSON text that is no event, is refused and counted,
/// its text is not kept, and the other texts of its batch are appended.
pub fn a_text_that_is_no_event_is_refused_and_the_batch_goes_on<S: Store>(make: impl Fn() -> S) {
    let no_event = prop_oneof![
        generate::reported_text()
            .prop_filter("JSON", |text| serde_json::from_str::<Value>(text).is_err()),
        select(vec![
            "1".to_owned(),
            "[]".to_owned(),
            "\"an event\"".to_owned(),
            "{}".to_owned(),
            r#"{"id":7}"#.to_owned(),
            r#"{"id":"not an id"}"#.to_owned(),
            r#"{"ID":"019af81b-6c00-7707-8707-070707070707"}"#.to_owned(),
            "".to_owned(),
            "{".to_owned(),
        ]),
    ];
    let cases = proptest::collection::vec(
        prop_oneof![
            2 => text().prop_map(|text| (text, true)),
            1 => no_event.prop_map(|text| (text, false)),
        ],
        1..10,
    );
    hold::<S, _>(
        "a_text_that_is_no_event_is_refused_and_the_batch_goes_on",
        "a text that is no event is refused and counted, and the rest of the batch is appended",
        APPEND,
        cases,
        |texts| {
            let mut store = make();
            let batch: Vec<String> = texts.iter().map(|(text, _)| text.clone()).collect();
            let made = append(&mut store, batch)?;
            if made.len() != texts.len() {
                return fail(format!(
                    "A batch of {} texts gave {} answers: {made:?}. Next: say for each text of a batch, in its order, what became of it",
                    texts.len(),
                    made.len()
                ));
            }
            let mut refused = 0;
            for ((text, event), made) in texts.iter().zip(&made) {
                let expected = if *event {
                    None
                } else if serde_json::from_str::<Box<RawValue>>(text).is_err() {
                    Some(Refusal::NotJson)
                } else {
                    Some(Refusal::NotAnEvent(hive_core::event::NotAnEvent))
                };
                match (&expected, made) {
                    (None, Appended::Refused(why)) => {
                        return fail(format!(
                            "The event {text:?} was refused ({why:?}). Next: refuse a text only where it is no JSON or no event, and append every other text of the batch"
                        ));
                    }
                    (Some(why), Appended::Refused(given)) if why == given => refused += 1,
                    (Some(why), other) => {
                        return fail(format!(
                            "The text {text:?} gave {other:?}, and it is refused as {why:?}. Next: read each text as an event, and refuse what is no JSON as NotJson and what is no event as NotAnEvent"
                        ));
                    }
                    (None, _) => {}
                }
            }
            let reader = store.reader();
            let counts = reader.counts().map_err(store_failed)?;
            if counts.refused != refused {
                return fail(format!(
                    "It refused {refused} texts and counts {counts:?}. Next: count each refused text"
                ));
            }
            let held: BTreeSet<Uuid> = read_all(&reader, &Scope::All, None, 512)?
                .iter()
                .map(|stored| stored.event.id())
                .collect();
            let events: BTreeSet<Uuid> = texts
                .iter()
                .filter(|(_, event)| *event)
                .map(|(text, _)| reading(text).event.id())
                .collect();
            if held != events {
                return fail(format!(
                    "It holds the ids {held:?}, and the events of the batch are {events:?}. Next: append every event of a batch, whatever was refused before it, and keep nothing of a refused text"
                ));
            }
            Ok(())
        },
    );
}

// The tests: differences.

/// A property: events of one id that differ only in their source and their time, also where one
/// of them is no source or no time this build reads, hold one event and record no difference.
pub fn events_of_one_id_that_differ_in_source_and_time_are_no_difference<S: Store>(
    make: impl Fn() -> S,
) {
    let cases = (text(), proptest::collection::vec(twin(), 1..5));
    hold::<S, _>(
        "events_of_one_id_that_differ_in_source_and_time_are_no_difference",
        "events of one id that differ only in their source and their time are no difference",
        "the doc of differs in crates/hive-store/src/contract/held.rs",
        cases,
        |(base, twins)| {
            let mut texts = vec![base.clone()];
            texts.extend(twins.iter().map(|twin| twin.of(base)));
            let mut store = make();
            let made = append(&mut store, texts.clone())?;
            if let Some(found) = made.iter().find(|made| {
                matches!(
                    made,
                    Appended::Replaced { differs: true, .. } | Appended::Kept { differs: true }
                )
            }) {
                return fail(format!(
                    "Twins that differ only in their source and their time gave {found:?}: {texts:?}. Next: compare by differs, which leaves the source, the time and the version out"
                ));
            }
            let reader = store.reader();
            let id = reading(base).event.id();
            let difference = reader.difference(id).map_err(store_failed)?;
            let counts = reader.counts().map_err(store_failed)?;
            if difference.is_some() || counts.differing != 0 || counts.held != 1 {
                return fail(format!(
                    "Twins that differ only in their source and their time left the record {difference:?} and the counts {counts:?}: {texts:?}. Next: hold one event of the id and record no difference"
                ));
            }
            Ok(())
        },
    );
}

/// Two reports of one tool call, one with no class and one with a class, hold the event that the
/// rule puts first, and record a difference in the data.
pub fn a_class_null_in_one_and_named_in_the_other_is_a_difference<S: Store>(make: impl Fn() -> S) {
    let (named, none) = case_of(
        "a_class_null_in_one_and_named_in_the_other_is_a_difference",
        "tool.called",
        "a class of the tool under data.class",
        |event| {
            if !event["data"]["class"].is_string() {
                return None;
            }
            let mut other = event.clone();
            other["data"]["class"] = Value::Null;
            Some(other)
        },
    );
    difference::<S>(
        "a_class_null_in_one_and_named_in_the_other_is_a_difference",
        &make,
        &named,
        &none,
        Part::Data,
    );
}

/// Two reports of one model request, one of which leaves out the turn, record a difference in
/// the tree.
pub fn a_turn_left_out_in_one_is_a_difference<S: Store>(make: impl Fn() -> S) {
    let (turn, none) = case_of(
        "a_turn_left_out_in_one_is_a_difference",
        "model_request.completed",
        "a request in a turn",
        |event| {
            if event["turn"].is_null() {
                return None;
            }
            let mut other = event.clone();
            other["turn"] = Value::Null;
            Some(other)
        },
    );
    difference::<S>(
        "a_turn_left_out_in_one_is_a_difference",
        &make,
        &turn,
        &none,
        Part::Tree,
    );
}

/// Two reports of one event, one naming a run and an agent derived from its session and the other
/// made ones, record a difference in the tree.
pub fn a_run_derived_in_one_and_made_in_the_other_is_a_difference<S: Store>(make: impl Fn() -> S) {
    let (made, derived) = case_of(
        "a_run_derived_in_one_and_made_in_the_other_is_a_difference",
        "model_request.completed",
        "a request in a session",
        |event| {
            let session: SessionId = serde_json::from_value(event["session"].clone()).ok()?;
            let mut other = event.clone();
            other["run"] = json!(RunId::derived(session));
            other["agent"] = json!(AgentId::derived(session));
            Some(other)
        },
    );
    difference::<S>(
        "a_run_derived_in_one_and_made_in_the_other_is_a_difference",
        &make,
        &made,
        &derived,
        Part::Tree,
    );
}

/// Two reports of one model request whose cache writes are under two lifetimes record a
/// difference in the data.
pub fn a_cache_write_under_another_lifetime_is_a_difference<S: Store>(make: impl Fn() -> S) {
    let (one, other) = case_of(
        "a_cache_write_under_another_lifetime_is_a_difference",
        "model_request.completed",
        "a write to the cache under data.tokens.cache_write",
        |event| {
            let writes = event["data"]["tokens"]["cache_write"].as_array()?;
            let last = writes.last()?["lifetime"].as_u64()?;
            let mut other = event.clone();
            let place = writes.len() - 1;
            other["data"]["tokens"]["cache_write"][place]["lifetime"] = json!(last + 1);
            Some(other)
        },
    );
    difference::<S>(
        "a_cache_write_under_another_lifetime_is_a_difference",
        &make,
        &one,
        &other,
        Part::Data,
    );
}

// The tests: reading.

/// A property: a read after a position gives each id at most once, at its last change, in the
/// order of positions, and pages of any size give the same events as one page.
pub fn a_read_gives_each_id_once_in_the_order_of_positions<S: Store>(make: impl Fn() -> S) {
    let cases = (
        texts(),
        proptest::collection::vec(1..=4_usize, 1..5),
        1..=7_usize,
        any::<prop::sample::Index>(),
    );
    hold::<S, _>(
        "a_read_gives_each_id_once_in_the_order_of_positions",
        "a read gives every id at most once, at the position of its last change, in the order of positions",
        READ,
        cases,
        |(texts, sizes, limit, from)| {
            let mut store = make();
            for batch in batches(texts, sizes) {
                append(&mut store, batch)?;
            }
            let reader = store.reader();
            let whole = read_all(&reader, &Scope::All, None, 4096)?;
            let paged = read_all(&reader, &Scope::All, None, *limit)?;
            let key = |all: &[Stored]| -> Vec<(Position, String)> {
                all.iter()
                    .map(|stored| (stored.position, stored.text.get().to_owned()))
                    .collect()
            };
            if key(&whole) != key(&paged) {
                return fail(format!(
                    "Read in pages of {limit} it gives {:?}, and in one page {:?}. Next: start each page after the until of the one before, and give the same events",
                    key(&paged),
                    key(&whole)
                ));
            }
            let mut ids = BTreeSet::new();
            let mut last: Option<Position> = None;
            for stored in &whole {
                let id = stored.event.id();
                if !ids.insert(id) {
                    return fail(format!(
                        "The id {id} comes twice in one read. Next: give each id once, at the position of its last change"
                    ));
                }
                if let Some(last) = last
                    && stored.position.after(&last) != Some(true)
                {
                    return fail(format!(
                        "{} comes after {last} in one read. Next: give the events in the order of their positions",
                        stored.position
                    ));
                }
                last = Some(stored.position);
                let held = reader.get(id).map_err(store_failed)?;
                if held.as_ref().map(|held| (held.position, held.text.get()))
                    != Some((stored.position, stored.text.get()))
                {
                    return fail(format!(
                        "A read gives {} at {} for the id {id}, and the id holds {held:?}. Next: give each id at its last change, with the event it holds",
                        stored.text.get(),
                        stored.position
                    ));
                }
            }
            let distinct: BTreeSet<Uuid> =
                texts.iter().map(|text| reading(text).event.id()).collect();
            if ids != distinct {
                return fail(format!(
                    "A read gives the ids {ids:?}, and the store was given {distinct:?}. Next: give every id the store holds"
                ));
            }
            if let Some(after) = whole.get(from.index(whole.len().max(1))) {
                let rest = read_all(&reader, &Scope::All, Some(&after.position), *limit)?;
                let expected: Vec<Position> = whole
                    .iter()
                    .map(|stored| stored.position)
                    .filter(|position| position.after(&after.position) == Some(true))
                    .collect();
                let given: Vec<Position> = rest.iter().map(|stored| stored.position).collect();
                if given != expected {
                    return fail(format!(
                        "A read after {} gives {given:?}, and the events after it are at {expected:?}. Next: give the events after the position, and none before it",
                        after.position
                    ));
                }
            }
            Ok(())
        },
    );
}

/// A property: an event that replaces the event of its id takes a new position, after every
/// other, leaves its old one, and a read after the old position gives it once, as one that comes
/// again.
pub fn a_replaced_event_moves_to_a_new_position<S: Store>(make: impl Fn() -> S) {
    let cases = (text(), twin(), texts());
    hold::<S, _>(
        "a_replaced_event_moves_to_a_new_position",
        "an event that replaces the event of its id takes the next position and leaves the old one",
        "the doc of Position in crates/hive-store/src/contract/position.rs",
        cases,
        |(base, twin, others)| {
            let other = twin.of(base);
            if *base == other {
                return Ok(());
            }
            let (first, second) = if first_by_rule(&[base.clone(), other.clone()]) == *base {
                (base.clone(), other)
            } else {
                (other, base.clone())
            };
            let id = reading(base).event.id();
            let others: Vec<String> = others
                .iter()
                .filter(|text| reading(text).event.id() != id)
                .cloned()
                .collect();
            let mut store = make();
            let old = match append(&mut store, vec![second.clone()])?.as_slice() {
                [Appended::New(old)] => *old,
                made => {
                    return fail(format!(
                        "The first event of an id gave {made:?}. Next: append it as new"
                    ));
                }
            };
            append(&mut store, others)?;
            let new = match append(&mut store, vec![first.clone()])?.as_slice() {
                [Appended::Replaced { position, .. }] => *position,
                made => {
                    return fail(format!(
                        "An event that held_first puts first gave {made:?}, where the id held {second:?}. Next: replace the held event and give the new one the next position"
                    ));
                }
            };
            if new.after(&old) != Some(true) {
                return fail(format!(
                    "The replacement of the event at {old} is at {new}. Next: give a replacement the next position of the store"
                ));
            }
            let reader = store.reader();
            let all = read_all(&reader, &Scope::All, None, 512)?;
            if all.last().map(|stored| stored.position) != Some(new) {
                return fail(format!(
                    "The replacement is at {new}, and the last event of the store is at {:?}. Next: give a replacement the position after every other",
                    all.last().map(|stored| stored.position)
                ));
            }
            let at: Vec<Position> = all
                .iter()
                .filter(|stored| stored.event.id() == id)
                .map(|stored| stored.position)
                .collect();
            if at != [new] {
                return fail(format!(
                    "The id stands at {at:?} after its replacement at {new}, and it stood at {old}. Next: leave the old position where an event is replaced"
                ));
            }
            for (after, again) in [(Some(old), true), (None, false)] {
                let rest = read_all(&reader, &Scope::All, after.as_ref(), 512)?;
                let found: Vec<(Position, bool)> = rest
                    .iter()
                    .filter(|stored| stored.event.id() == id)
                    .map(|stored| (stored.position, stored.again))
                    .collect();
                if found != [(new, again)] {
                    return fail(format!(
                        "A read after {after:?} gives the id as {found:?}, and it is at {new} and stood at {old}. Next: give it once, at its new position, as one that comes again where the read starts at or after its old position"
                    ));
                }
            }
            Ok(())
        },
    );
}

/// A property: a read sets `again` on an event exactly where its id held a position at or before
/// the position the read started after, a read from the beginning never sets it, and
/// `Reader::get` never does.
pub fn a_read_says_when_an_id_comes_again<S: Store>(make: impl Fn() -> S) {
    let cases = (
        texts(),
        proptest::collection::vec(variant(), 0..6),
        proptest::collection::vec(any::<prop::sample::Index>(), 1..6),
        proptest::collection::vec(1..=3_usize, 1..4),
    );
    hold::<S, _>(
        "a_read_says_when_an_id_comes_again",
        "an event whose id held a position at or before the position read after comes again",
        READ,
        cases,
        |(texts, variants, picks, sizes)| {
            let mut all = texts.clone();
            all.extend(
                variants
                    .iter()
                    .zip(picks.iter().cycle())
                    .map(|(variant, pick)| variant.of(pick.get(texts))),
            );
            let mut store = make();
            let mut first: BTreeMap<Uuid, Position> = BTreeMap::new();
            let mut positions = Vec::new();
            for batch in batches(&all, sizes) {
                let ids: Vec<Uuid> = batch.iter().map(|text| reading(text).event.id()).collect();
                for (id, made) in ids.into_iter().zip(append(&mut store, batch)?) {
                    match made {
                        Appended::New(at) => {
                            first.insert(id, at);
                            positions.push(at);
                        }
                        Appended::Replaced { position, .. } => positions.push(position),
                        _ => {}
                    }
                }
            }
            let reader = store.reader();
            let mut starts: Vec<Option<Position>> = vec![None];
            starts.extend(positions.iter().copied().map(Some));
            for after in starts {
                for stored in read_all(&reader, &Scope::All, after.as_ref(), 4096)? {
                    let id = stored.event.id();
                    let expected = match (after, first.get(&id)) {
                        (Some(after), Some(first)) => first.after(&after) == Some(false),
                        _ => false,
                    };
                    if stored.again != expected {
                        let text = |at: Option<&Position>| {
                            at.map_or_else(|| "the beginning".to_owned(), Position::to_string)
                        };
                        return fail(format!(
                            "A read after {} gives the id {id} at {} with again {}, and its first position was {}. Next: set again exactly where the id held a position at or before the position read after, and never on a read from the beginning",
                            text(after.as_ref()),
                            stored.position,
                            stored.again,
                            text(first.get(&id))
                        ));
                    }
                }
            }
            for id in first.keys() {
                let held = reader.get(*id).map_err(store_failed)?;
                if let Some(held) = held.filter(|held| held.again) {
                    return fail(format!(
                        "Reader::get gives the id {id} at {} with again set. Next: give the event that an id holds with again unset, as the doc of Reader::get states",
                        held.position
                    ));
                }
            }
            Ok(())
        },
    );
}

/// A property: a read by run or by session gives every event whose text states that run or that
/// session, unread events and events with a part this build cannot read among them, in the order
/// of positions, and no other.
pub fn a_read_by_run_or_session_holds_unread_events<S: Store>(make: impl Fn() -> S) {
    let cases = (texts(), 1..=5_usize);
    hold::<S, _>(
        "a_read_by_run_or_session_holds_unread_events",
        "a read by run or by session gives the events whose text states it, unread events included",
        "the doc of Scope in crates/hive-store/src/contract/events.rs",
        cases,
        |(texts, limit)| {
            let mut store = make();
            append(&mut store, texts.clone())?;
            let reader = store.reader();
            let all = read_all(&reader, &Scope::All, None, 4096)?;
            let mut scopes = BTreeSet::new();
            for stored in &all {
                let stated = Stated::of(&stored.text)
                    .map_err(|_| TestCaseError::fail("a held text is an event".to_owned()))?;
                if let Some(run) = stated.run {
                    scopes.insert(ScopeKey::Run(run));
                }
                if let Some(session) = stated.session {
                    scopes.insert(ScopeKey::Session(session));
                }
            }
            for key in scopes {
                let scope = key.scope();
                let expected: Vec<Position> = all
                    .iter()
                    .filter(|stored| {
                        Stated::of(&stored.text).is_ok_and(|stated| scope.holds(&stated))
                    })
                    .map(|stored| stored.position)
                    .collect();
                let given: Vec<Position> = read_all(&reader, &scope, None, *limit)?
                    .iter()
                    .map(|stored| stored.position)
                    .collect();
                if given != expected {
                    return fail(format!(
                        "A read of {scope:?} gives the events at {given:?}, and the texts that state it are at {expected:?}. Next: read the run and the session of every event as Stated gives them, for an unread event as well"
                    ));
                }
            }
            Ok(())
        },
    );
}

/// A reader that follows one scope: what it holds of each id, and where it read up to.
struct Follower {
    scope: Scope,
    limit: NonZeroUsize,
    at: Option<Position>,
    holds: BTreeMap<Uuid, String>,
}

/// What each id held at each change, as the store answered the appends: the model of what a read
/// after a position gives.
#[derive(Default)]
struct Changes(BTreeMap<Uuid, Vec<(u64, Stated)>>);

impl Changes {
    /// Records the changes that a batch made, by what the store answered for each text.
    fn record(&mut self, batch: &[String], made: &[Appended]) {
        for (text, made) in batch.iter().zip(made) {
            if let Appended::New(at) | Appended::Replaced { position: at, .. } = made {
                let reading = reading(text);
                self.0
                    .entry(reading.event.id())
                    .or_default()
                    .push((at.change().get(), reading.stated));
            }
        }
    }

    /// The entries that a read of a scope after a position gives, as the doc of `Reader::read`
    /// says: for each id whose last change is after the position, in the order of those changes,
    /// its event where it is of the scope, and the notice that it left where it is not and the id
    /// held an event of the scope at a change at or before the position, and nothing for any other
    /// id; the first `limit` of them. Each is its id, whether it is an event, and its change.
    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: usize,
    ) -> Vec<(Uuid, bool, u64)> {
        let start = after.map_or(0, |after| after.change().get());
        let mut entries: Vec<(Uuid, bool, u64)> = self
            .0
            .iter()
            .filter_map(|(id, history)| {
                let (last, now) = history.last()?;
                if *last <= start {
                    return None;
                }
                if scope.holds(now) {
                    return Some((*id, true, *last));
                }
                let held = history
                    .iter()
                    .any(|(change, stated)| *change <= start && scope.holds(stated));
                held.then_some((*id, false, *last))
            })
            .collect();
        entries.sort_by_key(|(_, _, change)| *change);
        entries.truncate(limit);
        entries
    }
}

impl Follower {
    /// Reads every page after where it stood, each after the `until` of the one before, takes each
    /// event in place of what it holds of the id, and drops the id of each notice. Where it is
    /// given the changes of the store, it holds every page to them.
    fn follow(
        &mut self,
        reader: &dyn Reader,
        changes: Option<&Changes>,
    ) -> Result<(), TestCaseError> {
        while self.page(reader, changes)? {}
        Ok(())
    }

    /// Reads one page after where it stood and takes it in, and says whether more follows.
    fn page(
        &mut self,
        reader: &dyn Reader,
        changes: Option<&Changes>,
    ) -> Result<bool, TestCaseError> {
        let (scope, limit) = (&self.scope, self.limit);
        let from = self.at;
        let page = reader.read(scope, from.as_ref(), limit).map_err(|error| {
            TestCaseError::fail(format!(
                "A follower of {scope:?} in pages of {limit} read after {from:?} and got {error}. Next: give a page for every position that the store gave"
            ))
        })?;
        if page.entries.len() > limit.get() {
            return fail(format!(
                "A read of {scope:?} of at most {limit} gave {} entries. Next: count a notice against the limit as an event",
                page.entries.len()
            ));
        }
        if let Some(changes) = changes {
            let given: Vec<(Uuid, bool, u64)> = page
                .entries
                .iter()
                .map(|entry| {
                    (
                        entry.id(),
                        entry.event().is_some(),
                        entry.position().change().get(),
                    )
                })
                .collect();
            let expected = changes.read(scope, from.as_ref(), limit.get());
            let notices = |entries: &[(Uuid, bool, u64)]| -> BTreeSet<Uuid> {
                entries
                    .iter()
                    .filter(|(_, event, _)| !event)
                    .map(|(id, _, _)| *id)
                    .collect()
            };
            let (told, due) = (notices(&given), notices(&expected));
            if let Some(id) = told.difference(&due).next() {
                return fail(format!(
                    "A read of {scope:?} in pages of {limit} after {from:?} gave a notice that the id {id} left, and the id held no event of the scope at or before that position. Next: give a notice only for an id that held an event of the scope at a position at or before the one that the read started after, as {READ} states, so that a follower of one scope is told no id of another"
                ));
            }
            if let Some(id) = due.difference(&told).next() {
                return fail(format!(
                    "A read of {scope:?} in pages of {limit} after {from:?} gave no notice that the id {id} left, where its event is not of the scope now and it held one of the scope at or before that position. Next: give the notice, as {READ} states"
                ));
            }
            if given != expected {
                return fail(format!(
                    "A read of {scope:?} in pages of {limit} after {from:?} gave the entries {given:?} (each its id, whether it is an event, and its change), and the entries of the scope after that position are {expected:?}. Next: give each id whose last change is after the position once, at that change, in the order of the changes: its event where it is of the scope, and the notice that it left where it held an event of the scope at or before the position, as {READ} states"
                ));
            }
        }
        let mut last = from;
        for entry in &page.entries {
            let position = entry.position();
            if let Some(last) = last
                && position.after(&last) != Some(true)
            {
                return fail(format!(
                    "A read of {scope:?} after {from:?} gave an entry at {position} after one at or before it, {last}. Next: give the entries of a page after the position read after, in the order of their positions"
                ));
            }
            last = Some(position);
            match entry {
                Entry::Event(stored) => {
                    if !scope.holds(&stored.stated) {
                        return fail(format!(
                            "A read of {scope:?} gave {} at {position}, which states another run or session. Next: give the events of the scope alone, as Scope::holds says",
                            stored.text.get()
                        ));
                    }
                    let id = stored.event.id();
                    if self.holds.contains_key(&id) && !stored.again {
                        return fail(format!(
                            "A follower of {scope:?} holds the id {id}, and a read after {from:?} gave it again at {position} with again unset. Next: set again where the id held a position at or before the position read after, in a read of a run or a session as in a read of every event"
                        ));
                    }
                    self.holds.insert(id, stored.text.get().to_owned());
                }
                Entry::Left { id, .. } => {
                    if from.is_none() || *scope == Scope::All {
                        return fail(format!(
                            "A read of {scope:?} after {from:?} gave a notice that the id {id} left at {position}. Next: give a notice only in a read of a run or a session after a position, as {READ} states"
                        ));
                    }
                    self.holds.remove(id);
                }
            }
        }
        if !page.more {
            self.at = page.until.or(from);
            return Ok(false);
        }
        match page.until {
            Some(until) if Some(until) != from => self.at = Some(until),
            until => {
                return fail(format!(
                    "A page of {scope:?} says that more follows, and its until is {until:?} after a read after {from:?}. Next: give as until the position up to which the store looked"
                ));
            }
        }
        Ok(true)
    }
}

/// A twin of an event that differs from it as one of the four differences between two events of
/// one id that `hive-core` names, or the same one level up, where the text has what the
/// difference changes: a class named in one and null in the other, a turn left out in one, a run
/// and an agent derived from the session in one and made in the other, a write to the cache under
/// another lifetime, and a session left out in one, with its turn. So an event of one id moves
/// from one run or session to another, or out of one, and back.
#[derive(Clone, Debug)]
struct Different {
    twin: Twin,
    which: usize,
}

impl Different {
    /// The differences in the order of the doc of [`Different`].
    const CASES: usize = 5;

    fn of(&self, text: &str) -> String {
        let mut event: Value = serde_json::from_str(text)
            .unwrap_or_else(|error| panic!("a text of an event is JSON: {error}"));
        let applies: [fn(&mut Value) -> bool; Self::CASES] = [
            |event| {
                let named = event["data"]["class"].is_string();
                if named {
                    event["data"]["class"] = Value::Null;
                }
                named
            },
            |event| {
                let turn = !event["turn"].is_null();
                if turn {
                    event["turn"] = Value::Null;
                }
                turn
            },
            |event| match serde_json::from_value::<SessionId>(event["session"].clone()) {
                Ok(session) => {
                    event["run"] = json!(RunId::derived(session));
                    event["agent"] = json!(AgentId::derived(session));
                    true
                }
                Err(_) => false,
            },
            |event| {
                let Some(writes) = event["data"]["tokens"]["cache_write"].as_array_mut() else {
                    return false;
                };
                match writes.last_mut().and_then(|last| {
                    let lifetime = last["lifetime"].as_u64()?;
                    last["lifetime"] = json!(lifetime + 1);
                    Some(())
                }) {
                    Some(()) => true,
                    None => false,
                }
            },
            |event| {
                let session = !event["session"].is_null();
                if session {
                    event["session"] = Value::Null;
                    event["turn"] = Value::Null;
                }
                session
            },
        ];
        // The first difference from `which` on that applies to the text, or none.
        (0..Self::CASES)
            .map(|step| (self.which + step) % Self::CASES)
            .find(|case| applies[*case](&mut event));
        self.twin.of(&event.to_string())
    }
}

fn different() -> BoxedStrategy<Different> {
    (twin(), 0..Different::CASES)
        .prop_map(|(twin, which)| Different { twin, which })
        .boxed()
}

/// A property: the ids of a scope up to a change, each with the session that its event states
/// (`Reader::ids_of`), are those of the events that a read of the scope from the beginning gives at
/// changes up to it, in their order, however the store reads them. It runs for the scope of every
/// event, of each run and of each session that the texts state, up to every change of the store
/// and up to `u64::MAX`, over texts from the generators and twins of them that differ in their
/// data or their tree, so that ids that came again elsewhere are among them, appended in any order
/// and batches, and asked for in pages of a size drawn small, so that a store that reads them page
/// by page reads several.
pub fn the_ids_of_a_scope_are_those_that_a_read_of_it_gives<S: Store>(make: impl Fn() -> S) {
    let cases = texts().prop_flat_map(|texts| {
        let n = texts.len();
        (
            Just(texts),
            proptest::collection::vec(proptest::option::weighted(0.6, different()), n),
            proptest::collection::vec(any::<u32>(), 2 * n),
            proptest::collection::vec(1..=4_usize, 1..4),
            1..=3_usize,
        )
    });
    hold::<S, _>(
        "the_ids_of_a_scope_are_those_that_a_read_of_it_gives",
        "the ids of a scope up to a change are those of the events that a read of the scope from the beginning gives up to it",
        "the doc of Reader::ids_of in crates/hive-store/src/contract/events.rs",
        cases,
        |(texts, twins, keys, sizes, size)| {
            let mut all = texts.clone();
            all.extend(
                texts
                    .iter()
                    .zip(twins)
                    .filter_map(|(text, twin)| twin.as_ref().map(|twin| twin.of(text))),
            );
            let mut keyed: Vec<(u32, String)> = keys.iter().copied().zip(all).collect();
            keyed.sort_by_key(|(key, _)| *key);
            let arrived: Vec<String> = keyed.into_iter().map(|(_, text)| text).collect();
            let mut scopes = vec![Scope::All];
            let mut named = BTreeSet::new();
            for text in &arrived {
                let stated = reading(text).stated;
                named.extend(stated.run.map(ScopeKey::Run));
                named.extend(stated.session.map(ScopeKey::Session));
            }
            scopes.extend(named.into_iter().map(ScopeKey::scope));
            let mut store = make();
            for batch in batches(&arrived, sizes) {
                append(&mut store, batch)?;
            }
            let reader = store.reader();
            let whole = arrived.len() + 1;
            let page = NonZeroUsize::new(*size).unwrap_or(NonZeroUsize::MIN);
            for scope in &scopes {
                let read = read_all(&reader, scope, None, whole)?;
                let last = read
                    .iter()
                    .map(|stored| stored.position.change().get())
                    .max();
                for until in (0..=last.unwrap_or(0) + 1).chain([u64::MAX]) {
                    let want: Vec<(Uuid, Option<SessionId>)> = (read.iter())
                        .filter(|stored| stored.position.change().get() <= until)
                        .map(|stored| (stored.event.id(), stored.stated.session))
                        .collect();
                    let got = reader.ids_of(scope, until, page).map_err(store_failed)?;
                    if got != want {
                        return fail(format!(
                            "The ids of {scope:?} up to the change {until}, in pages of {page}, are {got:?}, and a read of the scope gives {want:?}. Next: give the id and the stated session of each event of the scope at a change up to it, in the order of the changes"
                        ));
                    }
                }
            }
            Ok(())
        },
    );
}

/// A property: the events of a kind after a position (`Reader::of_kind`) are those of the kind that a
/// read of every event after it gives, whole and in its order, however the store finds them, and
/// their pages end where that read ends. An event of a page came again where a read of every event
/// from the start of that page says so. It runs for each kind that the texts state and for one
/// that none states, from the beginning, after every position that a read gives, and after one
/// that is later than any change, which is stale for both. It runs over texts from the generators,
/// events that this build cannot read among them, twins of them that differ in their data or their
/// tree, and events of another kind under an id that came before, so that an id leaves its kind,
/// appended in any order and batches and read in pages of a size drawn small.
pub fn the_events_of_a_kind_are_those_that_a_read_of_every_event_gives<S: Store>(
    make: impl Fn() -> S,
) {
    hold::<S, _>(
        "the_events_of_a_kind_are_those_that_a_read_of_every_event_gives",
        "the events of a kind after a position are those of the kind that a read of every event after it gives, in its order",
        "the doc of Reader::of_kind in crates/hive-store/src/contract/events.rs",
        kinds_arrive(),
        |(arrived, sizes, size)| {
            let mut kinds: BTreeSet<KindName> = arrived
                .iter()
                .filter_map(|text| reading(text).stated.kind)
                .collect();
            kinds.extend(KindName::try_from("zz_no.text".to_owned()).ok());
            let mut store = make();
            for batch in batches(arrived, sizes) {
                append(&mut store, batch)?;
            }
            let reader = store.reader();
            let whole = NonZeroUsize::new(arrived.len() + 1).unwrap_or(NonZeroUsize::MIN);
            let page = NonZeroUsize::new(*size).unwrap_or(NonZeroUsize::MIN);
            let held = read_all(&reader, &Scope::All, None, whole.get())?;
            let last = held
                .last()
                .map_or(0, |stored| stored.position.change().get());
            let ahead =
                NonZeroU64::new(last + 1).map(|change| Position::new(store.store(), change, 0));
            let starts = core::iter::once(None)
                .chain(held.iter().map(|stored| Some(stored.position)))
                .chain([ahead]);
            let mut reads = Vec::new();
            // Whether an event came again, by the start of the read and the change of the event.
            let mut again = BTreeMap::new();
            for after in starts {
                let from = after.map_or(0, |after| after.change().get());
                let read = match reader.read(&Scope::All, after.as_ref(), whole) {
                    Ok(read) => {
                        let events = read.entries.iter().filter_map(Entry::event);
                        again.extend(
                            events
                                .map(|event| ((from, event.position.change().get()), event.again)),
                        );
                        Ok(read)
                    }
                    Err(ReadError::Stale(stale)) => Err(stale),
                    Err(ReadError::Store(error)) => {
                        return fail(format!(
                            "A read of every event after {after:?} failed: {error}"
                        ));
                    }
                };
                reads.push((after, read));
            }
            for (after, read) in &reads {
                for kind in &kinds {
                    let got = pages_of_kind(&reader, kind, *after, page, &again)?;
                    let want = match read {
                        Ok(read) => Ok((
                            read.entries
                                .iter()
                                .filter_map(Entry::event)
                                .filter(|event| event.stated.kind.as_ref() == Some(kind))
                                .map(OfKind::of)
                                .collect::<Vec<OfKind>>(),
                            read.until,
                        )),
                        Err(stale) => Err(*stale),
                    };
                    if got != want {
                        return fail(format!(
                            "The events of {kind:?} after {after:?}, in pages of {page}, and where they end are {got:?}, and a read of every event gives {want:?}. Next: give each event whose text states the kind, whole and in the order of the changes, and as the last `until` that of a read of every event"
                        ));
                    }
                }
            }
            Ok(())
        },
    );
}

/// Texts in the order in which they arrive, the sizes of the batches that append them, and the size
/// of a page: texts from the generators, twins of them that differ in their data or their tree, and
/// events of another kind under an id that came before, so that an id leaves its kind.
fn kinds_arrive() -> impl Strategy<Value = (Vec<String>, Vec<usize>, usize)> {
    let drawn = texts().prop_flat_map(|texts| {
        let n = texts.len();
        (
            Just(texts),
            proptest::collection::vec(proptest::option::weighted(0.4, different()), n),
            proptest::collection::vec(proptest::option::weighted(0.3, 0..n), n),
            proptest::collection::vec(any::<u32>(), 3 * n),
            proptest::collection::vec(1..=4_usize, 1..4),
            1..=3_usize,
        )
    });
    drawn.prop_map(|(texts, twins, moved, keys, sizes, size)| {
        let mut all = texts.clone();
        for (text, twin) in texts.iter().zip(&twins) {
            all.extend(twin.as_ref().map(|twin| twin.of(text)));
        }
        // The id of a text in another text, of another kind for the most part.
        for (text, other) in texts.iter().zip(&moved) {
            let id = json!(reading(text).stated.id);
            all.extend(
                other
                    .and_then(|other| texts.get(other))
                    .map(|other| edited(other, |fields| set(fields, "id", Some(id.clone())))),
            );
        }
        let mut keyed: Vec<(u32, String)> = keys.into_iter().zip(all).collect();
        keyed.sort_by_key(|(key, _)| *key);
        let arrived = keyed.into_iter().map(|(_, text)| text).collect();
        (arrived, sizes, size)
    })
}

/// A property: each page of the events of some kinds and families (`Reader::of_kinds`) holds, of the
/// changes that it passed, what a read of every event from the start of that page gives of them: the
/// events of the kinds, and those of another kind that came again and whose id has a record of a
/// difference. Its last page ends where the read of every event ends. It runs for each kind and each
/// family that the texts state, for one of each that none states, for a kind and a family together
/// and for none at all, over the texts, the starts and the pages of
/// [`the_events_of_a_kind_are_those_that_a_read_of_every_event_gives`].
pub fn a_follower_of_some_kinds_is_given_what_it_needs_of_a_read_of_every_event<S: Store>(
    make: impl Fn() -> S,
) {
    hold::<S, _>(
        "a_follower_of_some_kinds_is_given_what_it_needs_of_a_read_of_every_event",
        "the events of some kinds after a position are, page by page, those of the kinds and those that came again under another kind, as a read of every event gives them",
        "the doc of Reader::of_kinds in crates/hive-store/src/contract/events.rs",
        kinds_arrive(),
        |(arrived, sizes, size)| {
            let mut store = make();
            for batch in batches(arrived, sizes) {
                append(&mut store, batch)?;
            }
            let reader = store.reader();
            let whole = NonZeroUsize::new(arrived.len() + 1).unwrap_or(NonZeroUsize::MIN);
            let page = NonZeroUsize::new(*size).unwrap_or(NonZeroUsize::MIN);
            let held = read_all(&reader, &Scope::All, None, whole.get())?;
            let starts: Vec<Option<Position>> = core::iter::once(None)
                .chain(held.iter().map(|stored| Some(stored.position)))
                .collect();
            for kinds in selections(arrived) {
                for after in &starts {
                    let (mut at, mut ended) = (*after, false);
                    // Each page moves on by a change at least, so they end with the changes.
                    for _ in 0..=held.len() {
                        let every = reader.read(&Scope::All, at.as_ref(), whole);
                        let got = reader.of_kinds(&kinds, at.as_ref(), page);
                        let (Ok(every), Ok(got)) = (every, got) else {
                            return fail(format!(
                                "A read after {at:?}, a position that the store gave, failed for {kinds:?} or for every event. Next: give a page for a position the store gave"
                            ));
                        };
                        let until = got.until.map_or(0, |until| until.change().get());
                        let mut want = Vec::new();
                        for event in every.entries.iter().filter_map(Entry::event) {
                            let kind = event.stated.kind.as_ref();
                            let named = kind
                                .is_some_and(|kind| kinds.iter().any(|named| named.admits(kind)));
                            let left = event.again && differed(&reader, event)?;
                            if event.position.change().get() <= until && (named || left) {
                                want.push((OfKind::of(event), event.again));
                            }
                        }
                        let events: Vec<(OfKind, bool)> = got
                            .entries
                            .iter()
                            .filter_map(Entry::event)
                            .map(|event| (OfKind::of(event), event.again))
                            .collect();
                        let ends = got.more || got.until == every.until;
                        if events != want
                            || got.entries.len() != events.len()
                            || events.len() > page.get()
                            || !ends
                        {
                            return fail(format!(
                                "A page of at most {page} events of {kinds:?} after {at:?} is {got:?}, and a read of every event gives {want:?} up to its end, and ends at {:?}. Next: give each event whose text states one of the kinds and each that came again under another kind and has a record of a difference, up to the position that the page says it looked to",
                                every.until
                            ));
                        }
                        ended = !got.more;
                        if ended {
                            break;
                        }
                        at = got.until;
                    }
                    if !ended {
                        return fail(format!(
                            "The pages of the events of {kinds:?} after {after:?} do not end: one that says that more follows has as its until {at:?}. Next: give as until the position up to which the store looked"
                        ));
                    }
                }
            }
            Ok(())
        },
    );
}

/// Whether the store has a record of a difference of the id of an event.
fn differed(reader: &dyn Reader, event: &Stored) -> Result<bool, TestCaseError> {
    reader
        .difference(event.stated.id)
        .map(|difference| difference.is_some())
        .map_err(|error| TestCaseError::fail(format!("The record of a difference failed: {error}")))
}

/// The sets of kinds and families that a read of the texts is asked for: each kind and each family
/// that they state, one of each that none states, the first kind with the last family, and none.
fn selections(texts: &[String]) -> Vec<Vec<KindOrFamily>> {
    let mut kinds: BTreeSet<KindName> = texts
        .iter()
        .filter_map(|text| reading(text).stated.kind)
        .collect();
    kinds.extend(KindName::try_from("zz_no.text".to_owned()).ok());
    let families: BTreeSet<String> = kinds
        .iter()
        .filter_map(|kind| kind.as_str().split_once('.'))
        .map(|(family, _)| family.to_owned())
        .collect();
    let first = kinds.first().cloned().map(KindOrFamily::Kind);
    let last = families.last().cloned().map(KindOrFamily::Family);
    let both: Vec<KindOrFamily> = first.into_iter().chain(last).collect();
    let kinds = kinds.into_iter().map(KindOrFamily::Kind);
    let families = families.into_iter().map(KindOrFamily::Family);
    kinds
        .chain(families)
        .map(|one| vec![one])
        .chain([both, Vec::new()])
        .collect()
}

/// What a read says of an event wherever it starts, by which two reads of it are held against each
/// other.
#[derive(Clone, PartialEq, Eq, Debug)]
struct OfKind {
    position: Position,
    stated: Stated,
    text: String,
}

impl OfKind {
    fn of(stored: &Stored) -> Self {
        Self {
            position: stored.position,
            stated: stored.stated.clone(),
            text: stored.text.get().to_owned(),
        }
    }
}

/// The events of a kind, and the `until` of the last page of them.
type EventsOfKind = (Vec<OfKind>, Option<Position>);

/// The events of a kind after a position, in pages of `page`, and the `until` of the last page, or
/// why the position is stale. Each event came again as `again` says by the start of its page and the
/// change of the event.
fn pages_of_kind(
    reader: &dyn Reader,
    kind: &KindName,
    after: Option<Position>,
    page: NonZeroUsize,
    again: &BTreeMap<(u64, u64), bool>,
) -> Result<Result<EventsOfKind, Stale>, TestCaseError> {
    let mut events = Vec::new();
    let mut at = after;
    loop {
        let from = at.map_or(0, |at| at.change().get());
        let read = match reader.of_kind(kind, at.as_ref(), page) {
            Ok(read) => read,
            Err(ReadError::Stale(stale)) if at == after => return Ok(Err(stale)),
            Err(error) => {
                return fail(format!(
                    "A read of the events of {kind:?} after {at:?} failed: {error}. Next: give a page for a position the store gave"
                ));
            }
        };
        if read.entries.len() > page.get() {
            return fail(format!(
                "A read of at most {page} events of {kind:?} gave {} entries. Next: give at most the limit",
                read.entries.len()
            ));
        }
        for entry in read.entries {
            match entry {
                Entry::Event(stored) => {
                    let want = again.get(&(from, stored.position.change().get()));
                    if want != Some(&stored.again) {
                        return fail(format!(
                            "A read of the events of {kind:?} after {at:?} says of the event at {} that it came again: {}, and a read of every event from there says {want:?}. Next: judge it by the start of the page",
                            stored.position, stored.again
                        ));
                    }
                    events.push(OfKind::of(&stored));
                }
                Entry::Left { id, position } => {
                    return fail(format!(
                        "A read of the events of {kind:?} after {at:?} gave a notice that the id {id} left at {position}. Next: give events alone"
                    ));
                }
            }
        }
        if !read.more {
            return Ok(Ok((events, read.until)));
        }
        match read.until {
            Some(until) if Some(until) != at => at = Some(until),
            until => {
                return fail(format!(
                    "A page of the events of {kind:?} says that more follows, and its until is {until:?} after a read after {at:?}. Next: give as until the position up to which the store looked"
                ));
            }
        }
    }
}

/// A property: the earlier places of an id below a change (`Reader::earlier`) are, for each change
/// of the id below it that is no longer its last, in the order of the changes, the run and the
/// session that the text of that change stated, which a read of the store gave for the id while
/// that change was its last. The texts go one at a time into a store of their own, read after
/// each, so that the middle change of an id that one batch replaced twice is read as well, and in
/// batches into the store that is asked, where each takes the change that it took alone. It runs
/// for every id of the texts and for one that no text names, below every change of the store and
/// one past it, over texts from the generators and up to two twins of each that differ in their
/// data or their tree, so that an event moves from one run or session to another and on, appended
/// in any order and batches.
///
/// A store that does not give the earlier places of an id, as the default body of the method,
/// passes where it says so at every call, with the error of that body, and gives no answer at all.
/// Each store of this crate gives them, and holds that in a test of its own.
pub fn the_earlier_places_of_an_id_are_those_that_reads_gave<S: Store>(make: impl Fn() -> S) {
    let cases = texts().prop_flat_map(|texts| {
        let n = texts.len();
        (
            Just(texts),
            proptest::collection::vec(proptest::collection::vec(different(), 0..=2), n),
            proptest::collection::vec(any::<u32>(), 3 * n),
            proptest::collection::vec(1..=4_usize, 1..4),
        )
    });
    hold::<S, _>(
        "the_earlier_places_of_an_id_are_those_that_reads_gave",
        "the earlier places of an id below a change are the run and the session that each of its changes below it that is no longer its last stated, as reads of the store gave them",
        "the doc of Reader::earlier in crates/hive-store/src/contract/events.rs",
        cases,
        |(texts, twins, keys, sizes)| {
            let mut all = texts.clone();
            for (text, twins) in texts.iter().zip(twins) {
                all.extend(twins.iter().map(|twin| twin.of(text)));
            }
            let mut keyed: Vec<(u32, String)> = keys.iter().copied().zip(all).collect();
            keyed.sort_by_key(|(key, _)| *key);
            let arrived: Vec<String> = keyed.into_iter().map(|(_, text)| text).collect();
            let change = |made: &Appended| match made {
                Appended::New(at) | Appended::Replaced { position: at, .. } => Some(at.change()),
                Appended::Kept { .. } | Appended::Refused(_) => None,
            };
            // Each change of each id, with the run and the session that a read gave for it while
            // it was the last: the texts one at a time into a store of their own, read after each.
            let mut alone = make();
            let alone_reader = alone.reader();
            let mut places: BTreeMap<Uuid, Vec<Earlier>> = BTreeMap::new();
            let mut changes = Vec::new();
            for text in &arrived {
                let made = append(&mut alone, vec![text.clone()])?;
                let at = made.first().and_then(change);
                changes.push(at);
                let Some(at) = at else {
                    continue;
                };
                let read = reading(text);
                let id = read.event.id();
                let stated = Earlier {
                    change: at,
                    run: read.stated.run,
                    session: read.stated.session,
                };
                let held = alone_reader
                    .get(id)
                    .map_err(store_failed)?
                    .map(|held| Earlier {
                        change: held.position.change(),
                        run: held.stated.run,
                        session: held.stated.session,
                    });
                if held != Some(stated) {
                    return fail(format!(
                        "After the change {at} of the id {id}, a read gives {held:?}, and the text of the change states {stated:?}. Next: hold the event of the last change of an id"
                    ));
                }
                places.entry(id).or_default().push(stated);
            }
            // The same texts in batches into the store that is asked.
            let mut store = make();
            let reader = store.reader();
            let mut batched = Vec::new();
            for batch in batches(&arrived, sizes) {
                batched.extend(append(&mut store, batch)?.iter().map(change));
            }
            if batched != changes {
                return fail(format!(
                    "The texts in batches took the changes {batched:?}, and one at a time {changes:?}. Next: give each text the change that it takes alone, whatever batch holds it"
                ));
            }
            let end = places
                .values()
                .flatten()
                .map(|place| place.change.get())
                .max()
                .unwrap_or(0);
            let unknown = (0..=u128::from(u32::MAX))
                .map(Uuid::from_u128)
                .find(|id| !places.contains_key(id))
                .unwrap_or_else(Uuid::max);
            places.entry(unknown).or_default();
            let mut refuses = None;
            for (id, changes) in &places {
                let replaced = &changes[..changes.len().saturating_sub(1)];
                for before in 0..=end + 1 {
                    let want: Vec<Earlier> = (replaced.iter())
                        .filter(|place| place.change.get() < before)
                        .copied()
                        .collect();
                    match reader.earlier(*id, before) {
                        Ok(got) => {
                            if refuses == Some(true) {
                                return fail(format!(
                                    "The store gave the earlier places of {id} below the change {before} after it said that it does not give them. Next: give them at every call, or at none"
                                ));
                            }
                            refuses = Some(false);
                            if got != want {
                                return fail(format!(
                                    "The earlier places of {id} below the change {before} are {got:?}, and its changes stated {want:?}. Next: give each change of the id below the bound that is no longer its last, in the order of the changes, with the run and the session that its text stated"
                                ));
                            }
                        }
                        Err(error) if not_given(&error) => {
                            if refuses == Some(false) {
                                return fail(format!(
                                    "The store said that it does not give the earlier places of {id} below the change {before}, after it gave them for another call. Next: give them at every call, or at none"
                                ));
                            }
                            refuses = Some(true);
                        }
                        Err(error) => return Err(store_failed(error)),
                    }
                }
            }
            Ok(())
        },
    );
}

/// Whether an error is the one of a store that does not give the earlier places of an id, as the
/// default body of `Reader::earlier` gives it.
fn not_given(error: &StoreError) -> bool {
    std::error::Error::source(error).is_some_and(|cause| cause.is::<NotGiven>())
}

/// A property: a follower of a scope, which reads page after page, each after the `until` of the
/// one before, takes each event in place of what it holds of the id and drops the id of each
/// notice, ends with what a new reader of the scope gets. Texts are appended between the pages of
/// one follow: after each batch the follower reads none, one or two pages, or on to the end, and
/// after the last it reads on to the end. Every page is the one that the changes of the store
/// give: a notice for each id that left the scope, no fewer and no more. It runs for the scope of
/// every event, of each run and of each session that the texts state, with pages of every size
/// from 1 to more than the texts, over texts from the generators and twins of them that differ
/// in their data or their tree, in any order and batches.
pub fn a_follower_of_a_scope_ends_with_what_a_new_reader_gets<S: Store>(make: impl Fn() -> S) {
    let cases = (texts(), any::<u64>()).prop_flat_map(|(texts, _)| {
        let n = texts.len();
        (
            Just(texts),
            proptest::collection::vec(proptest::option::weighted(0.6, different()), n),
            proptest::collection::vec(any::<u32>(), 2 * n),
            proptest::collection::vec(1..=4_usize, 1..4),
            proptest::collection::vec(proptest::option::weighted(0.7, 0..=2_usize), 1..4),
        )
    });
    hold::<S, _>(
        "a_follower_of_a_scope_ends_with_what_a_new_reader_gets",
        "a follower of a scope that takes every event and drops the id of every notice ends with what a new reader of the scope gets",
        READ,
        cases,
        |(texts, twins, keys, sizes, pages)| {
            let mut all = texts.clone();
            all.extend(
                texts
                    .iter()
                    .zip(twins)
                    .filter_map(|(text, twin)| twin.as_ref().map(|twin| twin.of(text))),
            );
            let mut keyed: Vec<(u32, String)> = keys.iter().copied().zip(all).collect();
            keyed.sort_by_key(|(key, _)| *key);
            let arrived: Vec<String> = keyed.into_iter().map(|(_, text)| text).collect();
            let mut scopes = vec![Scope::All];
            let mut keys = BTreeSet::new();
            for text in &arrived {
                let stated = reading(text).stated;
                keys.extend(stated.run.map(ScopeKey::Run));
                keys.extend(stated.session.map(ScopeKey::Session));
            }
            scopes.extend(keys.into_iter().map(ScopeKey::scope));
            let mut followers: Vec<Follower> = scopes
                .iter()
                .flat_map(|scope| {
                    (1..=arrived.len() + 1)
                        .filter_map(NonZeroUsize::new)
                        .map(|limit| Follower {
                            scope: scope.clone(),
                            limit,
                            at: None,
                            holds: BTreeMap::new(),
                        })
                })
                .collect();
            let mut store = make();
            let reader = store.reader();
            let mut changes = Changes::default();
            for (batch, pages) in batches(&arrived, sizes)
                .into_iter()
                .zip(pages.iter().cycle())
            {
                let made = append(&mut store, batch.clone())?;
                changes.record(&batch, &made);
                for follower in &mut followers {
                    match pages {
                        None => follower.follow(&reader, Some(&changes))?,
                        Some(pages) => {
                            for _ in 0..*pages {
                                follower.page(&reader, Some(&changes))?;
                            }
                        }
                    }
                }
            }
            for follower in &mut followers {
                follower.follow(&reader, Some(&changes))?;
            }
            for follower in &followers {
                let new: BTreeMap<Uuid, String> =
                    read_all(&reader, &follower.scope, None, arrived.len() + 1)?
                        .into_iter()
                        .map(|stored| (stored.event.id(), stored.text.get().to_owned()))
                        .collect();
                if follower.holds != new {
                    let extra: Vec<&Uuid> = follower
                        .holds
                        .keys()
                        .filter(|id| !new.contains_key(id))
                        .collect();
                    return fail(format!(
                        "A follower of {:?} in pages of {} holds {:?}, and a new reader of the scope gets {new:?}; the follower holds the ids {extra:?} that the scope no longer has. Next: in a read of a run or a session after a position, give a notice for each id whose event left the scope, and give each event that came again with again set",
                        follower.scope, follower.limit, follower.holds
                    ));
                }
            }
            Ok(())
        },
    );
}

/// What the rules of appending answer for one text, and the counts they keep: the model that the
/// suite holds a store to.
#[derive(Default)]
struct Model {
    held: BTreeMap<Uuid, Reading>,
    names: BTreeMap<(ProjectId, RunName), RunId>,
    differing: BTreeSet<Uuid>,
    counts: Counts,
}

impl Model {
    /// What appending a text answers, as the doc of `Writer::append` says.
    fn append(&mut self, text: &str) -> Appended {
        let Ok(raw) = serde_json::from_str::<Box<RawValue>>(text) else {
            self.counts.refused += 1;
            return Appended::Refused(Refusal::NotJson);
        };
        let Ok((event, stated)) = ReadEvent::from_text_stated(raw.clone()) else {
            self.counts.refused += 1;
            return Appended::Refused(Refusal::NotAnEvent(hive_core::event::NotAnEvent));
        };
        if let ReadEvent::Read(read) = &event
            && let (Data::RunStarted(start), Some(run)) = (&read.data, read.run)
            && *self
                .names
                .entry((start.project, start.name.clone()))
                .or_insert(run)
                != run
        {
            self.counts.contested += 1;
        }
        let id = event.id();
        let new = Reading { event, stated, raw };
        let Some(old) = self.held.get(&id) else {
            self.held.insert(id, new);
            return Appended::New(placeholder());
        };
        let differs = super::held::differs(new.candidate(), old.candidate()).is_some();
        if differs {
            self.differing.insert(id);
        }
        if held_first(new.candidate(), old.candidate()).is_lt() {
            self.held.insert(id, new);
            self.counts.replaced += 1;
            Appended::Replaced {
                position: placeholder(),
                differs,
            }
        } else {
            self.counts.kept_out += 1;
            Appended::Kept { differs }
        }
    }

    /// The counts of the model.
    fn counts(&self) -> Counts {
        let unread = self
            .held
            .values()
            .filter(|held| matches!(held.event, ReadEvent::Unread(_)))
            .count();
        Counts {
            held: self.held.len() as u64,
            unread: unread as u64,
            differing: self.differing.len() as u64,
            ..self.counts
        }
    }
}

/// A position that the model gives where a store gives one: it compares as the kind of the answer
/// alone.
fn placeholder() -> Position {
    Position::new(
        super::position::StoreId::from_uuid(Uuid::nil()),
        NonZeroU64::MIN,
        0,
    )
}

/// An answer with its position left out, to compare with the model's.
fn shape(made: &Appended) -> Appended {
    match made {
        Appended::New(_) => Appended::New(placeholder()),
        Appended::Replaced { differs, .. } => Appended::Replaced {
            position: placeholder(),
            differs: *differs,
        },
        other => other.clone(),
    }
}

/// A property: every text of every batch is answered, and counted, as the rules of appending say:
/// new, replaced, kept out or refused, with whether it differs, and the counts of what is held, of
/// what replaced and was kept out, of what differed, was refused and was contested, are those of
/// a model that the suite keeps.
pub fn every_append_is_answered_and_counted_as_the_rules_say<S: Store>(make: impl Fn() -> S) {
    let cases = (
        texts(),
        proptest::collection::vec((variant(), any::<prop::sample::Index>()), 0..6),
        proptest::collection::vec(any::<u32>(), 16),
        proptest::collection::vec(1..=4_usize, 1..4),
    );
    let starts = starts_of_one_project(
        "every_append_is_answered_and_counted_as_the_rules_say",
        2,
        true,
    );
    hold::<S, _>(
        "every_append_is_answered_and_counted_as_the_rules_say",
        "every text is answered and counted as the rules of appending say",
        APPEND,
        cases,
        |(texts, variants, keys, sizes)| {
            let mut all = texts.clone();
            all.extend(
                variants
                    .iter()
                    .map(|(variant, pick)| variant.of(pick.get(texts))),
            );
            all.extend(starts.iter().cloned());
            all.push("{}".to_owned());
            let mut keyed: Vec<(u32, String)> = keys.iter().copied().cycle().zip(all).collect();
            keyed.sort_by_key(|(key, _)| *key);
            let arrived: Vec<String> = keyed.into_iter().map(|(_, text)| text).collect();
            let mut store = make();
            let mut model = Model::default();
            for batch in batches(&arrived, sizes) {
                let expected: Vec<Appended> = batch.iter().map(|text| model.append(text)).collect();
                let given: Vec<Appended> = append(&mut store, batch.clone())?
                    .iter()
                    .map(shape)
                    .collect();
                if given != expected {
                    return fail(format!(
                        "Given {batch:?}, it answered {given:?}, where the rules answer {expected:?} (positions left out). Next: answer each text as the doc of Writer::append says"
                    ));
                }
            }
            let counts = store.reader().counts().map_err(store_failed)?;
            if counts != model.counts() {
                return fail(format!(
                    "Given {arrived:?}, it counts {counts:?}, where the rules count {:?}. Next: count each text as the doc of Counts says, a replacement and a text kept out among them",
                    model.counts()
                ));
            }
            Ok(())
        },
    );
}

/// A property: a reader made before an append sees it once the append has returned. The suite
/// appends outside any group of a writer thread, so the store commits each append as it returns.
pub fn a_reader_sees_every_append_that_returned<S: Store>(make: impl Fn() -> S) {
    let cases = (texts(), proptest::collection::vec(1..=4_usize, 1..5));
    hold::<S, _>(
        "a_reader_sees_every_append_that_returned",
        "a reader sees every append that the store committed before each of its calls began, and an append that no group holds is committed as it returns",
        "the doc of Store::reader in crates/hive-store/src/contract/events.rs",
        cases,
        |(texts, sizes)| {
            let mut store = make();
            let reader = store.reader();
            for batch in batches(texts, sizes) {
                let ids: Vec<Uuid> = batch.iter().map(|text| reading(text).event.id()).collect();
                let mut last = BTreeMap::new();
                for (id, made) in ids.into_iter().zip(append(&mut store, batch)?) {
                    if let Appended::New(at) | Appended::Replaced { position: at, .. } = made {
                        last.insert(id, at);
                    }
                }
                for (id, at) in last {
                    let seen = reader
                        .get(id)
                        .map_err(store_failed)?
                        .map(|held| held.position);
                    if seen != Some(at) {
                        return fail(format!(
                            "An append put the id {id} at {at}, and a reader made before it sees {seen:?}. Next: commit an append that no group holds before it returns, and let every reader see each append that the store committed"
                        ));
                    }
                }
            }
            let early = read_all(&reader, &Scope::All, None, 4096)?.len();
            let late = read_all(&store.reader(), &Scope::All, None, 4096)?.len();
            if early != late {
                return fail(format!(
                    "A reader made before the appends reads {early} events and one made after {late}. Next: let every reader see every append that the store committed before each of its calls began"
                ));
            }
            Ok(())
        },
    );
}

// The tests: positions.

/// A property: the text of every position a store gives is at most 64 characters of
/// `[A-Za-z0-9._-]`, reads back as the same position, and reads the same as it.
pub fn a_position_reads_back_from_its_text<S: Store>(make: impl Fn() -> S) {
    hold::<S, _>(
        "a_position_reads_back_from_its_text",
        "the text of a position is at most 64 of [A-Za-z0-9._-] and reads back as the same position",
        POSITION,
        texts(),
        |texts| {
            let mut store = make();
            append(&mut store, texts.clone())?;
            let reader = store.reader();
            for stored in read_all(&reader, &Scope::All, None, 4096)? {
                let text = stored.position.to_string();
                let fits = text.len() <= Position::MAX_TEXT
                    && text
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c));
                if !fits || text.parse::<Position>() != Ok(stored.position) {
                    return fail(format!(
                        "The position {:?} is written {text:?}, which reads back as {:?}. Next: make positions with Position::new and write them only by its Display",
                        stored.position,
                        text.parse::<Position>()
                    ));
                }
                if stored.position.store() != reader.store() {
                    return fail(format!(
                        "A read of the store {} gives the position {text}. Next: make every position of the store with its own id",
                        reader.store()
                    ));
                }
            }
            Ok(())
        },
    );
}

/// A position of another store gives `Stale::OtherStore`, whatever its change, also where the
/// other store took the same events.
pub fn a_position_of_another_store_is_stale<S: Store>(make: impl Fn() -> S) {
    let texts = draw(texts());
    let (mut one, mut other) = (make(), make());
    assert_ne!(
        one.store(),
        other.store(),
        "a_position_of_another_store_is_stale: two stores made by the function given to store_suite! have one id. Next: give each store made for the suite an id of its own (StoreId::new from a draw of its own)"
    );
    append_or_panic(
        "a_position_of_another_store_is_stale",
        &mut one,
        texts.clone(),
    );
    append_or_panic("a_position_of_another_store_is_stale", &mut other, texts);
    let reader = one.reader();
    let changes = [1, 2, u64::MAX];
    for change in changes.into_iter().filter_map(NonZeroU64::new) {
        let elsewhere = Position::new(other.store(), change, 0);
        let read = reader.read(&Scope::All, Some(&elsewhere), NonZeroUsize::MIN);
        assert!(
            matches!(read, Err(ReadError::Stale(Stale::OtherStore))),
            "a_position_of_another_store_is_stale: the store {} ({}) read after {elsewhere}, a position of another store, and gave {:?}. Next: in Reader::read, give Stale::OtherStore for a position of any other store, whatever its change",
            reader.store(),
            type_name::<S>(),
            read.map(|page| page.entries.len())
        );
    }
}

/// A position of this store later than any change gives `Stale::Ahead`, also for an empty store.
pub fn a_position_ahead_of_the_store_is_stale<S: Store>(make: impl Fn() -> S) {
    let mut store = make();
    let reader = store.reader();
    let ahead = |store: &S| {
        let last = read_all(&store.reader(), &Scope::All, None, 4096)
            .unwrap_or_else(|error| {
                panic!("a_position_ahead_of_the_store_is_stale: {}", message(error))
            })
            .iter()
            .map(|stored| stored.position.change().get())
            .max()
            .unwrap_or(0);
        Position::new(
            store.store(),
            NonZeroU64::new(last + 1).expect("a change after another is not zero"),
            0,
        )
    };
    for _ in 0..2 {
        let position = ahead(&store);
        let read = reader.read(&Scope::All, Some(&position), NonZeroUsize::MIN);
        assert!(
            matches!(read, Err(ReadError::Stale(Stale::Ahead))),
            "a_position_ahead_of_the_store_is_stale: the store ({}) read after {position}, later than any change of it, and gave {:?}. Next: in Reader::read, give Stale::Ahead for a position of this store later than its last change",
            type_name::<S>(),
            read.map(|page| page.entries.len())
        );
        append_or_panic(
            "a_position_ahead_of_the_store_is_stale",
            &mut store,
            draw(texts()),
        );
    }
}

/// Where the rule of the check of a position is stated.
const CHECK: &str = "the doc of Position::check in crates/hive-store/src/contract/position.rs";

/// The changes that a batch made, each as its position and the text of its event.
fn changes<S: Store>(
    store: &mut S,
    texts: &[String],
) -> Result<Vec<(Position, String)>, TestCaseError> {
    let made = append(store, texts.to_vec())?;
    Ok(texts
        .iter()
        .zip(made)
        .filter_map(|(text, made)| match made {
            Appended::New(at) | Appended::Replaced { position: at, .. } => {
                Some((at, text.trim().to_owned()))
            }
            _ => None,
        })
        .collect())
}

/// A property: two copies of one store, as a restore leaves them, that take texts of their own
/// after the copy, now and then two texts of one id at one change, take each other's positions up
/// to the first change in which they differ and
/// refuse each other's positions from it: `Stale::Diverged` for a change that both made, and
/// `Stale::Ahead` for one later than any change of the copy that reads it.
pub fn a_copy_refuses_the_positions_of_another_copy_after_they_differ<S: Store>(
    make: impl Fn() -> S,
    copy: impl Fn(&S) -> S,
) {
    let cases = (
        texts(),
        texts(),
        texts(),
        0..4_usize,
        any::<bool>(),
        any::<bool>(),
    );
    hold::<S, _>(
        "a_copy_refuses_the_positions_of_another_copy_after_they_differ",
        "a position names one history of a store, so a copy that holds another change there refuses it",
        CHECK,
        cases,
        |(before, one, other, shared, rejoin, twins)| {
            let mut first = make();
            let base = changes(&mut first, before)?;
            let mut second = copy(&first);
            if second.store() != first.store() {
                return fail(format!(
                    "The copy of the store {} has the id {}. Next: make the copy that the fixture gives as a restore leaves it, with the id of the store it copies",
                    first.store(),
                    second.store()
                ));
            }
            // The two take the same texts first now and then, so that their changes agree for a
            // while after the copy, and now and then the same texts again after one text in which
            // they differ, so that a check made from the text of its change alone is caught. Now
            // and then the texts in which they differ are twins of the texts of the other, of one
            // id each from another source, so that a check made from the id of the event of its
            // change is caught.
            let other: Vec<String> = if *twins {
                one.iter()
                    .skip(*shared)
                    .map(|text| twin_text(text))
                    .collect()
            } else {
                other.clone()
            };
            let mut two: Vec<String> = one.iter().take(*shared).cloned().collect();
            two.extend(
                other
                    .iter()
                    .take(if *rejoin { 1 } else { other.len() })
                    .cloned(),
            );
            if *rejoin {
                two.extend(one.iter().skip(*shared + 1).cloned());
            }
            let mine = changes(&mut first, one)?;
            let theirs = changes(&mut second, &two)?;
            let same = mine
                .iter()
                .zip(&theirs)
                .take_while(|(a, b)| a.1 == b.1)
                .count();
            for ((a, _), (b, _)) in mine.iter().zip(&theirs).take(same) {
                if a != b {
                    return fail(format!(
                        "Two copies of one store took the same text at one change and gave the positions {a} and {b}. Next: make the check of a change from the check before it and the text of its event alone"
                    ));
                }
            }
            for (reads, own, given) in [
                (&second, theirs.len(), &mine),
                (&first, mine.len(), &theirs),
            ] {
                let last = base.len() + own;
                let reader = reads.reader();
                for (at, (position, _)) in base.iter().chain(given.iter()).enumerate() {
                    let read = reader.read(&Scope::All, Some(position), NonZeroUsize::MIN);
                    let shared = at < base.len() + same;
                    let change = usize::try_from(position.change().get()).unwrap_or(usize::MAX);
                    let expected = if shared {
                        "a page"
                    } else if change > last {
                        "Stale::Ahead"
                    } else {
                        "Stale::Diverged"
                    };
                    let given = match &read {
                        Ok(_) => "a page",
                        Err(ReadError::Stale(Stale::Ahead)) => "Stale::Ahead",
                        Err(ReadError::Stale(Stale::Diverged)) => "Stale::Diverged",
                        Err(_) => "another error",
                    };
                    if given != expected {
                        return fail(format!(
                            "A copy of the store with {} changes of its own after the copy read after {position}, which the other copy gave for its change {}, and gave {given} ({:?}), where the two copies {} that change. Next: keep the check of every change, refuse a position whose check is not the one held for its change with Stale::Diverged and one later than every change with Stale::Ahead, and take every other",
                            own,
                            position.change(),
                            read.map(|page| page.entries.len()),
                            if shared {
                                "share"
                            } else {
                                "differ at or before"
                            }
                        ));
                    }
                }
            }
            Ok(())
        },
    );
}

/// The sequence of a restore: a reader holds the position of change 6, the store is restored from
/// a copy of 3 changes and takes 5 other changes. A read after the position is stale, and does not
/// give the last 2 of the 8 events with no word.
pub fn a_cursor_across_a_restore_is_stale<S: Store>(make: impl Fn() -> S, copy: impl Fn(&S) -> S) {
    const TEST: &str = "a_cursor_across_a_restore_is_stale";
    let texts = draw(proptest::collection::vec(
        generate::event_of(generate::data()).prop_map(|event| text_of(&event)),
        11,
    ));
    let mut store = make();
    let new = |made: Vec<Appended>| {
        let positions: Vec<Position> = made
            .iter()
            .filter_map(|made| match made {
                Appended::New(at) => Some(*at),
                _ => None,
            })
            .collect();
        assert_eq!(
            positions.len(),
            made.len(),
            "{TEST}: events of eleven ids drawn from the generators gave {made:?}, where each is new. Next: append an event whose id the store does not hold as new"
        );
        positions
    };
    new(append_or_panic(TEST, &mut store, texts[..3].to_vec()));
    let mut restored = copy(&store);
    let cursor = new(append_or_panic(TEST, &mut store, texts[3..6].to_vec()))[2];
    new(append_or_panic(TEST, &mut restored, texts[6..].to_vec()));
    let read = restored.reader().read(
        &Scope::All,
        Some(&cursor),
        NonZeroUsize::MIN.saturating_add(15),
    );
    assert!(
        matches!(read, Err(ReadError::Stale(Stale::Diverged))),
        "{TEST}: a reader held {cursor}, the store was restored from a copy of 3 changes and took 5 others, and a read after the position gave {:?} events, where it is Stale::Diverged, as {CHECK} states. Next: keep the check of every change, and refuse a position whose check is not the one held for its change",
        read.map(|page| page.entries.len())
    );
}

// The tests: run names.

/// Where the rule of a run's name is stated.
const CLAIM: &str = "the doc of Writer::claim in crates/hive-store/src/contract/events.rs";

/// The project, the name and the run of the text of a run's start.
fn start_of(text: &str) -> (ProjectId, RunName, RunId) {
    let value: Value = serde_json::from_str(text).expect("a text of the suite is JSON");
    match (
        serde_json::from_value::<ProjectId>(value["data"]["project"].clone()),
        serde_json::from_value::<RunName>(value["data"]["name"].clone()),
        serde_json::from_value::<RunId>(value["run"].clone()),
    ) {
        (Ok(project), Ok(name), Ok(run)) => (project, name, run),
        _ => panic!(
            "the start of a run drawn from the generator of run.started names no project, name or run: {text}. Next: the data of run.started changed; mend start_of in crates/hive-store/src/contract/suite.rs"
        ),
    }
}

/// The texts of the starts of `count` runs of one project, each under a name of its own or,
/// where `one_name` says so, all under one name, each read in full.
fn starts_of_one_project(test: &str, count: usize, one_name: bool) -> Vec<String> {
    let starts = draw_of("run.started", count);
    let first: Value = serde_json::from_str(&starts[0]).expect("JSON");
    let texts: Vec<String> = starts
        .iter()
        .map(|text| {
            let mut start: Value = serde_json::from_str(text).expect("JSON");
            start["data"]["project"] = first["data"]["project"].clone();
            if one_name {
                start["data"]["name"] = first["data"]["name"].clone();
            }
            start.to_string()
        })
        .collect();
    for text in &texts {
        assert!(
            matches!(reading(text).event, ReadEvent::Read(_)),
            "{test}: the starts of this test are read in full, and {text} is not. Next: the data of run.started changed; mend how starts_of_one_project names a project in crates/hive-store/src/contract/suite.rs"
        );
    }
    texts
}

/// Claims a name, or panics where the store fails.
fn claim_or_panic<S: Store>(
    test: &str,
    store: &mut S,
    project: ProjectId,
    name: &RunName,
    run: RunId,
) -> Claim {
    store.claim(project, name, run).unwrap_or_else(|error| {
        panic!(
            "{test}: the store ({}) failed a claim: {error}",
            type_name::<S>()
        )
    })
}

/// The run that holds a name, or panics where the store fails.
fn holder<S: Store>(test: &str, store: &S, project: ProjectId, name: &RunName) -> Option<RunId> {
    store
        .reader()
        .run_named(project, name)
        .unwrap_or_else(|error| panic!("{test}: {error}"))
}

/// A name claimed by a run stays with it for good: a claim twice by the run says that it holds
/// it, a claim by another run of the project says which run holds it and moves nothing, also after
/// the run has started and ended, and a run may hold more than one name. The same name in another
/// project is free.
pub fn a_claimed_name_stays_with_its_run<S: Store>(make: impl Fn() -> S) {
    const TEST: &str = "a_claimed_name_stays_with_its_run";
    let starts = starts_of_one_project(TEST, 3, false);
    let (project, name, first) = start_of(&starts[0]);
    let (_, more, second) = start_of(&starts[1]);
    // The third start as drawn, before its project was made the one of the first.
    let (elsewhere, _, _) = start_of(&draw_of("run.started", 3)[2]);
    let mut store = make();
    let mut claim = |name: &RunName, project: ProjectId, run: RunId| {
        claim_or_panic(TEST, &mut store, project, name, run)
    };
    let taken = Claim::Taken { held_by: first };
    let answers = [
        ("a first claim", claim(&name, project, first), Claim::Held),
        (
            "a claim of the name that the run holds",
            claim(&name, project, first),
            Claim::Held,
        ),
        (
            "a claim of the name by another run",
            claim(&name, project, second),
            taken,
        ),
        (
            "a second name of the run",
            claim(&more, project, first),
            Claim::Held,
        ),
        (
            "a claim of the name in another project",
            claim(&name, elsewhere, second),
            Claim::Held,
        ),
    ];
    for (what, given, expected) in answers {
        assert_eq!(
            given,
            expected,
            "{TEST}: the store ({}) answered {what} with {given:?}, as {CLAIM} states. Next: in Writer::claim, give a name to the run that claims it first, keep it there for good, and say which run holds it",
            type_name::<S>()
        );
    }
    let end = {
        let mut end: Value = serde_json::from_str(&draw_of("run.ended", 1)[0]).expect("JSON");
        end["run"] = json!(first);
        end.to_string()
    };
    append_or_panic(TEST, &mut store, vec![starts[0].clone(), end]);
    let after = claim_or_panic(TEST, &mut store, project, &name, second);
    assert_eq!(
        after,
        taken,
        "{TEST}: the store ({}) answered a claim of the name of an ended run by another run with {after:?}. Next: keep a name with its run for good, an ended run's included",
        type_name::<S>()
    );
    for (name, project, run) in [
        (&name, project, first),
        (&more, project, first),
        (&name, elsewhere, second),
    ] {
        let held = holder(TEST, &store, project, name);
        assert_eq!(
            held,
            Some(run),
            "{TEST}: Reader::run_named gives {held:?} for a name that the run {run} claimed first. Next: give the run that holds the name"
        );
    }
}

/// A start of a run under a name that no run holds gives the run the name; a start under a name
/// that another run holds is kept and counted, and moves no claim; a start that this build cannot
/// read claims nothing.
pub fn a_start_claims_a_free_name_and_is_kept_under_a_held_one<S: Store>(make: impl Fn() -> S) {
    const TEST: &str = "a_start_claims_a_free_name_and_is_kept_under_a_held_one";
    let others = starts_of_one_project(TEST, 4, false);
    let starts = [
        others[0].clone(),
        edited(&others[1], |fields| {
            let name = start_of(&others[0]).1;
            if let Some(Value::Object(data)) = fields.get_mut("data") {
                data.insert("name".to_owned(), json!(name));
            }
        }),
    ];
    let (project, name, first) = start_of(&starts[0]);
    let (_, _, second) = start_of(&starts[1]);
    let mut store = make();
    let made = append_or_panic(TEST, &mut store, vec![starts[0].clone()]);
    assert!(
        matches!(made.as_slice(), [Appended::New(_)]),
        "{TEST}: the start of a run gave {made:?}. Next: append it as new"
    );
    let held = holder(TEST, &store, project, &name);
    assert_eq!(
        held,
        Some(first),
        "{TEST}: the store ({}) holds the name of a start under a free name for {held:?}, where the run of the start holds it, as the doc of Writer::append states. Next: give a run the name of its start where no run holds it",
        type_name::<S>()
    );
    let answer = claim_or_panic(TEST, &mut store, project, &name, second);
    assert_eq!(
        answer,
        Claim::Taken { held_by: first },
        "{TEST}: a claim by another run of a name that a start gave its run gave {answer:?}. Next: hold a name from a start as from a claim"
    );
    // A name claimed with no start yet waits for its run; a start of another run under it is kept.
    let (_, waits, third) = start_of(&others[2]);
    claim_or_panic(TEST, &mut store, project, &waits, third);
    let contested = starts[1].clone();
    let unread = edited(&others[3], |fields| {
        set(fields, "version", Some(json!(999)))
    });
    let (_, unread_name, _) = start_of(&unread);
    let made = append_or_panic(TEST, &mut store, vec![contested.clone(), unread.clone()]);
    let reader = store.reader();
    for (what, text, at) in [
        (
            "a start under a name that another run holds",
            &contested,
            &made[0],
        ),
        ("a start that this build cannot read", &unread, &made[1]),
    ] {
        let id = reading(text).event.id();
        let kept = reader
            .get(id)
            .unwrap_or_else(|error| panic!("{TEST}: {error}"))
            .map(|stored| stored.text.get().to_owned());
        assert!(
            matches!(at, Appended::New(_)) && kept.as_deref() == Some(text.as_str()),
            "{TEST}: the store ({}) gave {at:?} for {what} and holds {kept:?} for its id. Next: in Writer::append, keep every event, whatever the name it starts a run under",
            type_name::<S>()
        );
    }
    let counts = reader
        .counts()
        .unwrap_or_else(|error| panic!("{TEST}: {error}"));
    assert_eq!(
        (counts.held, counts.contested, counts.refused),
        (3, 1, 0),
        "{TEST}: the store ({}) counts {counts:?} after a start, a start under its name by another run and a start it cannot read. Next: keep all three, and count the one under a held name as contested",
        type_name::<S>()
    );
    for (name, run, what) in [
        (
            &name,
            Some(first),
            "the name that the first start gave its run",
        ),
        (&waits, Some(third), "a name that waits for its run"),
        (
            &unread_name,
            None,
            "the name of a start that this build cannot read",
        ),
    ] {
        let held = holder(TEST, &store, project, name);
        assert_eq!(
            held, run,
            "{TEST}: Reader::run_named gives {held:?} for {what}. Next: move no claim for a start under a held name, and claim nothing for a start that this build cannot read"
        );
    }
}

/// Two texts of one start of a run under two names, from the hook and from the telemetry, give the
/// run both names in both orders: one text is new, and the other replaces it or is kept out, and
/// each claims its name all the same. A store made again from the events that the store holds has
/// the name of the held text, and not the name that only the other text stated.
pub fn a_start_claims_its_name_whether_its_text_is_held_or_not<S: Store>(make: impl Fn() -> S) {
    const TEST: &str = "a_start_claims_its_name_whether_its_text_is_held_or_not";
    let starts = starts_of_one_project(TEST, 2, false);
    let (project, from_hook_name, run) = start_of(&starts[0]);
    let (_, from_telemetry_name, _) = start_of(&starts[1]);
    let hook = edited(&starts[0], |fields| {
        set(fields, "source", Some(json!("hook")))
    });
    let telemetry = edited(&starts[0], |fields| {
        set(fields, "source", Some(json!("telemetry")));
        if let Some(Value::Object(data)) = fields.get_mut("data") {
            data.insert("name".to_owned(), json!(from_telemetry_name));
        }
    });
    for text in [&hook, &telemetry] {
        assert!(
            matches!(reading(text).event, ReadEvent::Read(_)),
            "{TEST}: the starts of this test are read in full, and {text} is not. Next: the data of run.started changed; mend this test in crates/hive-store/src/contract/suite.rs"
        );
    }
    for (order, texts) in [
        (
            "from the hook and then from the telemetry, which is kept out",
            [&hook, &telemetry],
        ),
        (
            "from the telemetry and then from the hook, which replaces it",
            [&telemetry, &hook],
        ),
    ] {
        let mut store = make();
        let made = append_or_panic(TEST, &mut store, texts.map(String::clone).to_vec());
        for name in [&from_hook_name, &from_telemetry_name] {
            let held = holder(TEST, &store, project, name);
            assert_eq!(
                held,
                Some(run),
                "{TEST}: the store ({}) took two texts of the start of the run {run} {order}, the one under the name {from_hook_name} and the other under {from_telemetry_name}, answered {made:?}, and gives {held:?} for {name}. Next: in Writer::append, claim the name of every start that this build reads where no run holds it, whether its text is new, replaces the held one or is kept out, as the doc of Writer::append states",
                type_name::<S>()
            );
        }
        let mut again = make();
        let held = read_all(&store.reader(), &Scope::All, None, 16)
            .unwrap_or_else(|error| panic!("{TEST}: {}", message(error)));
        append_or_panic(
            TEST,
            &mut again,
            held.iter()
                .map(|stored| stored.text.get().to_owned())
                .collect(),
        );
        let names = (
            holder(TEST, &again, project, &from_hook_name),
            holder(TEST, &again, project, &from_telemetry_name),
        );
        assert_eq!(
            names,
            (Some(run), None),
            "{TEST}: a store made again from the events that the store ({}) holds gives {names:?} for the name of the held start and for the name that only the start kept out or replaced stated. Next: claim a name in Writer::append from the start that states it, and from nothing else",
            type_name::<S>()
        );
    }
}

/// A property: the events that a store holds, read from the beginning, are the same in every
/// order and every batching of the same texts, the starts of two runs under one name among them.
pub fn the_events_held_do_not_depend_on_the_order_of_the_texts<S: Store>(make: impl Fn() -> S) {
    let contested = starts_of_one_project(
        "the_events_held_do_not_depend_on_the_order_of_the_texts",
        3,
        true,
    );
    let cases = (
        texts(),
        proptest::collection::vec(any::<u32>(), 16),
        proptest::collection::vec(any::<u32>(), 16),
        proptest::collection::vec(1..=4_usize, 1..4),
    );
    hold::<S, _>(
        "the_events_held_do_not_depend_on_the_order_of_the_texts",
        "which events the store holds does not depend on the order in which the texts came",
        APPEND,
        cases,
        |(texts, one, two, sizes)| {
            let mut all = texts.clone();
            all.extend(contested.iter().cloned());
            let order = |keys: &[u32]| -> Vec<String> {
                let mut keyed: Vec<(u32, String)> = keys
                    .iter()
                    .copied()
                    .cycle()
                    .zip(all.iter().cloned())
                    .collect();
                keyed.sort_by_key(|(key, _)| *key);
                keyed.into_iter().map(|(_, text)| text).collect()
            };
            let held = |arrived: &[String]| -> Result<BTreeMap<Uuid, String>, TestCaseError> {
                let mut store = make();
                for batch in batches(arrived, sizes) {
                    append(&mut store, batch)?;
                }
                Ok(read_all(&store.reader(), &Scope::All, None, 4096)?
                    .into_iter()
                    .map(|stored| (stored.event.id(), stored.text.get().to_owned()))
                    .collect())
            };
            let (a, b) = (order(one), order(two));
            let (in_a, in_b) = (held(&a)?, held(&b)?);
            if in_a != in_b {
                return fail(format!(
                    "Given {a:?} it holds {in_a:?}, and given the same texts as {b:?} it holds {in_b:?}. Next: keep every event, the start of a run under a name that another run holds among them, and hold for each id the event that held_first puts first"
                ));
            }
            Ok(())
        },
    );
}

// The tests: bodies.

/// A sanitizer of the tests that says one thing of every body, and records the doors it was
/// asked at.
struct Saying {
    says: fn(&[u8]) -> Checked,
    doors: Mutex<Vec<Door>>,
}

impl Saying {
    fn new(says: fn(&[u8]) -> Checked) -> Self {
        Self {
            says,
            doors: Mutex::new(Vec::new()),
        }
    }
}

impl Sanitizer for Saying {
    fn check(&self, door: Door, body: &[u8]) -> Checked {
        self.doors
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(door);
        (self.says)(body)
    }
}

/// The reference of a body: `sha256:` and the hash of the body in lowercase hexadecimal.
fn reference_of(body: &[u8]) -> String {
    let hex: String = Sha256::digest(body)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("sha256:{hex}")
}

/// A body that passed, clean or rewritten, is stored as it passed and resolves to itself, and a
/// held or unchecked body makes no pass. The sanitizer is asked at the door `stored`.
pub fn a_body_is_stored_only_with_a_pass<S: Store>(make: impl Fn() -> S) {
    const TEST: &str = "a_body_is_stored_only_with_a_pass";
    let bodies = [
        Vec::new(),
        b"a body".to_vec(),
        draw(generate::reported_text()).into_bytes(),
    ];
    for body in bodies {
        let clean = Saying::new(|_| Checked::Clean);
        let rewritten = Saying::new(|body| {
            let mut masked = b"masked:".to_vec();
            masked.extend_from_slice(body);
            Checked::Rewritten(masked)
        });
        let mut store = make();
        for (sanitizer, stored) in [
            (&clean, body.clone()),
            (&rewritten, [b"masked:".as_slice(), &body].concat()),
        ] {
            let passed = Passed::through(sanitizer, body.clone());
            let doors = sanitizer
                .doors
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone();
            assert_eq!(
                doors,
                [Door::Stored {}],
                "{TEST}: Passed::through asks the sanitizer once, at the door stored. Next: mend Passed::through in crates/hive-store/src/contract/blobs.rs"
            );
            let passed = passed.unwrap_or_else(|why| {
                panic!("{TEST}: a body the sanitizer passed did not pass: {why}. Next: mend Passed::through in crates/hive-store/src/contract/blobs.rs")
            });
            let reference = store.put(passed).unwrap_or_else(|error| {
                panic!("{TEST}: the store ({}) did not store a body that passed: {error}. Next: store every body that passed", type_name::<S>())
            });
            assert_eq!(
                reference.as_str(),
                reference_of(&stored),
                "{TEST}: the reference of a body is sha256: and its hash as it passed, as {BLOBS} states. Next: make the reference from the body as it passed, rewritten where the sanitizer rewrote it"
            );
            let back = Blobs::get(&store, &reference);
            assert_eq!(
                back.as_ref().ok(),
                Some(&stored),
                "{TEST}: the store ({}) gives back {back:?} for {reference:?}. Next: give back the body as it passed",
                type_name::<S>()
            );
        }
        let held: fn(&[u8]) -> Checked = |_| Checked::Held;
        let unchecked: fn(&[u8]) -> Checked = |_| Checked::Unchecked;
        for (says, why) in [(held, NotPassed::Held), (unchecked, NotPassed::Unchecked)] {
            assert_eq!(
                Passed::through(&Saying::new(says), body.clone()),
                Err(why),
                "{TEST}: a body the sanitizer said {why:?} of has no pass, so no store can take it. Next: mend Passed::through in crates/hive-store/src/contract/blobs.rs"
            );
        }
    }
}

/// The sanitizer of phase 1 makes no pass, so no body is stored.
pub fn the_sanitizer_of_phase_one_passes_nothing<S: Store>(make: impl Fn() -> S) {
    let _ = make;
    for body in [Vec::new(), b"a body".to_vec(), vec![0; 4096]] {
        assert_eq!(
            Passed::through(&NoSanitizer, body),
            Err(NotPassed::Unchecked),
            "the_sanitizer_of_phase_one_passes_nothing: in phase 1 no sanitizer exists, so nothing is checked and no body is stored. Next: let NoSanitizer say Checked::Unchecked of every body, and Passed::through make no pass of an unchecked body, in crates/hive-store/src/contract/blobs.rs"
        );
    }
}

/// One body put twice gives one reference, `sha256:` and its hash, and two bodies two.
pub fn one_body_put_twice_has_one_reference<S: Store>(make: impl Fn() -> S) {
    const TEST: &str = "one_body_put_twice_has_one_reference";
    let clean = Saying::new(|_| Checked::Clean);
    let mut store = make();
    let mut put = |body: &[u8]| {
        let passed = Passed::through(&clean, body.to_vec()).expect("a clean body passes");
        store.put(passed).unwrap_or_else(|error| {
            panic!(
                "{TEST}: the store ({}) did not store a body that passed: {error}. Next: store every body that passed",
                type_name::<S>()
            )
        })
    };
    let (one, again, other) = (put(b"one body"), put(b"one body"), put(b"another body"));
    assert_eq!(
        one, again,
        "{TEST}: one body put twice has one reference. Next: make the reference from the content alone"
    );
    assert_eq!(
        one.as_str(),
        reference_of(b"one body"),
        "{TEST}: the reference is sha256: and the hash of the body, as {BLOBS} states"
    );
    assert_ne!(
        one, other,
        "{TEST}: two bodies have two references. Next: make the reference from the content alone"
    );
}

/// A reference that no body of the store has is unknown, of today's scheme or of another.
pub fn an_unknown_reference_is_unknown<S: Store>(make: impl Fn() -> S) {
    let clean = Saying::new(|_| Checked::Clean);
    let mut store = make();
    let passed = Passed::through(&clean, b"a body".to_vec()).expect("a clean body passes");
    store.put(passed).unwrap_or_else(|error| {
        panic!("an_unknown_reference_is_unknown: the store did not store a body: {error}")
    });
    for text in [
        reference_of(b"no body of this store"),
        format!("keyed:{}", "ab".repeat(32)),
    ] {
        let reference = BodyRef::try_from(text).expect("a reference");
        let got = Blobs::get(&store, &reference);
        assert!(
            matches!(got, Err(BlobError::Unknown)),
            "an_unknown_reference_is_unknown: the store ({}) gives {got:?} for {reference:?}, which no body of it has. Next: give BlobError::Unknown for a reference the store never made",
            type_name::<S>()
        );
    }
}

// The toy projections.

/// A plain fold that cannot take an event in place: the events and the bytes of their texts by
/// the stated name of their kind.
#[derive(Default, Debug)]
struct Sum(BTreeMap<String, (u64, usize)>);

impl Sum {
    fn state(&self) -> BTreeMap<String, (u64, usize)> {
        self.0.clone()
    }
}

impl Projection for Sum {
    fn name(&self) -> &'static str {
        "suite_sum"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        let kind = event
            .stated
            .kind
            .as_ref()
            .map_or_else(String::new, |kind| kind.as_str().to_owned());
        let entry = self.0.entry(kind).or_default();
        entry.0 += 1;
        entry.1 += event.text.get().len();
    }

    fn reset(&mut self) {
        self.0.clear();
    }
}

/// The kinds the keyed toy reads: the first half of the kinds of this build.
const HALF: &[&str] = Data::KINDS.split_at(Data::KINDS.len() / 2).0;

/// A projection that keeps the text of each event of the kinds it reads, by its id, and takes an
/// event that comes again in place of the earlier one.
#[derive(Default, Debug)]
struct Keyed(BTreeMap<Uuid, String>);

impl Keyed {
    fn state(&self) -> BTreeMap<Uuid, String> {
        self.0.clone()
    }
}

impl Projection for Keyed {
    fn name(&self) -> &'static str {
        "suite_keyed"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(HALF)
    }

    fn apply(&mut self, event: &Stored) {
        self.0.insert(event.event.id(), event.text.get().to_owned());
    }

    fn replace(&mut self, event: &Stored) -> bool {
        if self.reads().takes(event) {
            self.apply(event);
        } else {
            self.0.remove(&event.event.id());
        }
        true
    }

    fn reset(&mut self) {
        self.0.clear();
    }
}

// The generators.

/// The text of an event as this build writes it.
fn text_of(event: &Event) -> String {
    serde_json::to_string(event).unwrap_or_else(|error| panic!("an event is JSON: {error}"))
}

/// The text of any event: of every kind as this build writes it, one that a reader keeps unread,
/// or one with a part of its envelope that this build does not read.
fn text() -> BoxedStrategy<String> {
    let event = || generate::event_of(generate::data()).prop_map(|event| text_of(&event));
    let unreadable = select(vec![
        ("source", json!("API")),
        ("at", json!("yesterday")),
        ("version", json!("1")),
        ("node", json!(7)),
    ]);
    prop_oneof![
        6 => event(),
        2 => generate::unread_text().prop_map(|(text, _)| text),
        1 => (event(), unreadable)
            .prop_map(|(text, (name, value))| edited(&text, |fields| set(fields, name, Some(value)))),
    ]
    .boxed()
}

/// Up to eight texts of events, some with a twin under the same id.
fn texts() -> BoxedStrategy<Vec<String>> {
    proptest::collection::vec((text(), proptest::option::weighted(0.3, twin())), 1..8)
        .prop_map(|items| {
            items
                .into_iter()
                .flat_map(|(text, twin)| {
                    let other = twin.map(|twin| twin.of(&text));
                    core::iter::once(text).chain(other)
                })
                .collect()
        })
        .boxed()
}

/// A twin of an event: the same event from another source at another time, either of them now
/// and then in a form this build does not read, or left out.
#[derive(Clone, Debug)]
struct Twin {
    source: Option<Value>,
    at: Option<Value>,
}

impl Twin {
    /// The twin of a text.
    fn of(&self, text: &str) -> String {
        edited(text, |fields| {
            set(fields, "source", self.source.clone());
            set(fields, "at", self.at.clone());
        })
    }
}

fn twin() -> BoxedStrategy<Twin> {
    let named = vec![
        "hive",
        "launch_stream",
        "hook",
        "telemetry",
        "status_line",
        "transcript_import",
        "zz_later",
    ];
    let source = prop_oneof![
        8 => select(named).prop_map(|name| Some(json!(name))),
        1 => select(vec![json!("API"), json!(7), Value::Null]).prop_map(Some),
        1 => Just(None),
    ];
    let at = prop_oneof![
        8 => generate::timestamp().prop_map(|at| Some(json!(at))),
        1 => select(vec![json!("yesterday"), json!(0), Value::Null]).prop_map(Some),
        1 => Just(None),
    ];
    (source, at)
        .prop_map(|(source, at)| Twin { source, at })
        .boxed()
}

/// Another event of the same id: a twin, of another version or none this build reads now and
/// then, and with data that this build does not read now and then.
#[derive(Clone, Debug)]
struct Variant {
    twin: Twin,
    version: Option<Option<Value>>,
    data: bool,
}

impl Variant {
    fn of(&self, text: &str) -> String {
        edited(&self.twin.of(text), |fields| {
            if let Some(version) = &self.version {
                set(fields, "version", version.clone());
            }
            if self.data
                && let Some(Value::Object(data)) = fields.get_mut("data")
            {
                data.insert("later_part".to_owned(), json!(1));
            }
        })
    }
}

fn variant() -> BoxedStrategy<Variant> {
    let version = prop_oneof![
        3 => Just(None),
        2 => (1..5_u32).prop_map(|version| Some(Some(json!(version)))),
        1 => select(vec![Some(json!(0)), Some(json!("2")), Some(Value::Null), None]).prop_map(Some),
    ];
    (twin(), version, proptest::bool::weighted(0.2))
        .prop_map(|(twin, version, data)| Variant {
            twin,
            version,
            data,
        })
        .boxed()
}

/// A text with its fields changed.
fn edited(text: &str, edit: impl FnOnce(&mut Map<String, Value>)) -> String {
    let mut value: Value = serde_json::from_str(text)
        .unwrap_or_else(|error| panic!("a text of an event is JSON: {error}"));
    match value.as_object_mut() {
        Some(fields) => edit(fields),
        None => panic!("an event is a JSON object: {text}"),
    }
    value.to_string()
}

/// Sets a field, or leaves it out where the value is `None`.
fn set(fields: &mut Map<String, Value>, name: &str, value: Option<Value>) {
    match value {
        Some(value) => {
            fields.insert(name.to_owned(), value);
        }
        None => {
            fields.remove(name);
        }
    }
}

/// The text of an event from another source and at another time, both read by this build.
fn twin_text(text: &str) -> String {
    let source = if reading(text)
        .stated
        .source
        .as_ref()
        .map(|source| source.as_str())
        == Some("hive")
    {
        "transcript_import"
    } else {
        "hive"
    };
    edited(text, |fields| {
        set(fields, "source", Some(json!(source)));
    })
}

/// One value of a strategy, drawn from the one configuration of the property tests.
fn draw<T: Debug>(strategy: impl Strategy<Value = T>) -> T {
    let mut runner = TestRunner::new(config());
    strategy
        .new_tree(&mut runner)
        .unwrap_or_else(|why| panic!("a generator gave no value: {why}"))
        .current()
}

/// Texts of events of one kind that keep every rule, drawn from the generator of that kind.
fn draw_of(kind: &str, count: usize) -> Vec<String> {
    let generator = generate::generators()
        .into_iter()
        .find(|generator| generator.name == kind)
        .unwrap_or_else(|| {
            panic!("hive-core has no generator of {kind}: the suite of the store names a kind that is gone, so mend the test that draws it in crates/hive-store/src/contract/suite.rs")
        });
    let mut runner = TestRunner::new(config());
    (0..count)
        .map(|_| {
            let event = generate::event_of(generator.data.clone())
                .new_tree(&mut runner)
                .unwrap_or_else(|why| panic!("the generator of {kind} gave no event: {why}"))
                .current();
            text_of(&event)
        })
        .collect()
}

/// Two texts of one event of a kind that differ as `other` makes them differ, both read in full
/// and from two sources, from the first of the drawn events where `other` finds what it changes.
fn case_of(
    test: &str,
    kind: &str,
    needs: &str,
    other: impl Fn(&Value) -> Option<Value>,
) -> (String, String) {
    for text in draw_of(kind, 256) {
        let event: Value = serde_json::from_str(&text).expect("an event is JSON");
        let Some(changed) = other(&event) else {
            continue;
        };
        let changed = twin_text(&changed.to_string());
        let read = |text: &str| matches!(reading(text).event, ReadEvent::Read(_));
        if read(&text) && read(&changed) {
            return (text, changed);
        }
    }
    panic!(
        "{test}: of 256 events of {kind} drawn from its generator, none has {needs} that this test can change and still read. Next: the data of {kind} or its generator changed; mend this case in crates/hive-store/src/contract/suite.rs to make the same difference in the new shape"
    );
}

/// Appends two texts of one id that differ in one part, in both orders, and holds the store to
/// the event of the rule and to the record of the difference.
fn difference<S: Store>(test: &str, make: &dyn Fn() -> S, one: &str, other: &str, part: Part) {
    let first = first_by_rule(&[one.to_owned(), other.to_owned()]);
    let id = reading(one).event.id();
    for (a, b) in [(one, other), (other, one)] {
        let mut store = make();
        let made = append_or_panic(test, &mut store, vec![a.to_owned(), b.to_owned()]);
        assert!(
            matches!(
                made[1],
                Appended::Replaced { differs: true, .. } | Appended::Kept { differs: true }
            ),
            "{test}: the store ({}) gave {:?} for an event that differs from the held one in its {part:?}. Next: compare the two by differs in Writer::append and say that they differ",
            type_name::<S>(),
            made[1]
        );
        let reader = store.reader();
        let held = reader
            .get(id)
            .unwrap_or_else(|error| panic!("{test}: {error}"))
            .map(|stored| stored.text.get().to_owned());
        assert_eq!(
            held.as_deref(),
            Some(first.as_str()),
            "{test}: given {a} and then {b}, the store ({}) holds another event than held_first puts first. Next: hold the event that comes first, as {HELD} states",
            type_name::<S>()
        );
        let record = reader
            .difference(id)
            .unwrap_or_else(|error| panic!("{test}: {error}"));
        let found = record.as_ref().map(|record| {
            (
                record.count,
                record.parts.clone(),
                record.first.get().to_owned(),
            )
        });
        assert_eq!(
            found,
            Some((1, BTreeSet::from([part]), b.to_owned())),
            "{test}: the store ({}) records {found:?} for two events that differ in their {part:?}, the second of which came last. Next: record each difference with its parts and the text of the first event that differed, as the doc of Difference in crates/hive-store/src/contract/events.rs states",
            type_name::<S>()
        );
        let counts = reader
            .counts()
            .unwrap_or_else(|error| panic!("{test}: {error}"));
        assert_eq!(
            (counts.held, counts.differing),
            (1, 1),
            "{test}: the store ({}) counts {counts:?} for one id whose events differ. Next: count the id once as held and once as differing",
            type_name::<S>()
        );
    }
}

// What the tests share.

/// A text read as an event, with what it states and its text, as a store reads it.
struct Reading {
    event: ReadEvent,
    stated: Stated,
    raw: Box<RawValue>,
}

impl Reading {
    fn candidate(&self) -> Candidate<'_> {
        Candidate {
            event: &self.event,
            stated: &self.stated,
            text: &self.raw,
        }
    }
}

/// Reads a text that the suite made as an event.
fn reading(text: &str) -> Reading {
    let raw: Box<RawValue> = serde_json::from_str(text)
        .unwrap_or_else(|error| panic!("a text the suite made is JSON: {error}: {text}"));
    let (event, stated) = ReadEvent::from_text_stated(raw.clone())
        .unwrap_or_else(|error| panic!("a text the suite made is an event: {error}: {text}"));
    Reading { event, stated, raw }
}

/// The text of the event that the rule of the held event puts first among texts of one id, white
/// space around them left out.
fn first_by_rule(texts: &[String]) -> String {
    let readings: Vec<Reading> = texts.iter().map(|text| reading(text)).collect();
    readings
        .iter()
        .min_by(|a, b| held_first(a.candidate(), b.candidate()))
        .map(|first| first.raw.get().to_owned())
        .unwrap_or_default()
}

/// A run or a session, as a key of a set.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum ScopeKey {
    Run(RunId),
    Session(SessionId),
}

impl ScopeKey {
    fn scope(self) -> Scope {
        match self {
            Self::Run(run) => Scope::Run(run),
            Self::Session(session) => Scope::Session(session),
        }
    }
}

/// Texts in batches of the given sizes, in turn.
fn batches(texts: &[String], sizes: &[usize]) -> Vec<Vec<String>> {
    let mut batches = Vec::new();
    let mut rest = texts;
    for size in sizes.iter().cycle() {
        if rest.is_empty() {
            break;
        }
        let (batch, after) = rest.split_at((*size).clamp(1, rest.len()));
        batches.push(batch.to_vec());
        rest = after;
    }
    batches
}

/// Appends a batch, or fails the case where the store fails.
fn append<S: Store>(store: &mut S, batch: Vec<String>) -> Result<Vec<Appended>, TestCaseError> {
    let size = batch.len();
    let made = store.append(batch).map_err(store_failed)?;
    if made.len() != size {
        return fail(format!(
            "A batch of {size} texts gave {} answers. Next: say for each text of a batch what became of it",
            made.len()
        ));
    }
    Ok(made)
}

/// Appends a batch, or panics where the store fails.
fn append_or_panic<S: Store>(test: &str, store: &mut S, batch: Vec<String>) -> Vec<Appended> {
    append(store, batch).unwrap_or_else(|error| {
        panic!(
            "{test}: the store ({}): {}",
            type_name::<S>(),
            message(error)
        )
    })
}

/// What a failed case says.
fn message(error: TestCaseError) -> String {
    match error {
        TestCaseError::Fail(why) | TestCaseError::Reject(why) => why.message().to_owned(),
    }
}

/// Every event of a scope after a position, read in pages of the given size, where no notice that
/// an id left may come: a read of every event, or a read from the beginning.
fn read_all(
    reader: &dyn Reader,
    scope: &Scope,
    after: Option<&Position>,
    limit: usize,
) -> Result<Vec<Stored>, TestCaseError> {
    let limit = NonZeroUsize::new(limit).unwrap_or(NonZeroUsize::MIN);
    let mut at = after.copied();
    let mut all = Vec::new();
    loop {
        let page = reader.read(scope, at.as_ref(), limit).map_err(|error| {
            TestCaseError::fail(format!(
                "A read of {scope:?} after {at:?} failed: {error}. Next: give a page for a position the store gave"
            ))
        })?;
        if page.entries.len() > limit.get() {
            return fail(format!(
                "A read of at most {limit} gave {} entries. Next: give at most the limit",
                page.entries.len()
            ));
        }
        for entry in page.entries {
            match entry {
                Entry::Event(stored) => all.push(*stored),
                Entry::Left { id, position } => {
                    return fail(format!(
                        "A read of {scope:?} after {at:?}, where it started {}, gave a notice that the id {id} left at {position}. Next: give a notice only in a read of a run or a session after a position, as {READ} states",
                        if after.is_none() {
                            "at the beginning"
                        } else {
                            "after a position"
                        }
                    ));
                }
            }
        }
        if !page.more {
            return Ok(all);
        }
        match page.until {
            Some(until) if Some(until) != at => at = Some(until),
            until => {
                return fail(format!(
                    "A page says that more follows, and its until is {until:?} after a read after {at:?}. Next: give as until the position up to which the store looked"
                ));
            }
        }
    }
}

/// The failure of a case where the store failed.
fn store_failed(error: impl core::fmt::Display) -> TestCaseError {
    TestCaseError::fail(format!(
        "The store failed: {error}. Next: a store made for the suite appends and reads, so mend the error"
    ))
}

/// The failure of a case.
fn fail<T>(why: String) -> Result<T, TestCaseError> {
    Err(TestCaseError::fail(why))
}

/// The reason and the case of a failed run.
fn failure<T: Debug>(error: TestError<T>) -> (String, String) {
    match error {
        TestError::Fail(why, case) => (why.message().to_owned(), format!("{case:#?}")),
        TestError::Abort(why) => (why.message().to_owned(), String::from("none")),
    }
}

/// Runs a property of the suite from the one configuration of the property tests, and panics with
/// the test, the rule, the doc that states it, what to mend and the smallest case where the store
/// breaks it.
fn hold<S: Store, T: Debug>(
    test: &str,
    rule: &str,
    place: &str,
    cases: impl Strategy<Value = T>,
    check: impl Fn(&T) -> Result<(), TestCaseError>,
) {
    let mut runner = TestRunner::new(config());
    if let Err(error) = runner.run(&cases, |case| check(&case)) {
        let (why, case) = failure(error);
        panic!(
            "{test}: the store {} does not keep the rule \"{rule}\", which {place} states.\n{why}.\nThe smallest case that shows it:\n{case}",
            type_name::<S>()
        );
    }
}
