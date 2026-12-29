//! A store that gives a wrong answer, at each of its calls in turn, and what is left in it once the
//! vault said that it is gone ([`Vault::unmake`]): no entry, or one that an error named to the
//! person. The one answer that a vault takes at its word is a removal that is done, which each
//! store holds itself to ([`Backend::remove`]).

use super::*;

/// A wrong answer of a store.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Wrong {
    /// A read says that an entry is missing which the store holds.
    ReadMissing,
    /// A write says that it failed, and wrote.
    WroteAndFailed,
    /// A removal fails, and the entry stays.
    RemoveFailed,
}

/// A store over `kept` that gives each answer of `wrong` at the call of its number, where that is a
/// call that can give it.
struct Errs {
    kept: Arc<Kept>,
    calls: Arc<AtomicUsize>,
    wrong: Vec<(usize, Wrong)>,
}

impl Errs {
    /// Whether this call, which can give the answer `wrong`, gives it.
    fn now(&self, wrong: Wrong) -> bool {
        let call = self.calls.fetch_add(1, Ordering::SeqCst);
        self.wrong.contains(&(call, wrong))
    }
}

impl Backend for Errs {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        let failed = self.now(Wrong::WroteAndFailed);
        Shared(Arc::clone(&self.kept)).put(entry, value)?;
        if failed {
            return Err(BackendError::Failed("the answer was lost".to_owned()));
        }
        Ok(())
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        if self.now(Wrong::ReadMissing) {
            return Err(BackendError::Missing);
        }
        Shared(Arc::clone(&self.kept)).get(entry)
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        if self.now(Wrong::RemoveFailed) {
            return Err(BackendError::Failed("the entry stays".to_owned()));
        }
        Shared(Arc::clone(&self.kept)).remove(entry)
    }
}

/// A step of a person at a vault.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// An add that the daemon takes.
    Add,
    /// An add of a value too short to be guarded, which makes no key of the matcher.
    AddShort,
    /// An add that the daemon refuses, which is taken back.
    Refused,
    /// A check.
    Check,
    /// The matcher of the daemon.
    Matcher,
    /// A rotation that the daemon takes.
    Rotate,
    /// A removal that the daemon takes, which leaves the prints ([`Vault::finish`]).
    Remove,
    /// A removal that takes the prints as well ([`Vault::done`]).
    RemoveDone,
}

/// What a person does at a vault before it goes, each flow ending with no record in the book.
const FLOWS: [&[Step]; 9] = [
    &[Step::Add, Step::Matcher, Step::RemoveDone],
    &[Step::Refused],
    &[Step::Check, Step::Refused],
    &[Step::Refused, Step::Refused],
    &[Step::AddShort, Step::Check, Step::Rotate, Step::Remove],
    &[Step::Add, Step::Check, Step::Remove],
    &[Step::Add, Step::Rotate, Step::Matcher, Step::Remove],
    &[Step::Add, Step::RemoveDone, Step::Add, Step::Remove],
    &[
        Step::Check,
        Step::Check,
        Step::Add,
        Step::Remove,
        Step::Check,
    ],
];

/// The entries that no error named, after the steps of `flow` and the end of the vault over a
/// store that answers `wrong`, or none where the vault did not say that it is gone; and how many
/// calls there were. A step that fails is no end: the person goes on with the next.
fn left(flow: &[Step], wrong: &[(usize, Wrong)]) -> (Option<Vec<String>>, usize) {
    let scratch = Scratch::new("left");
    let kept = Arc::new(Kept::default());
    let calls = Arc::new(AtomicUsize::new(0));
    let vault = opened(
        scratch.folder().root(),
        Box::new(Errs {
            kept: Arc::clone(&kept),
            calls: Arc::clone(&calls),
            wrong: wrong.to_vec(),
        }),
        Arc::new(PlainFiles),
        5,
    );
    let canary = Canary::new(SEED, 2);
    let value = |n: usize| Secret::new(canary.values()[n].clone());
    let one = handle("acme/one");
    let mut said = String::new();
    let add = |delivery| Add {
        handle: one.clone(),
        backend: None,
        delivery: Some(delivery),
        scope: everything(),
    };
    for step in flow {
        let answer = match step {
            Step::Add => vault.add(add(Delivery::Environment), value(0)).map(drop),
            Step::AddShort => vault
                .add(add(Delivery::Brokered), Secret::new(b"short".to_vec()))
                .map(drop),
            Step::Refused => vault
                .add(add(Delivery::Environment), value(0))
                .and_then(|added| vault.undo(added.into())),
            Step::Check => vault.check().map(drop),
            Step::Matcher => vault.matcher().map(drop),
            Step::Rotate => vault
                .rotate(&one, value(1))
                .and_then(|change| vault.finish(change)),
            Step::Remove => vault.remove(&one).and_then(|change| vault.finish(change)),
            Step::RemoveDone => vault.remove(&one).and_then(|change| vault.done(change)),
        };
        if let Err(error) = answer {
            said.push_str(&format!("{error:?}\n"));
        }
    }
    let gone = vault.unmake() == Ok(true);
    let entries: Vec<String> = kept.entries.lock().unwrap().keys().cloned().collect();
    let unnamed = entries
        .into_iter()
        .filter(|name| !said.contains(name.as_str()))
        .collect();
    (gone.then_some(unnamed), calls.load(Ordering::SeqCst))
}

/// Every flow with each wrong answer at each call.
#[test]
fn no_wrong_answer_of_a_store_leaves_an_entry_that_nothing_named() {
    for flow in FLOWS {
        for wrong in [
            Wrong::ReadMissing,
            Wrong::WroteAndFailed,
            Wrong::RemoveFailed,
        ] {
            let mut at = 0;
            loop {
                let (unnamed, calls) = left(flow, &[(at, wrong)]);
                assert_eq!(
                    unnamed.unwrap_or_default(),
                    Vec::<String>::new(),
                    "{flow:?} with {wrong:?} at call {at} of {calls}: Vault::unmake"
                );
                at += 1;
                if at >= calls {
                    break;
                }
            }
        }
    }
}

/// A read that says wrongly that the recorded key of the matcher is missing makes the vault take
/// another, and the entry of the first is removed. Where the store does not remove it, the
/// command names it, and an add and a rotation are taken back.
#[test]
fn a_key_of_the_matcher_that_another_replaced_is_removed_or_named() {
    for flow in [
        &[Step::Check, Step::Add, Step::Remove][..],
        &[Step::AddShort, Step::Check, Step::Rotate, Step::Remove],
        &[Step::Add, Step::Check, Step::Remove],
    ] {
        let (_, calls) = left(flow, &[]);
        for missing in 0..calls {
            // The call after the wrong read is of a longer run, as a key is made in it.
            for failed in missing + 1..calls + 4 {
                let wrong = [(missing, Wrong::ReadMissing), (failed, Wrong::RemoveFailed)];
                let (unnamed, _) = left(flow, &wrong);
                assert_eq!(
                    unnamed.unwrap_or_default(),
                    Vec::<String>::new(),
                    "{flow:?} with {wrong:?}: Vault::add, Vault::rotate, Vault::check"
                );
            }
        }
    }
}

/// A vault whose key of the matcher is in a store of the system that does not answer now stays,
/// and says why; once the store answers it goes, with the key.
#[test]
fn a_vault_whose_key_is_in_a_store_that_does_not_answer_is_not_said_to_be_gone() {
    for why in [
        BackendError::Unavailable("no bus".to_owned()),
        BackendError::NoStore("vault.toml says so".to_owned()),
    ] {
        let kit = kit("left-away");
        kit.vault.check().unwrap();
        assert_eq!(matcher_keys(&kit.kept).len(), 1);
        let root = kit.scratch.folder().root().to_path_buf();
        let away = opened_over(&root, Err(why.clone()), Arc::new(PlainFiles), 6);
        assert_eq!(away.unmake(), Err(VaultError::Backend(why)));
        assert!(root.exists(), "the vault stays: Vault::unmake");
        assert_eq!(kit.vault.unmake(), Ok(true));
        assert!(matcher_keys(&kit.kept).is_empty());
    }
}

/// A vault on a node with no store of the system keeps the key of the matcher in the encrypted
/// file, and goes whole.
#[test]
fn a_vault_with_no_store_of_the_system_goes_with_its_folder() {
    let scratch = Scratch::new("left-file");
    let root = scratch.folder().root().to_path_buf();
    let why = BackendError::Unavailable("no bus".to_owned());
    let vault = opened_over(&root, Err(why), Arc::new(PlainFiles), 6);
    vault.check().unwrap();
    assert_eq!(vault.unmake(), Ok(true));
    assert!(!root.exists());
}

/// The entry without an id, in which a build before the ids kept the key of the matcher, leaves the
/// store with the vault.
#[test]
fn a_key_of_the_matcher_made_before_the_ids_goes_with_its_vault() {
    let kit = kit("left-before-ids");
    kit.vault.check().unwrap();
    let name = matcher_keys(&kit.kept).remove(0);
    let before = EntryName::matcher_without_id(kit.vault.id()).text();
    {
        let mut entries = kit.kept.entries.lock().unwrap();
        let moved = entries.remove(&name).unwrap();
        entries.insert(before, moved);
    }
    assert_eq!(kit.vault.unmake(), Ok(true));
    assert!(kit.kept.entries.lock().unwrap().is_empty());
}
