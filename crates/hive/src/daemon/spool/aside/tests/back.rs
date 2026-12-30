//! What an earlier build set aside for a bit of the flags that it did not know, and what goes back into
//! the spool of it.

use super::super::super::{
    ENDING, KNOWN_FLAGS, NO_FLAGS, Named, Note, PROCESS, REFUSED, drain, framed, noted,
};
use super::super::{Back, put_back, set};
use super::*;

/// The frame of a hook with the body `body` that names no process of its harness, a field that the first
/// builds did not know.
fn frame(n: u8, body: &str) -> Vec<u8> {
    let note = Note {
        process: Some(Named::None),
        ..Note::default()
    };
    noted(&stamp(n), &note, body.as_bytes()).expect("a frame")
}

/// The name under which a hook lies aside.
fn name(n: u8) -> String {
    format!("{}.{ENDING}", stamp(n).text())
}

fn back(hooks: u64, left: u64) -> Back {
    Back { hooks, left }
}

/// A frame that an earlier build set aside goes back into the spool and is handed as the harness gave it, once: as
/// that build kept it, or searched where nothing was found in it, and also where it lies there for longer than a
/// week. One in which a value was masked stays, and so does all that lies there for another reason: a frame with
/// a bit that this build does not know either, one whose field does not read, one that the first builds read, torn
/// bytes, two frames, and a file that is no frame. A hook that went back and is refused is searched as any other.
/// It lies under another ending then, does not go back again, and goes after a week.
#[test]
fn a_frame_that_an_earlier_build_set_aside_goes_back_once() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let spool = Spool::new("back-once");
    let put = || put_back(spool.home.folder(), &BOUND).expect("the folder lists");
    assert_eq!(put(), back(0, 0), "nothing lies there");
    spool.lay(&name(1), &frame(1, VALUE), KEPT_DAYS + 1);
    let clean = frame(2, "no value");
    by(&sanitizer, NOW, |asides| {
        for (n, frame) in [(2, &clean), (3, &frame(3, VALUE))] {
            let aside = set(&spool.folder, &name(n), frame, asides);
            aside.expect("it is written").expect("it is searched");
        }
    });
    let masked = |n: u8, ending: &str| format!("{MASKED}{}.{ending}", stamp(n).text());
    let bytes = |name: &str| fs::read(spool.folder.join(UNREAD).join(name)).expect("it lies aside");
    assert_eq!(bytes(&masked(2, ENDING)), clean, "nothing was found in it");
    let found = bytes(&masked(3, ENDING));
    assert!(holds(&found, HANDLE) && !holds(&found, VALUE));

    let unknown = (0..8).map(|bit| 1_u8 << bit);
    let later = unknown.into_iter().find(|bit| KNOWN_FLAGS & bit == 0);
    let later = later.expect("a bit that this build does not know");
    let stays = [
        framed(&stamp(4), later, b"later").expect("a frame"),
        framed(&stamp(5), PROCESS, b"\x0141{}").expect("a frame"),
        framed(&stamp(6), NO_FLAGS, b"first").expect("a frame"),
        frame(7, "cut")[1..].to_vec(),
        [frame(8, "one"), frame(9, "two")].concat(),
        b"no frame".to_vec(),
    ];
    for (n, bytes) in (4..).zip(&stays) {
        spool.lay(&format!("{MASKED}{}", name(n)), bytes, 1);
    }

    assert_eq!(put(), back(2, 0));
    assert_eq!(put(), back(0, 0), "they went");
    assert_eq!(spool.segments().len(), 2);
    let mut handed = Vec::new();
    let drained = by(&sanitizer, NOW, |asides| {
        let take = |hook: &Spooled, body: &[u8]| {
            handed.push((hook.stamp, hook.note.process, body.to_vec()));
            let why = io::Error::from(io::ErrorKind::InvalidData);
            (Taking::<()>::Now(Err(why)), ())
        };
        drain_batched(
            spool.home.folder(),
            4,
            asides,
            take,
            |(), ()| Ok(()),
            |_, _| {},
        )
    })
    .expect("the pass drains");
    let named = Some(Named::None);
    let expected = [
        (stamp(1), named, VALUE.as_bytes().to_vec()),
        (stamp(2), named, b"no value".to_vec()),
    ];
    assert_eq!(handed, expected);
    assert_eq!((drained.unread, drained.gone), (2, Gone::default()));
    assert!(holds(&bytes(&masked(1, REFUSED)), HANDLE));
    assert!(spool.aside().iter().all(|(_, bytes)| !holds(bytes, VALUE)));
    assert_eq!(bytes(&masked(2, REFUSED)), clean);
    assert_eq!(bytes(&masked(3, ENDING)), found);
    assert_eq!(spool.names().len(), 3 + stays.len());
    assert_eq!(put(), back(0, 0), "one that is refused does not go back");
    let long = NOW + (KEPT_DAYS + 1) * DAY;
    by(&sanitizer, long, |asides| spool.pass(asides));
    assert_eq!(spool.names(), Vec::<String>::new());
}

/// What goes back is held to the bound of the spool. What has no room lies there still, and goes back once a pass
/// took the others.
#[test]
fn what_goes_back_is_held_to_the_bound_of_the_spool() {
    let spool = Spool::new("back-bound");
    spool.keep(1, "waits");
    let waits = bytes_of(&spool.folder).expect("the folder lists");
    let size = frame(2, "goes back").len() as u64;
    for n in 2..=4 {
        spool.lay(&name(n), &frame(n, "goes back"), 1);
    }
    let bound = Bound {
        bytes: waits + 2 * size,
    };
    let put = || put_back(spool.home.folder(), &bound).expect("the folder lists");
    assert_eq!(put(), back(2, 1));
    assert_eq!(bytes_of(&spool.folder).expect("it lists"), bound.bytes);
    assert_eq!(put(), back(0, 1));
    let mut taken = 0;
    for hooks in [3, 1] {
        drain(spool.home.folder(), |_, _| {
            taken += 1;
            Ok(())
        })
        .expect("the pass drains");
        assert_eq!(std::mem::take(&mut taken), hooks);
        assert_eq!(put(), back(hooks / 3, 0));
    }
}

/// A frame that another program holds stays where it is, with no copy of it in the spool, and goes back once it is
/// free.
#[test]
fn a_frame_that_another_program_holds_goes_back_later() {
    let spool = Spool::new("back-held");
    for n in [1, 2] {
        spool.lay(&name(n), &frame(n, "goes back"), 1);
    }
    let put = || put_back(spool.home.folder(), &BOUND).expect("the folder lists");
    HELD.set(Some(name(1)));
    assert_eq!(put(), back(1, 1));
    assert_eq!(put(), back(0, 1));
    assert_eq!(spool.names(), [name(1)]);
    assert_eq!(spool.segments().len(), 1);
    HELD.set(None);
    assert_eq!(put(), back(1, 0));
    assert_eq!(spool.names(), Vec::<String>::new());
}

/// Behind a link in the place of a folder of the spool nothing is moved.
#[test]
fn nothing_goes_back_from_behind_a_link() {
    let elsewhere = Home::new("back-elsewhere").expect("a folder of a person");
    let theirs = elsewhere.folder().join(name(1));
    write_own(&theirs, &frame(1, "theirs")).expect("a file of a person");
    let spool = Spool::new("back-link");
    link_to_folder(elsewhere.folder(), &spool.folder.join(UNREAD));
    assert_eq!(
        put_back(spool.home.folder(), &BOUND).expect("it lists"),
        back(0, 0)
    );
    let home = Home::new("back-link-spool").expect("a home of the test");
    let outer = elsewhere.folder().join("shop");
    let inner = outer.join(UNREAD);
    for made in [&outer, &inner] {
        make_own_folder(made).expect("a folder in it");
    }
    write_own(&inner.join(name(2)), &frame(2, "theirs")).expect("a file of a person");
    link_to_folder(elsewhere.folder(), &home.folder().join(SPOOL));
    assert_eq!(
        put_back(home.folder(), &BOUND).expect("it lists"),
        back(0, 0)
    );
    assert!(theirs.exists() && inner.join(name(2)).exists());
}
