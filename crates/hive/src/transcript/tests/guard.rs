//! The masks over a vault of a home of the test, whose store of the system is in memory.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use hive_core::event::secret::Delivery;
use hive_core::time::Timestamp;
use hive_testkit::runner::home::Home;
use hive_vault::backends::Secret;
use hive_vault::folder::Folder;
use hive_vault::vault::Add;

use super::super::guard::Guard;
use super::super::mask::Masks;
use crate::daemon::home::write_own_file;
use crate::vault::tests::away::{LINKS, unlink};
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

/// A home in which no vault was found gives no text once its vault is away, behind a link that leads to nothing, and
/// gives it again once the link is gone.
#[test]
fn a_vault_that_is_away_gives_no_masks_also_where_none_was_before() {
    for (kind, links) in LINKS {
        let joined = Joined::fresh("transcript-guard-gone");
        let home = joined.home.folder();
        let guard = Guard::new(home);
        let gives = || guard.masks(Timestamp::MIN).is_some();
        assert!(gives(), "{kind}: a home without a vault");
        let link = crate::vault::folder(home);
        if !links(&home.join("taken"), &link) {
            continue;
        }
        assert!(!gives(), "{kind}: the vault is away");
        unlink(&link);
        assert!(gives(), "{kind}: the link is gone");
    }
}

/// So it is where the home goes away with its vault, behind a link or with no link, and where a file comes into the
/// place of the home or of the folder.
#[test]
fn a_home_that_is_away_gives_no_masks_until_it_is_back() {
    let ways = LINKS.iter().map(|&(kind, links)| (kind, Some(links)));
    for (kind, links) in ways.chain([("no link", None)]) {
        let place = Home::new("transcript-guard-home").expect("a folder of the test");
        let (home, taken) = (place.folder().join("home"), place.folder().join("taken"));
        let drive = if links.is_some() {
            place.folder().join("drive")
        } else {
            home.clone()
        };
        std::fs::create_dir(&drive).expect("the drive");
        if links.is_some_and(|links| !links(&drive, &home)) {
            continue;
        }
        let guard = Guard::new(&home);
        let gives = || guard.masks(Timestamp::MIN).is_some();
        assert!(gives(), "{kind}: a home without a vault");
        std::fs::rename(&drive, &taken).expect("the drive goes");
        assert!(!gives(), "{kind}: the home is away");
        std::fs::write(&drive, "").expect("a file");
        assert!(!gives(), "{kind}: a file is no home");
        std::fs::remove_file(&drive).expect("the file goes");
        std::fs::rename(&taken, &drive).expect("the drive is back");
        assert!(gives(), "{kind}: the home is back");
        let folder = crate::vault::folder(&home);
        std::fs::write(&folder, "").expect("a file");
        assert!(!gives(), "{kind}: a file is no folder of a vault");
        std::fs::remove_file(&folder).expect("the file goes");
        assert!(gives(), "{kind}: the file is gone");
    }
}

/// A vault that goes while it is opened, before its other files are read, reads as one that guards nothing. What was
/// made of it is neither given nor kept, although each of its files is as before once it is back.
#[test]
fn what_was_read_while_the_vault_changed_gives_no_masks() {
    let joined = Arc::new(Joined::new("transcript-guard-goes"));
    add(&joined, "client/one", 0);
    let folder = crate::vault::folder(joined.home.folder());
    let taken = joined.home.folder().join("taken");
    let (vault, from, to) = (Arc::clone(&joined), folder.clone(), taken.clone());
    let goes = AtomicUsize::new(1);
    let guard = Guard::opening(joined.home.folder(), move |_| {
        let opened = vault.vault();
        if goes.swap(0, Ordering::Relaxed) == 1 {
            std::fs::rename(&from, &to).expect("the vault goes");
        }
        Ok(Some(opened))
    });
    let given = guard.masks(Timestamp::MIN);
    assert!(given.is_none(), "the vault went while it was read");
    std::fs::rename(&taken, &folder).expect("the vault is back");
    let masks = guard.masks(Timestamp::MIN).expect("it is read again");
    assert_eq!(masks.shown(&text_of(&joined, 0)).text, "vault:client/one");
}

/// A folder that lost the file with the id of its vault is no home without one for as long as anything is left in it
/// that a vault writes after its id. The lock is taken before that and says nothing, as does a file of another.
#[test]
fn what_is_left_of_a_vault_gives_no_masks() {
    let joined = Arc::new(Joined::new("transcript-guard-left"));
    add(&joined, "client/one", 0);
    let folder = Folder::at(crate::vault::folder(joined.home.folder()));
    let away = joined.home.folder().join("away");
    let (vault, id) = (Arc::clone(&joined), folder.id_file());
    let guard = Guard::opening(joined.home.folder(), move |_| {
        Ok(id.exists().then(|| vault.vault()))
    });
    let gives = || guard.masks(Timestamp::MIN).is_some();
    assert!(gives(), "the vault stands");
    std::fs::rename(folder.id_file(), &away).expect("the id goes");
    assert!(!gives(), "the other files are there");
    std::fs::rename(&away, folder.id_file()).expect("the id is back");
    assert!(gives(), "the vault stands again");

    std::fs::remove_dir_all(folder.root()).expect("the vault goes");
    std::fs::create_dir(folder.root()).expect("the folder of a vault");
    for says_nothing in [folder.lock_file(), folder.root().join("other")] {
        std::fs::write(&says_nothing, "").expect("a file in it");
        assert!(gives(), "{}", says_nothing.display());
    }
    let files = [
        folder.book(),
        folder.known(),
        folder.key_record(),
        folder.file_key(),
    ];
    for left in files {
        std::fs::write(&left, "").expect("a file of the vault");
        assert!(!gives(), "{}", left.display());
        std::fs::remove_file(&left).expect("the file goes");
        assert!(gives(), "{} is gone", left.display());
    }
    for left in [folder.files(), folder.grants()] {
        std::fs::create_dir(&left).expect("a folder of the vault");
        assert!(!gives(), "{}", left.display());
        std::fs::remove_dir(&left).expect("the folder goes");
        assert!(gives(), "{} is gone", left.display());
    }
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
