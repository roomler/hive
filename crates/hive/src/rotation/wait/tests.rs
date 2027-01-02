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

/// A rotation that was let go stays kept until the person has the item, also for the next daemon, and nothing is waited for
/// any more. Where the daemon was killed before the wait went, the wait counts no more.
#[test]
fn what_was_let_go_is_kept_until_the_person_is_told() {
    let home = Home::new("rotation-over").expect("a folder");
    let folder = home.folder().join(FOLDER);
    let starts = || {
        let says = |line: String| panic!("a file does not read: {line}");
        Waits::kept_in(folder.clone(), &says).expect("the folder reads")
    };
    let question = |nth: u8| {
        let id = format!("11111111-1111-4111-8111-{nth:012}");
        ExternalId::from_reported(&id).expect("an id")
    };
    let wait = |nth| Waiting {
        plan: one_plan(),
        wanted: For::Person,
        question: question(nth),
        asked: Timestamp::MIN,
    };
    let told = |nth| NotRotated {
        session: one_plan().session,
        run: one_plan().run,
        agent: one_plan().agent,
        question: question(nth),
        words: Some("Count the apples.".to_owned()),
        why: "the vault is closed".to_owned(),
        kept: kept_of(one_plan().session, &question(nth)),
    };
    let waits = starts();
    assert!(waits.keep(wait(1)).expect("the disk takes it"));
    let file = folder.join(name_of(one_plan().session));
    let kept = fs::read(&file).expect("the file of the wait");
    waits.lets_go(told(1)).expect("the disk takes it");
    assert!(waits.all().is_empty() && !file.exists());
    assert_eq!(waits.over(), [told(1)]);

    // The next daemon finds both, and the wait is no more than what is left of it.
    fs::write(&file, kept).expect("a file");
    let waits = starts();
    assert!(waits.all().is_empty() && !file.exists());
    // A second rotation of the session takes the place of no word of the first.
    assert!(waits.keep(wait(2)).expect("the disk takes it"));
    let waits = starts();
    assert_eq!(waits.all(), [wait(2)], "it is another rotation");
    waits.lets_go(told(2)).expect("the disk takes it");
    assert_eq!(waits.over().len(), 2);
    waits.is_told(&told(1), GivenBack::Whole);
    assert_eq!(waits.over(), [told(2)]);
    assert_eq!(starts().over(), [told(2)]);
    assert!(!home.folder().join(&told(1).kept).exists());

    // The words that no item may hold stay in the file that the item names, and no daemon tells of them again.
    waits.is_told(&told(2), GivenBack::NoWords);
    assert!(waits.over().is_empty() && starts().over().is_empty());
    let kept = fs::read(home.folder().join(&told(2).kept)).expect("the file stays");
    let kept: NotRotated = serde_json::from_slice(&kept).expect("it reads");
    assert_eq!(kept, told(2));
    waits.lets_go(told(3)).expect("the disk takes it");
    waits.is_told(&told(3), GivenBack::Whole);
    assert!(starts().over().is_empty());
    let left = fs::read_dir(&folder).expect("the folder").count();
    assert_eq!(left, 1, "the file that an item names");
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
