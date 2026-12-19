use super::scratch::Scratch;
use super::*;

#[test]
fn a_second_writer_is_refused_busy() {
    let scratch = Scratch::new("busy");
    let folder = scratch.folder();
    PlainFiles.folder(folder.root()).unwrap();

    let first = folder.lock().unwrap();
    assert!(matches!(folder.lock(), Err(LockError::Busy)));
    drop(first);
    let again = folder.lock();
    assert!(again.is_ok(), "the lock is let go at the drop: {again:?}");
}

/// The cause of the failures of the vault's tests under Linux: the lock belongs to the open file,
/// and a copy of its handle shares it, as a child that another test starts holds one until it runs
/// its program. The drop lets the lock go by name, so the next writer takes it at once while the
/// copy lives, and the lock it takes still keeps a third out, on every system.
#[test]
fn a_lock_let_go_is_free_while_a_copy_of_its_file_lives() {
    let scratch = Scratch::new("copy");
    let folder = scratch.folder();
    PlainFiles.folder(folder.root()).unwrap();

    let first = folder.lock().unwrap();
    let copy = first.file.try_clone().unwrap();
    drop(first);
    let again = folder.lock();
    assert!(
        again.is_ok(),
        "a copy of the file of a lock let go holds no lock: {again:?}"
    );
    assert!(matches!(folder.lock(), Err(LockError::Busy)));
    drop((again, copy));
}

#[test]
fn a_lock_without_its_folder_fails_and_is_not_busy() {
    let scratch = Scratch::new("no-folder");
    assert!(matches!(scratch.folder().lock(), Err(LockError::Failed(_))));
}

#[test]
fn a_file_is_written_whole_and_moved_onto_its_place() {
    let scratch = Scratch::new("write");
    let files = PlainFiles;
    let place = scratch.path().join("deep").join("book.json");
    files.folder(place.parent().unwrap()).unwrap();
    files.write(&place, b"first").unwrap();
    files.write(&place, b"second").unwrap();
    assert_eq!(files.read(&place).unwrap(), b"second");
    assert_eq!(
        files.list(place.parent().unwrap()).unwrap(),
        std::slice::from_ref(&place),
        "nothing is left beside it"
    );
    files.remove(&place).unwrap();
    files.remove(&place).unwrap();
    assert_eq!(
        files.read(&place).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    assert!(
        files
            .list(&scratch.path().join("missing"))
            .unwrap()
            .is_empty()
    );
}

#[cfg(unix)]
#[test]
fn a_file_is_its_owners_alone_and_one_that_others_may_read_is_refused() {
    use std::os::unix::fs::PermissionsExt as _;
    let scratch = Scratch::new("modes");
    let files = PlainFiles;
    let folder = scratch.path().join("own");
    files.folder(&folder).unwrap();
    let place = folder.join("key.txt");
    files.write(&place, b"invented").unwrap();
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&folder), 0o700);
    assert_eq!(mode(&place), 0o600);
    for others in [0o640, 0o604, 0o620] {
        fs::set_permissions(&place, fs::Permissions::from_mode(others)).unwrap();
        let refused = files.read(&place).unwrap_err();
        assert_eq!(
            refused.kind(),
            io::ErrorKind::PermissionDenied,
            "mode {others:o}"
        );
    }
}

#[test]
fn seeded_keys_are_the_same_on_every_run_and_new_at_each_fill() {
    let fill = |keys: &SeededKeys| {
        let mut bytes = [0_u8; 20];
        keys.fill(&mut bytes).unwrap();
        bytes
    };
    let (one, two) = (SeededKeys::new(1), SeededKeys::new(1));
    let first = fill(&one);
    assert_eq!(first, fill(&two));
    assert_ne!(first, fill(&one));
    assert_ne!(first, fill(&SeededKeys::new(2)));
    assert_ne!(first, [0; 20]);
    assert_eq!(format!("{one:?}"), "SeededKeys(..)");
}

#[test]
fn each_write_takes_a_name_beside_its_place_that_no_other_write_takes() {
    let place = Path::new("vault").join("key.txt");
    let (one, two) = (beside(&place), beside(&place));
    assert_ne!(one, two);
    for name in [&one, &two] {
        assert_eq!(name.parent(), place.parent());
        assert_eq!(name.extension().and_then(|end| end.to_str()), Some("new"));
    }
}

#[test]
fn writers_of_one_file_at_once_each_write_it_whole() {
    let scratch = Scratch::new("writers");
    let place = scratch.path().join("book.json");
    let texts: Vec<Vec<u8>> = (0..8_u8).map(|at| vec![b'a' + at; 300]).collect();
    std::thread::scope(|threads| {
        for text in &texts {
            let place = &place;
            threads.spawn(move || {
                for _ in 0..20 {
                    PlainFiles.write(place, text).unwrap();
                }
            });
        }
    });
    assert!(texts.contains(&PlainFiles.read(&place).unwrap()));
    assert_eq!(
        PlainFiles.list(scratch.path()).unwrap(),
        std::slice::from_ref(&place),
        "nothing is left beside it"
    );
}

#[test]
fn a_file_is_created_only_where_none_is() {
    let scratch = Scratch::new("create");
    let place = scratch.path().join("key.txt");
    PlainFiles.create(&place, b"first").unwrap();
    assert_eq!(
        PlainFiles.create(&place, b"second").unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(PlainFiles.read(&place).unwrap(), b"first");
    assert_eq!(
        PlainFiles.list(scratch.path()).unwrap(),
        std::slice::from_ref(&place),
        "nothing is left beside it"
    );
}

#[cfg(unix)]
#[test]
fn a_file_that_another_user_owns_is_refused() {
    assert_eq!(refused(0o100_600, 1000, 1000), None);
    assert_eq!(
        refused(0o100_600, 0, 1000),
        Some("another user owns a file of the vault")
    );
    assert_eq!(
        refused(0o100_640, 1000, 1000),
        Some("another user may read or change a file of the vault")
    );
    let scratch = Scratch::new("owner");
    let place = scratch.path().join("key.txt");
    PlainFiles.write(&place, b"invented").unwrap();
    assert_eq!(PlainFiles.read(&place).unwrap(), b"invented");
    // The file is 0600 and this user's, so it is refused to another user for its owner alone.
    let other = read_as(&place, user().wrapping_add(1)).unwrap_err();
    assert_eq!(other.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(other.to_string(), "another user owns a file of the vault");
}
