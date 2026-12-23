//! The masks over a vault of a home of the test, whose store of the system is in memory.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use hive_core::event::secret::Delivery;
use hive_vault::backends::Secret;
use hive_vault::vault::Add;

use super::super::guard::Guard;
use crate::vault::tests::{Joined, everywhere, handle};

/// The guard of the vault of `joined`, and how often it opened the vault.
fn guard_of(joined: &Arc<Joined>) -> (Guard, Arc<AtomicUsize>) {
    let opened = Arc::new(AtomicUsize::new(0));
    let (count, vault) = (Arc::clone(&opened), Arc::clone(joined));
    let guard = Guard::opening(joined.home.folder(), move |_| {
        count.fetch_add(1, Ordering::Relaxed);
        Ok(Some(vault.vault()))
    });
    (guard, opened)
}

fn add(joined: &Joined, path: &str, n: usize) {
    joined
        .vault()
        .add(
            Add {
                handle: handle(path),
                backend: None,
                delivery: Some(Delivery::Environment),
                scope: everywhere(),
            },
            Secret::new(joined.canary.values()[n].clone()),
        )
        .expect("the value is added");
}

fn text_of(joined: &Joined, n: usize) -> String {
    String::from_utf8_lossy(&joined.canary.values()[n]).into_owned()
}

#[test]
fn a_value_that_the_person_adds_is_masked_from_the_next_text_on() {
    let joined = Arc::new(Joined::new("transcript-guard-adds"));
    add(&joined, "client/one", 0);
    let (guard, opened) = guard_of(&joined);
    let both = format!("{} {}", text_of(&joined, 0), text_of(&joined, 1));
    for _ in 0..3 {
        let masks = guard.masks().expect("the vault gives a matcher");
        assert_eq!(masks.shown(&both).masked, 1);
    }
    assert_eq!(
        opened.load(Ordering::Relaxed),
        1,
        "the vault is opened again only where it changed"
    );
    add(&joined, "client/two", 1);
    let masks = guard.masks().expect("the vault gives a matcher");
    assert_eq!(masks.shown(&both).text, "vault:client/one vault:client/two");
}

#[test]
fn a_vault_whose_key_is_out_of_reach_gives_no_masks_until_it_is_back() {
    let joined = Arc::new(Joined::new("transcript-guard-away"));
    add(&joined, "client/one", 0);
    let away = Arc::clone(&joined);
    let shut = Guard::opening(joined.home.folder(), move |_| Ok(Some(away.book())));
    assert!(shut.masks().is_none(), "a vault without its store");
    let (guard, _) = guard_of(&joined);
    assert!(guard.masks().is_some());
}

#[test]
fn a_home_without_a_vault_has_nothing_to_replace() {
    let joined = Joined::fresh("transcript-guard-none");
    let masks = Guard::new(joined.home.folder())
        .masks()
        .expect("nothing is guarded");
    assert_eq!(masks.shown(&text_of(&joined, 0)).masked, 0);
}

#[test]
fn a_vault_that_does_not_open_gives_no_masks() {
    let joined = Arc::new(Joined::new("transcript-guard-broken"));
    add(&joined, "client/one", 0);
    let guard = Guard::opening(joined.home.folder(), |_| {
        Err(crate::vault::NotOpened::Home("it does not read".to_owned()))
    });
    assert!(guard.masks().is_none());
}
