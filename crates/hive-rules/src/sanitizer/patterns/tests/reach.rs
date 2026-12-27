//! How far a pattern reads, and from which byte on it is asked again behind a row that it read. Neither
//! changes which secrets a short text holds: the first says how much of a text is searched at once, and the
//! second how often a row is read. So both are held here by their numbers.

use super::*;

/// What a pattern of this kind looks for behind `begins`.
fn sought(begins: &str, how: How) -> Sought {
    Sought::new(begins.as_bytes().to_vec(), of_hive("a-name"), how)
}

fn form(text: &str) -> Form {
    text.parse().unwrap_or_else(|why| panic!("{text}: {why:?}"))
}

fn shipped(text: &str) -> How {
    How::Shipped {
        form: form(text),
        keeps: 4,
        beside: Beside::of("a-name", text),
    }
}

#[test]
fn a_pattern_says_how_far_it_reads() {
    const FORM: &str = "itk_[a-z]{8,20}";
    for (begins, how, reads) in [
        // Its longest text, and the byte behind it.
        ("itk_", How::Added(form(FORM)), 25),
        // Its longest text, and what is read beside it.
        ("itk_", shipped(FORM), 536),
        ("-----BEGIN ", How::Key, 65_536),
        // Three parts, the points between them, and the byte behind the last.
        ("eyJ", How::Token, 12_291),
        ("://", How::Address, 776),
        ("password=", How::Setting, 780),
        ("aws_secret_access_key", How::AwsSecret, 85),
    ] {
        let one = sought(begins, how);
        assert_eq!(one.longest(), reads, "{one:?}");
    }
    // The one of a header reads its beginning and 400 signs, and up to 40 bytes before them for its name, which
    // what it says leaves out. So it is held between the two.
    let basic = sought("Basic ", How::Basic).longest();
    assert!((406..=446).contains(&basic), "{basic}");
    let longest = format!("itk_{}", "abcd".repeat(5));
    let found = sought("itk_", How::Added(form(FORM))).at(longest.as_bytes(), 0);
    assert_eq!(found.0, Some(0..24));
}

/// The place in the list of beginnings at which a text is looked up.
#[test]
fn the_first_two_bytes_of_a_text_are_one_number() {
    assert_eq!(pair(b"ab"), 0x6162);
    assert_eq!(pair(b"\x01\xffz"), 0x01ff);
}

/// A row of so many signs, each of them another one up to the 36th.
fn row(signs: u32) -> String {
    (0..signs)
        .filter_map(|nth| char::from_digit(nth % 36, 36))
        .collect()
}

#[test]
fn a_row_is_asked_again_where_a_beginning_can_find_more() {
    const FORM: &str = "itk_[a-z0-9_]{8,20}";
    // The text begins with a row of `before` signs, and behind each beginning stands a row of so many signs.
    let next = |how: How, before: u32, rows: &[u32]| {
        let mut text = row(before);
        let at = text.len();
        for signs in rows {
            text = format!("{text}itk_{}", row(*signs));
        }
        let (found, next) = sought("itk_", how).at(text.as_bytes(), at);
        (found.map(|found| found.len()), next)
    };
    let added = || How::Added(form(FORM));
    // Found to its end at the byte 16: the next beginning that finds more ends behind it.
    assert_eq!(next(added(), 0, &[12]), (Some(16), 13));
    // Too short from here, so too short from each beginning within it.
    assert_eq!(next(added(), 0, &[0, 2]), (None, 7));
    // Long enough and no secret, since it begins within a word: the next beginning can be one.
    assert_eq!(next(shipped(FORM), 1, &[0, 12]), (None, 5));
    // Longer than its bound: the last beginning within what was found from which the row is long enough.
    assert_eq!(next(added(), 0, &[6, 6, 6]), (Some(24), 10));
    assert_eq!(next(added(), 0, &[6, 6, 8]), (Some(24), 20));
}

/// Two secrets of one pattern that stand side by side are two, and one that goes on over the next is one.
#[test]
fn only_hits_of_one_pattern_that_overlap_are_one() {
    let hits = |form: &str, text: &str| -> Vec<(usize, usize)> {
        let hits = with([form.to_owned()]).find(text.as_bytes());
        hits.into_iter().map(|hit| (hit.start, hit.end)).collect()
    };
    assert_eq!(
        hits("itk_[0-9]{8}", "itk_12345678itk_12345678"),
        [(0, 12), (12, 24)]
    );
    assert_eq!(
        hits("itk_[a-z0-9_]{12}", "itk_1234itk_123456789012"),
        [(0, 24)]
    );
}
