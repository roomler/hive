use hive_testkit::runner::home::Home;

use super::super::shown::tests::one_plan;
use super::*;

/// What stands in the folder of the waits and is no wait is said and left there, without a word of it. What is left of a
/// write that a daemon was killed in goes, since it holds the words of the person for nobody.
#[test]
fn a_file_that_does_not_read_is_said_and_left() {
    let home = Home::new("rotation-unread").expect("a folder");
    let folder = home.folder().join(FOLDER);
    fs::create_dir_all(&folder).expect("a folder");
    fs::write(folder.join("one.json"), r#"{"words":"pick the apples"}"#).expect("a file");
    fs::write(folder.join("other.txt"), "apples").expect("a file");
    let cut = folder.join(format!("two{CUT}"));
    fs::write(&cut, r#"{"words":"pick the apples"}"#).expect("a file");
    let said = Mutex::new(Vec::new());
    let says = |line| said.lock().expect("one thread").push(line);
    let waits = Waits::kept_in(folder.clone(), &says).expect("the folder reads");
    assert!(waits.all().is_empty());
    let said = said.lock().expect("one thread").join("\n");
    assert!(
        said.contains("does not read") && !said.contains("apples"),
        "{said}"
    );
    assert!(folder.join("one.json").exists() && folder.join("other.txt").exists());
    assert!(!cut.exists(), "the words of the person stay for good");
}

/// The folder of the waits is for the user of the home alone, as each folder that the home makes.
#[cfg(unix)]
#[test]
fn nobody_else_lists_the_sessions_that_wait() {
    use std::os::unix::fs::PermissionsExt as _;

    let home = Home::new("rotation-folder").expect("a folder");
    let folder = home.folder().join(FOLDER);
    Waits::kept_in(folder.clone(), &|line| panic!("{line}")).expect("the folder is made");
    let rights = fs::metadata(&folder).expect("the folder").permissions();
    assert_eq!(rights.mode() & 0o777, 0o700);
}

/// A session has one wait. It stands until it is let go, also for a daemon that starts again, which knows that the one
/// before it asked.
#[test]
fn a_wait_stands_until_it_is_let_go_also_for_the_next_daemon() {
    let home = Home::new("rotation-waits").expect("a folder");
    let starts = || {
        let says = |line: String| panic!("a wait does not read: {line}");
        Waits::kept_in(home.folder().join(FOLDER), &says).expect("the folder reads")
    };
    let wait = Waiting {
        plan: one_plan(),
        wanted: For::Policy,
        question: ExternalId::from_reported("11111111-1111-4111-8111-111111111111").expect("an id"),
        asked: Timestamp::MIN,
    };
    let session = wait.plan.session;
    let waits = starts();
    assert!(waits.keep(wait.clone()).expect("the disk takes it"));
    let second = Waiting {
        wanted: For::Later,
        ..wait.clone()
    };
    assert!(!waits.keep(second).expect("nothing is written"));
    assert_eq!(waits.of(session).as_ref(), Some(&wait));
    assert!(!waits.is_of_before(session));

    let waits = starts();
    assert_eq!(waits.all(), core::slice::from_ref(&wait));
    assert!(waits.is_of_before(session));
    waits.forget(session);
    assert!(waits.all().is_empty() && !waits.is_of_before(session));
    assert!(waits.keep(wait).expect("the disk takes it"));
    assert!(!waits.is_of_before(session), "this daemon asked");
    waits.forget(session);
    assert!(starts().all().is_empty(), "the file is gone");
}
