use std::collections::BTreeSet;
use std::path::{Component, Path};

use hive_core::event::secret::Delivery;
use hive_core::handle::{Backend, Handle};
use hive_core::id::NodeId;
use hive_core::strategy::{config, every, handle, id, scope, timestamp};
use proptest::prelude::*;
use serde_json::{Value, json};

use super::*;
use crate::folder::SeededKeys;

fn vault_id() -> impl Strategy<Value = VaultId> {
    any::<[u8; VaultId::BYTES]>().prop_map(VaultId::of_bytes)
}

fn mark() -> impl Strategy<Value = Mark> {
    any::<[u8; Mark::BYTES]>().prop_map(Mark::of_bytes)
}

fn key_id() -> impl Strategy<Value = KeyId> {
    any::<[u8; KeyId::BYTES]>().prop_map(KeyId::of_bytes)
}

fn record() -> impl Strategy<Value = Record> {
    (
        (
            handle(),
            every::<Backend>(),
            mark(),
            id(NodeId::new),
            every::<Delivery>(),
        ),
        (scope(), every::<Guard>(), any::<bool>(), timestamp()),
        proptest::option::of(timestamp()),
    )
        .prop_map(
            |((handle, backend, mark, node, delivery), (scope, guard, seen, stored), rotated)| {
                Record {
                    handle,
                    backend,
                    mark,
                    node,
                    delivery,
                    scope,
                    guard,
                    seen,
                    stored,
                    rotated,
                }
            },
        )
}

fn book() -> impl Strategy<Value = Book> {
    proptest::collection::vec(record(), 0..6).prop_map(|records| {
        let mut book = Book::default();
        for record in records {
            book.put(record);
        }
        book
    })
}

fn one_record() -> Record {
    use proptest::strategy::ValueTree as _;
    use proptest::test_runner::TestRunner;
    let mut runner = TestRunner::new(config());
    record().new_tree(&mut runner).unwrap().current()
}

fn first_id() -> VaultId {
    VaultId::of_bytes([7; VaultId::BYTES])
}

fn handle_of(text: &str) -> Handle {
    Handle::try_from(text.to_owned()).unwrap()
}

#[test]
fn a_record_never_holds_a_value() {
    // The fields of a record are these and no more: none of them is of a type that can hold a
    // value, and a text with one more field is no record.
    let text = serde_json::to_value(one_record()).unwrap();
    let fields: BTreeSet<&str> = text
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        fields,
        BTreeSet::from([
            "backend", "delivery", "guard", "handle", "mark", "node", "rotated", "scope", "seen",
            "stored"
        ])
    );

    let mut with_value = text;
    with_value["value"] = Value::from("an invented value");
    let book = json!({ "version": Book::VERSION, "vault": first_id(), "records": [with_value] });
    assert_eq!(
        Book::from_text(&serde_json::to_vec(&book).unwrap(), &first_id()),
        Err(BookError::NotRead),
        "a record that carries a value is refused"
    );
}

#[test]
fn a_vault_id_is_32_hex_digits_and_each_is_new() {
    let keys = SeededKeys::new(29);
    let one = VaultId::made(&keys).unwrap();
    let two = VaultId::made(&keys).unwrap();
    assert_ne!(one, two);
    assert_eq!(VaultId::try_from(one.as_str().to_owned()), Ok(one.clone()));
    assert_eq!(VaultId::try_from(one.as_str().to_uppercase()), Err(NotAnId));
    assert_eq!(
        VaultId::try_from(one.as_str()[1..].to_owned()),
        Err(NotAnId)
    );
}

#[test]
fn a_mark_is_16_hex_digits_and_each_is_new() {
    let keys = SeededKeys::new(4);
    let one = Mark::made(&keys).unwrap();
    let two = Mark::made(&keys).unwrap();
    assert_ne!(one, two);
    assert_eq!(Mark::try_from(one.as_str().to_owned()), Ok(one.clone()));
    assert!(Mark::try_from("0123456789abcdef".to_owned()).is_ok());
    for refused in [
        "0123456789ABCDEF",
        "0123456789abcde",
        "0123456789abcdef0",
        "0123456789abcdeg",
    ] {
        assert_eq!(
            Mark::try_from(refused.to_owned()),
            Err(NotAMark),
            "{refused}"
        );
    }
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn every_entry_name_lies_under_the_prefix_of_its_vault(
        vault in vault_id(),
        handle in handle(),
        mark in mark(),
    ) {
        let entry = EntryName::new(&vault, &handle, &mark);
        let under = format!("{}{}/", EntryName::PREFIX, vault.as_str());
        let account = format!("{}.{}", handle.as_str(), mark.as_str());
        prop_assert_eq!(entry.text(), format!("{under}{account}"));
        prop_assert_eq!(format!("{}/", entry.service()), under);
        prop_assert_eq!(entry.handle(), Some(&handle));
        prop_assert_eq!(entry.account(), account);
        prop_assert_eq!(entry.vault(), &vault);
    }

    #[test]
    fn two_vaults_never_share_an_entry_name(
        (one, two) in (vault_id(), vault_id()),
        (a, b) in (handle(), handle()),
        (m, n) in (mark(), mark()),
    ) {
        let (first, second) = (EntryName::new(&one, &a, &m), EntryName::new(&two, &b, &n));
        if one != two {
            prop_assert_ne!(first.text(), second.text());
            prop_assert_ne!(first.service(), second.service());
        }
        if (&a, &m) != (&b, &n) {
            let beside = EntryName::new(&one, &b, &n);
            prop_assert_ne!(first.text(), beside.text());
            prop_assert_ne!(first.account(), beside.account());
        }
    }

    #[test]
    fn the_file_of_a_handle_lies_under_the_folder_of_the_files(
        vault in vault_id(),
        (a, b) in (handle(), handle()),
        (m, n) in (mark(), mark()),
    ) {
        let files = Path::new("home").join("vault").join("files");
        let entry = EntryName::new(&vault, &a, &m);
        let other = EntryName::new(&vault, &b, &n);
        let last = a.as_str().trim_start_matches("vault:").rsplit('/').next().unwrap();
        for (file, ending) in [
            (entry.file(&files), "bound.age"),
            (entry.file_before(&files).unwrap(), "age"),
        ] {
            let rest = file.strip_prefix(&files).unwrap();
            prop_assert!(rest.components().all(|part| matches!(part, Component::Normal(_))));
            prop_assert_eq!(rest.components().count(), a.as_str().split('/').count());
            let name = format!("{last}.{}.{ending}", m.as_str());
            prop_assert_eq!(file.file_name().and_then(|name| name.to_str()), Some(name.as_str()));
            if (&a, &m) != (&b, &n) {
                prop_assert_ne!(&file, &other.file(&files));
                prop_assert_ne!(&file, &other.file_before(&files).unwrap());
            }
        }
        prop_assert_ne!(entry.file(&files), entry.file_before(&files).unwrap());
    }

    #[test]
    fn no_handle_names_the_entry_of_a_key(
        vault in vault_id(),
        handle in handle(),
        mark in mark(),
        id in key_id(),
    ) {
        let files = Path::new("home").join("vault").join("files");
        let value = EntryName::new(&vault, &handle, &mark);
        prop_assert_eq!(value.key_id(), None);
        prop_assert!(!value.keeps_the_file_key());
        let keys = [
            EntryName::matcher(&vault, id),
            EntryName::matcher_without_id(&vault),
            EntryName::file_key(&vault, id),
            EntryName::file_key_without_id(&vault),
        ];
        for key in &keys {
            prop_assert_ne!(key.text(), value.text());
            prop_assert_ne!(key.account(), value.account());
            prop_assert_ne!(key.file(&files), value.file(&files));
            prop_assert_ne!(key, &value);
            prop_assert_eq!(key.service(), value.service());
            prop_assert_eq!(key.handle(), None);
        }
        for (at, key) in keys.iter().enumerate() {
            for other in &keys[at + 1..] {
                prop_assert_ne!(key.text(), other.text());
                prop_assert_ne!(key.file(&files), other.file(&files));
            }
        }
        prop_assert_eq!(keys[0].key_id(), Some(id));
        prop_assert_eq!(keys[2].key_id(), Some(id));
        prop_assert_eq!(keys[1].key_id(), None);
        prop_assert_eq!(
            keys.iter().map(EntryName::keeps_the_file_key).collect::<Vec<_>>(),
            [false, false, true, true]
        );
    }

    #[test]
    fn a_key_id_reads_what_it_wrote(id in key_id(), other in "[0-9a-f]{0,40}") {
        prop_assert_eq!(KeyId::from_text(&id.to_string()), Some(id));
        prop_assert_eq!(id.to_string().len(), 2 * KeyId::BYTES);
        prop_assert_eq!(KeyId::of_bytes(id.bytes()), id);
        if other.len() != 2 * KeyId::BYTES {
            prop_assert_eq!(KeyId::from_text(&other), None);
        }
        prop_assert_eq!(KeyId::from_text(&id.to_string().to_uppercase()).is_some(), id.to_string() == id.to_string().to_uppercase());
    }

    #[test]
    fn the_book_reads_what_it_wrote(vault in vault_id(), book in book()) {
        let text = book.to_text(&vault);
        prop_assert_eq!(Book::from_text(&text, &vault), Ok(book));
    }
}

#[test]
fn a_book_keeps_one_record_for_each_handle_in_order() {
    let mut book = Book::default();
    let later = Record {
        handle: handle_of("vault:zeta"),
        ..one_record()
    };
    let first = Record {
        handle: handle_of("vault:alpha"),
        ..one_record()
    };
    book.put(later.clone());
    book.put(first.clone());
    let changed = Record {
        seen: !first.seen,
        ..first.clone()
    };
    book.put(changed.clone());
    assert_eq!(book.records(), [changed.clone(), later.clone()]);
    assert_eq!(book.get(&later.handle), Some(&later));
    assert_eq!(book.take(&changed.handle), Some(changed));
    assert_eq!(book.records(), [later]);
}

#[test]
fn a_book_of_a_newer_build_or_of_another_vault_is_refused_and_kept() {
    let mut book = Book::default();
    book.put(one_record());
    let text = book.to_text(&first_id());

    let mut newer: Value = serde_json::from_slice(&text).unwrap();
    newer["version"] = Value::from(Book::VERSION + 1);
    newer["a_field_of_later"] = Value::from(true);
    let newer = serde_json::to_vec(&newer).unwrap();
    let kept = newer.clone();
    assert_eq!(Book::from_text(&newer, &first_id()), Err(BookError::Newer));
    assert_eq!(newer, kept, "reading refuses and changes nothing");

    let other = VaultId::of_bytes([8; VaultId::BYTES]);
    assert_eq!(Book::from_text(&text, &other), Err(BookError::OtherVault));

    let mut older: Value = serde_json::from_slice(&text).unwrap();
    older["version"] = Value::from(0);
    let older = serde_json::to_vec(&older).unwrap();
    assert_eq!(
        Book::from_text(&older, &first_id()),
        Err(BookError::NotRead)
    );
    assert_eq!(
        Book::from_text(b"no book", &first_id()),
        Err(BookError::NotRead)
    );
}

#[test]
fn a_book_that_names_a_handle_twice_is_refused() {
    let record = serde_json::to_value(one_record()).unwrap();
    let twice = json!({
        "version": Book::VERSION,
        "vault": first_id(),
        "records": [record.clone(), record],
    });
    assert_eq!(
        Book::from_text(&serde_json::to_vec(&twice).unwrap(), &first_id()),
        Err(BookError::Twice)
    );
}

#[test]
fn a_record_whose_scope_breaks_its_rules_is_refused() {
    let mut record = serde_json::to_value(one_record()).unwrap();
    let node = serde_json::to_value(one_record().node).unwrap();
    record["scope"]["nodes"] = json!({ "kind": "only", "only": [node.clone(), node] });
    let book = json!({ "version": Book::VERSION, "vault": first_id(), "records": [record] });
    assert_eq!(
        Book::from_text(&serde_json::to_vec(&book).unwrap(), &first_id()),
        Err(BookError::NotRead)
    );
}
