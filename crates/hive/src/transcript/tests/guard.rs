//! The masks over a vault of a home of the test, whose store of the system is in memory.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use hive_core::event::secret::Delivery;
use hive_core::time::Timestamp;
use hive_vault::backends::Secret;
use hive_vault::vault::Add;

use super::super::guard::Guard;
use super::super::mask::Masks;
use crate::daemon::home::write_own_file;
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
        let masks = guard
            .masks(Timestamp::MIN)
            .expect("the vault gives a matcher");
        assert_eq!(masks.shown(&both).masked, 1);
    }
    assert_eq!(
        opened.load(Ordering::Relaxed),
        1,
        "the vault is opened again only where it changed"
    );
    add(&joined, "client/two", 1);
    let masks = guard
        .masks(Timestamp::MIN)
        .expect("the vault gives a matcher");
    assert_eq!(masks.shown(&both).text, "vault:client/one vault:client/two");
}

#[test]
fn a_vault_whose_key_is_out_of_reach_gives_no_masks_until_it_is_back() {
    let joined = Arc::new(Joined::new("transcript-guard-away"));
    add(&joined, "client/one", 0);
    let away = Arc::clone(&joined);
    let shut = Guard::opening(joined.home.folder(), move |_| Ok(Some(away.book())));
    assert!(
        shut.masks(Timestamp::MIN).is_none(),
        "a vault without its store"
    );
    let (guard, _) = guard_of(&joined);
    assert!(guard.masks(Timestamp::MIN).is_some());
}

#[test]
fn a_home_without_a_vault_has_nothing_to_replace() {
    let joined = Joined::fresh("transcript-guard-none");
    let masks = Guard::new(joined.home.folder())
        .masks(Timestamp::MIN)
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
    assert!(guard.masks(Timestamp::MIN).is_none());
}

/// The token of a daemon, which is invented, and one that another start drew.
const TOKEN: &str = "Qm7-xT2_vLk9RzA4bNc8WdE1fGh3JpS5uYt6oKi0MaX";
const ANOTHER: &str = "k9PwC4_zHt7RbX2-nUf6JgS1mDq8VyL3aEo5KiN0pGx";

fn draws(joined: &Joined, token: &str) {
    let text = format!(r#"{{"port":47123,"token":"{token}"}}"#);
    write_own_file(joined.home.folder(), "api.json", text.as_bytes()).expect("it is written");
}

/// The values of Hive itself change with each start and each session, and the vault is not opened again for them.
#[test]
fn a_value_of_hive_itself_is_masked_beside_those_of_the_vault() {
    let joined = Arc::new(Joined::new("transcript-guard-own"));
    add(&joined, "client/one", 0);
    draws(&joined, TOKEN);
    let (guard, opened) = guard_of(&joined);
    let masks = || guard.masks(Timestamp::MIN).expect("there are masks");
    let before = masks();
    let one = text_of(&joined, 0);
    let shown = before.shown(&format!("{TOKEN} {one} {ANOTHER} {TOKEN}"));
    assert_eq!(
        (shown.text, shown.masked),
        (
            format!("vault:hive/api-token vault:client/one {ANOTHER} vault:hive/api-token"),
            3
        )
    );
    let input = before.input(&format!(r#"{{"command":"curl -H 'Bearer {TOKEN}'"}}"#));
    assert_eq!(
        input.text,
        r#"{"command":"curl -H 'Bearer vault:hive/api-token'"}"#
    );
    assert!(before.mark(TOKEN).is_none(), "it is no id");
    assert!(Masks::same(&before, &masks()));
    draws(&joined, ANOTHER);
    let after = masks();
    assert!(
        !Masks::same(&before, &after),
        "what was read before is read again"
    );
    let shown = after.shown(&format!("{TOKEN}, {ANOTHER}, {one}"));
    assert_eq!(
        shown.text,
        "vault:hive/api-token, vault:hive/api-token, vault:client/one"
    );
    assert_eq!(opened.load(Ordering::Relaxed), 1);
}

/// A home without a vault has the values of Hive all the same, and a file of them that does not read holds back no text.
#[test]
fn a_home_without_a_vault_masks_the_values_of_hive_itself() {
    let joined = Joined::fresh("transcript-guard-own-alone");
    let guard = Guard::new(joined.home.folder());
    let masks = || guard.masks(Timestamp::MIN).expect("nothing is guarded");
    let before = masks();
    assert_eq!(before.shown(TOKEN).masked, 0);
    assert!(Masks::same(&before, &Arc::new(Masks::none())));
    draws(&joined, TOKEN);
    let after = masks();
    assert_eq!(after.shown(TOKEN).text, "vault:hive/api-token");
    assert!(!Masks::same(&before, &after));
    write_own_file(joined.home.folder(), "api.json", b"{").expect("it is written");
    assert_eq!(masks().shown(TOKEN).text, "vault:hive/api-token");
}
