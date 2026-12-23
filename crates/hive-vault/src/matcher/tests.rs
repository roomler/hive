//! The tests of the matcher. The streams in which a value is hidden are encoded whole by the
//! encoders below, which are the tests' own and share nothing with those of [`super::forms`], and a
//! naive search of every encoding is the reference of what the matcher must find.

use std::collections::BTreeSet;

use hive_core::handle::Handle;
use hive_core::strategy::config;
use proptest::prelude::*;
use sha2::{Digest as _, Sha256};

use zeroize::Zeroizing;

use super::forms::{self, Alphabet, Case, Form};
use super::keyed::{self, ANCHOR_BITS, MatchKey};
use super::known::{Known, Print, TooShort};
use super::{ANCHOR, Hit, MIN_LEN, Matcher, REACH, Span, watch, window};

/// The key of the tests: invented bytes.
fn key() -> MatchKey {
    MatchKey::from_bytes(*b"an invented key of the matcher!!")
}

/// The handle `vault:<name>`.
fn handle(name: &str) -> Handle {
    Handle::try_from(format!("vault:{name}")).unwrap()
}

/// The matcher of `values` under the key of the tests.
fn matcher(values: &[(&Handle, &[u8])]) -> Matcher {
    Matcher::of(key(), known(values))
}

/// The fingerprints of `values` under the key of the tests.
fn known(values: &[(&Handle, &[u8])]) -> Known {
    let mut known = Known::default();
    for (handle, value) in values {
        known.put(handle, Known::prints_of(&key(), handle, value).unwrap());
    }
    known
}

/// `parts` joined.
fn join(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

/// Every place at which `needle` starts in `haystack`.
fn places(haystack: &[u8], needle: &[u8]) -> Vec<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return Vec::new();
    }
    (0..=haystack.len() - needle.len())
        .filter(|&at| &haystack[at..at + needle.len()] == needle)
        .collect()
}

/// The tests' own encoders, written from the specifications and not from the matcher's.
mod reference {
    use std::fmt::Write as _;

    use super::{Alphabet, Case, Form};

    /// `bytes` in base64 with its padding, in the standard alphabet or in that for URLs (RFC 4648).
    pub fn base64(bytes: &[u8], for_urls: bool) -> Vec<u8> {
        let digits: &[u8] = if for_urls {
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
        } else {
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
        };
        let mut out = Vec::new();
        for group in bytes.chunks(3) {
            let word = (u32::from(group[0]) << 16)
                | (u32::from(*group.get(1).unwrap_or(&0)) << 8)
                | u32::from(*group.get(2).unwrap_or(&0));
            let characters = group.len() + 1;
            for n in 0..4 {
                if n < characters {
                    out.push(digits[((word >> (18 - 6 * n)) & 63) as usize]);
                } else {
                    out.push(b'=');
                }
            }
        }
        out
    }

    /// `bytes` URL-encoded (RFC 3986 with the unreserved set), with a space as `+` where `plus`.
    pub fn url(bytes: &[u8], upper: bool, plus: bool) -> Vec<u8> {
        let mut out = String::new();
        for &byte in bytes {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                out.push(char::from(byte));
            } else if byte == b' ' && plus {
                out.push('+');
            } else if upper {
                write!(out, "%{byte:02X}").unwrap();
            } else {
                write!(out, "%{byte:02x}").unwrap();
            }
        }
        out.into_bytes()
    }

    /// `bytes` in hexadecimal.
    pub fn hex(bytes: &[u8], upper: bool) -> Vec<u8> {
        let mut out = String::new();
        for &byte in bytes {
            if upper {
                write!(out, "{byte:02X}").unwrap();
            } else {
                write!(out, "{byte:02x}").unwrap();
            }
        }
        out.into_bytes()
    }

    /// The characters of base64 that `value` decides where it starts `offset` bytes into a group
    /// of three: the stream is encoded twice, once with zero bytes around the value and once with
    /// bytes of all ones, and the characters that the two agree on, first after the start, are
    /// those that no byte around the value takes part in. A character that shares a bit with the
    /// bytes around differs between the two, since those bits do.
    pub fn base64_decided(value: &[u8], offset: usize, for_urls: bool) -> Vec<u8> {
        let (zeros, first, last) = decided(value, offset, for_urls);
        zeros[first..last].to_vec()
    }

    /// How many characters of the groups of four that carry bits of `value`, where it starts
    /// `offset` bytes into a group of three, lie before the first character that it decides and
    /// after the last: the groups are those of the groups of three bytes of the stream that hold a
    /// byte of the value.
    pub fn base64_beside(value: &[u8], offset: usize) -> (usize, usize) {
        let (_, first, last) = decided(value, offset, false);
        (first, (offset + value.len()).div_ceil(3) * 4 - last)
    }

    /// The most that the groups of `value` reach before its form and after it at any of the three
    /// offsets in a group: how far a span of base64 reaches beyond the form that hit, whatever its
    /// offset.
    pub fn base64_reach(value: &[u8]) -> (usize, usize) {
        (0..3).map(|offset| base64_beside(value, offset)).fold(
            (0, 0),
            |(before, after), (more_before, more_after)| {
                (before.max(more_before), after.max(more_after))
            },
        )
    }

    /// The encoding of a stream with zero bytes around `value`, `offset` bytes before it, and where
    /// the characters that the value decides begin and end in it.
    fn decided(value: &[u8], offset: usize, for_urls: bool) -> (Vec<u8>, usize, usize) {
        let around = |byte: u8| {
            let mut stream = vec![byte; offset];
            stream.extend_from_slice(value);
            stream.extend_from_slice(&[byte; 3]);
            base64(&stream, for_urls)
        };
        let (zeros, ones) = (around(0), around(0xff));
        let first = (0..zeros.len()).find(|&n| zeros[n] == ones[n]).unwrap();
        let last = (first..zeros.len())
            .find(|&n| zeros[n] != ones[n])
            .unwrap_or(zeros.len());
        (zeros, first, last)
    }

    /// `value` in `form`, by these encoders.
    pub fn form(value: &[u8], form: Form) -> Vec<u8> {
        match form {
            Form::Plain => value.to_vec(),
            Form::Base64 { alphabet, offset } => {
                base64_decided(value, usize::from(offset), alphabet == Alphabet::Url)
            }
            Form::Url { case, plus } => url(value, case == Case::Upper, plus),
            Form::Hex { case } => hex(value, case == Case::Upper),
        }
    }

    /// Every form of `value` in the order of the matcher's table, by these encoders, two of the
    /// same bytes given once.
    pub fn forms(value: &[u8]) -> Vec<Vec<u8>> {
        let mut forms = vec![value.to_vec()];
        for for_urls in [false, true] {
            for offset in 0..3 {
                forms.push(base64_decided(value, offset, for_urls));
            }
        }
        for plus in [false, true] {
            for upper in [true, false] {
                forms.push(url(value, upper, plus));
            }
        }
        forms.push(hex(value, false));
        forms.push(hex(value, true));
        let mut kept: Vec<Vec<u8>> = Vec::new();
        for form in forms {
            if !kept.contains(&form) {
                kept.push(form);
            }
        }
        kept
    }
}

#[test]
fn the_plain_form_is_found() {
    let reports = handle("client/reports-db");
    let value: &[u8] = b"an-invented-token-0042";
    let text = join(&[b"password=", value, b" and more"]);
    let matcher = matcher(&[(&reports, value)]);
    assert_eq!(
        matcher.find(&text),
        vec![Span {
            start: 9,
            end: 9 + value.len(),
            handle: reports.clone(),
        }]
    );
    assert_eq!(
        matcher.hits(&text),
        vec![Hit {
            start: 9,
            end: 9 + value.len(),
            handle: reports,
            form: Form::Plain,
        }]
    );
}

#[test]
fn base64_is_found_in_both_alphabets_at_each_place_in_a_group() {
    let token = handle("invented/token");
    // Three bytes of all ones decide at least two characters at every place, `/` in the standard
    // alphabet and `_` in that for URLs, so the forms of the two alphabets differ.
    let value: &[u8] = b"invented\xff\xff\xffvalue!";
    let matcher = matcher(&[(&token, value)]);
    for (alphabet, for_urls) in [(Alphabet::Standard, false), (Alphabet::Url, true)] {
        for before in 0..6 {
            for after in 0..3 {
                let stream = join(&[&b"abcdef"[..before], value, &b"xyz"[..after]]);
                let text = join(&[b"data:", &reference::base64(&stream, for_urls), b";"]);
                let offset = u8::try_from(before % 3).unwrap();
                let form = Form::Base64 { alphabet, offset };
                let hits = matcher.hits(&text);
                assert!(
                    hits.iter()
                        .any(|hit| hit.handle == token && hit.form == form),
                    "{form:?} after {before} bytes and before {after}: {hits:?}"
                );
                for hit in &hits {
                    assert_eq!(text[hit.start..hit.end], hit.form.encode(value)[..]);
                }
            }
        }
    }
    for offset in 0..3 {
        assert_ne!(
            reference::base64_decided(value, offset, false),
            reference::base64_decided(value, offset, true),
            "the value tells the alphabets apart at {offset}"
        );
    }
}

#[test]
fn the_groups_of_any_offset_reach_three_characters_beyond_a_form() {
    for len in MIN_LEN..=48 {
        let value = vec![b'x'; len];
        let beside: Vec<(usize, usize)> = (0..3)
            .map(|offset| reference::base64_beside(&value, offset))
            .collect();
        // Before the form, 0, 2 and 3 characters at the offsets 0, 1 and 2; after it, 0, 2 and 3
        // at the offsets that the length decides. Each count is reached at one offset.
        let before: Vec<usize> = beside.iter().map(|&(before, _)| before).collect();
        let mut after: Vec<usize> = beside.iter().map(|&(_, after)| after).collect();
        after.sort_unstable();
        assert_eq!(before, vec![0, 2, 3], "{len}");
        assert_eq!(after, vec![0, 2, 3], "{len}");
        assert_eq!(reference::base64_reach(&value), (REACH, REACH), "{len}");
    }
}

#[test]
fn a_span_of_base64_reaches_three_characters_beyond_the_form_and_takes_in_its_groups() {
    let token = handle("invented/groups");
    // Values of 12, 13 and 17 bytes: from each offset in a group, they end at each place in one.
    for value in [
        &b"abcdefghijkl"[..],
        b"qwertyuiopasd",
        b"invented\xff\xff\xffvalue!",
    ] {
        let matcher = matcher(&[(&token, value)]);
        let found = |text: &[u8]| -> Vec<(usize, usize)> {
            matcher
                .find(text)
                .iter()
                .map(|span| (span.start, span.end))
                .collect()
        };
        let (reach_before, reach_after) = reference::base64_reach(value);
        for for_urls in [false, true] {
            for before in 0..6 {
                for after in 0..4 {
                    let stream = join(&[&b"abcdef"[..before], value, &b"xyz"[..after]]);
                    let encoded = reference::base64(&stream, for_urls);
                    // The groups of four characters in which the groups of three bytes of the
                    // stream that hold a byte of the value are encoded, padding with them.
                    let (first, last) = (before / 3 * 4, (before + value.len()).div_ceil(3) * 4);
                    let case = format!("{value:?} after {before} bytes and before {after}");
                    let form = reference::base64_decided(value, before % 3, for_urls);
                    let at = places(&encoded, &form);
                    assert_eq!(at.len(), 1, "{case}");
                    let (from, to) = (at[0], at[0] + form.len());
                    // The characters of the encoding from `start` to `end`, within a text and as
                    // the whole text: the form and the reach on each side, cut at the edges of the
                    // text, whatever the offset, which takes in the groups as far as the text
                    // holds them.
                    for (prefix, suffix) in [(&b"data:"[..], &b";"[..]), (b"", b"")] {
                        for start in 0..=from {
                            for end in to..=encoded.len() {
                                let text = join(&[prefix, &encoded[start..end], suffix]);
                                let at = |character: usize| prefix.len() + character - start;
                                let span = (
                                    at(from).saturating_sub(reach_before),
                                    (at(to) + reach_after).min(text.len()),
                                );
                                let cut = format!("{case}, {start}..{end} after {prefix:?}");
                                assert_eq!(found(&text), vec![span], "{cut}");
                                assert!(
                                    span.0 <= at(first.max(start)) && at(last.min(end)) <= span.1,
                                    "{cut}: {span:?} against the groups {first}..{last}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_span_of_base64_takes_in_a_line_break_or_an_escape_inside_a_group() {
    let token = handle("invented/broken");
    // A value of 13 bytes at byte 1 of a stream, before 0xc0: its bits are bits 8 to 112 of the
    // stream, so characters 1 to 19 of the encoding hold them, its form at offset 1 is characters
    // 2 to 18, character 1 holds its first 4 bits and character 18 its last 4. It ends with 4 bits
    // of ones and 0xc0 begins with 2, so character 18 is `/`.
    let value: &[u8] = b"an-invented-?";
    let encoded = reference::base64(&join(&[&[0], value, &[0xc0]]), false);
    let (first, last) = (8 / 6, (8 + 8 * value.len()).div_ceil(6));
    let form = reference::base64_decided(value, 1, false);
    assert_eq!(places(&encoded, &form), vec![first + 1]);
    assert_eq!((first, last, encoded[last - 1]), (1, 19, b'/'));
    let matcher = matcher(&[(&token, value)]);
    // `data:`, the encoding with `insert` before character `at` and character 18 written as
    // `written`, and `;`: the span that the matcher gives.
    for (case, at, insert, written, span) in [
        (
            "a line break after the second character of the first group",
            2,
            &b"\r\n"[..],
            &b"/"[..],
            (6, 28),
        ),
        ("a line feed there", 2, b"\n", b"/", (5, 27)),
        (
            "a line break before the last character",
            18,
            b"\r\n",
            b"/",
            (4, 26),
        ),
        ("a line feed there", 18, b"\n", b"/", (4, 26)),
        (
            "the last character escaped in a URL",
            18,
            b"",
            b"%2F",
            (4, 26),
        ),
    ] {
        let mut text = b"data:".to_vec();
        let mut placed = Vec::new();
        for (character, &byte) in encoded.iter().enumerate() {
            if character == at {
                text.extend_from_slice(insert);
            }
            let start = text.len();
            if character == last - 1 {
                text.extend_from_slice(written);
            } else {
                text.push(byte);
            }
            placed.push(start..text.len());
        }
        text.push(b';');
        let found: Vec<(usize, usize)> = matcher
            .find(&text)
            .iter()
            .map(|span| (span.start, span.end))
            .collect();
        assert_eq!(found, vec![span], "{case}");
        // Every character that holds a bit of the value lies in the span.
        assert!(
            span.0 <= placed[first].start && placed[last - 1].end <= span.1,
            "{case}: {span:?} against {:?} and {:?}",
            placed[first],
            placed[last - 1]
        );
    }
}

#[test]
fn url_encoding_is_found_in_both_cases_and_with_a_plus_for_a_space() {
    let token = handle("invented/query");
    // A space, a slash and bytes whose digits are letters: the four forms differ.
    let value: &[u8] = b"invented value/\xab\xcd key";
    let matcher = matcher(&[(&token, value)]);
    let mut seen = Vec::new();
    for (case, upper) in [(Case::Upper, true), (Case::Lower, false)] {
        for plus in [false, true] {
            let encoded = reference::url(value, upper, plus);
            let text = join(&[b"https://example.invalid/?q=", &encoded, b"&page=2"]);
            assert_eq!(
                matcher.hits(&text),
                vec![Hit {
                    start: 27,
                    end: 27 + encoded.len(),
                    handle: token.clone(),
                    form: Form::Url { case, plus },
                }]
            );
            // A form of URL-encoding is its own span.
            assert_eq!(
                matcher.find(&text),
                vec![Span {
                    start: 27,
                    end: 27 + encoded.len(),
                    handle: token.clone(),
                }]
            );
            seen.push(encoded);
        }
    }
    seen.dedup();
    assert_eq!(seen.len(), 4, "the four encodings differ");
}

#[test]
fn hexadecimal_is_found_in_both_cases() {
    let token = handle("invented/hex");
    let value: &[u8] = b"invented\xab\xcd\xefkey-001";
    let matcher = matcher(&[(&token, value)]);
    for (case, upper) in [(Case::Lower, false), (Case::Upper, true)] {
        let encoded = reference::hex(value, upper);
        let text = join(&[b"0x", &encoded, b"\n"]);
        assert_eq!(
            matcher.hits(&text),
            vec![Hit {
                start: 2,
                end: 2 + encoded.len(),
                handle: token.clone(),
                form: Form::Hex { case },
            }]
        );
        // A hexadecimal form is its own span, also at an odd place.
        for before in [&b"0x"[..], b"#"] {
            let text = join(&[before, &encoded, b"\n"]);
            assert_eq!(
                matcher.find(&text),
                vec![Span {
                    start: before.len(),
                    end: before.len() + encoded.len(),
                    handle: token.clone(),
                }]
            );
        }
    }
}

#[test]
fn a_value_shorter_than_the_least_is_not_guarded() {
    let token = handle("invented/short");
    let short: &[u8] = b"eleven-byte";
    assert_eq!(short.len(), MIN_LEN - 1);
    assert_eq!(Known::prints_of(&key(), &token, short), Err(TooShort));
    let least: &[u8] = b"twelve-bytes";
    assert_eq!(least.len(), MIN_LEN);
    let prints = Known::prints_of(&key(), &token, least).unwrap();
    assert!(!prints.is_empty());
    assert!(prints.iter().all(|print| print.len >= ANCHOR));
    let text = join(&[b"<", least, b">"]);
    assert_eq!(matcher(&[(&token, least)]).find(&text).len(), 1);
}

#[test]
fn occurrences_that_overlap_are_one_span_for_each_handle() {
    let (one, two, three, four) = (
        handle("one"),
        handle("two"),
        handle("three"),
        handle("four"),
    );
    let matcher = matcher(&[
        (&two, b"89abcdefghijklmnop"),
        (&three, b"0123456789abcdefgh"),
        (&one, b"0123456789abcdefgh"),
        (&four, b"zyzyzyzyzyzy"),
    ]);
    let text = b"0123456789abcdefghijklmnop zyzyzyzyzyzyzyzy 89abcdefghijklmnop89abcdefghijklmnop";
    let name = |handle: &Handle| -> &str {
        [&one, &two, &three, &four]
            .into_iter()
            .find(|known| *known == handle)
            .map(|known| &known.as_str()[6..])
            .unwrap()
    };
    // Every hit, in its order.
    let hits: Vec<(usize, usize, &str)> = matcher
        .hits(text)
        .iter()
        .map(|hit| (hit.start, hit.end, name(&hit.handle)))
        .collect();
    assert_eq!(
        hits,
        vec![
            (0, 18, "one"),
            (0, 18, "three"),
            (8, 26, "two"),
            (27, 39, "four"),
            (29, 41, "four"),
            (31, 43, "four"),
            (44, 62, "two"),
            (62, 80, "two"),
        ]
    );
    // One span for each run of the hits of a handle that overlap: the hits of other handles do not
    // join them, and a hit that only follows another does not join it.
    let spans: Vec<(usize, usize, &str)> = matcher
        .find(text)
        .iter()
        .map(|span| (span.start, span.end, name(&span.handle)))
        .collect();
    assert_eq!(
        spans,
        vec![
            (0, 18, "one"),
            (0, 18, "three"),
            (8, 26, "two"),
            (27, 43, "four"),
            (44, 62, "two"),
            (62, 80, "two"),
        ]
    );
    assert_eq!(matcher.handles(), 4);
}

#[test]
fn the_tag_holds_the_vectors_of_rfc_4231() {
    let hex = |text: &str| -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
            .collect()
    };
    let long_key = [0xaa; 131];
    let vectors: [(&[u8], &[u8], &str); 7] = [
        (
            &[0x0b; 20],
            b"Hi There",
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
        ),
        (
            b"Jefe",
            b"what do ya want for nothing?",
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
        ),
        (
            &[0xaa; 20],
            &[0xdd; 50],
            "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe",
        ),
        (
            &hex("0102030405060708090a0b0c0d0e0f10111213141516171819"),
            &[0xcd; 50],
            "82558a389a443c0ea4cc819899f2083a85f0faa3e578f8077a2e3ff46729665b",
        ),
        // Test case 5 gives the first 128 bits alone, as the tag does.
        (
            &[0x0c; 20],
            b"Test With Truncation",
            "a3b6167473100ee06e0c796c2955552b",
        ),
        (
            &long_key,
            b"Test Using Larger Than Block-Size Key - Hash Key First",
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54",
        ),
        (
            &long_key,
            b"This is a test using a larger than block-size key and a larger than block-size data. The key needs to be hashed before being used by the HMAC algorithm.",
            "9b09ffa71b942fcb27635fbcd5b0e944bfdc63644f0713938a7f51535c3a35e2",
        ),
    ];
    for (case, (key, data, expected)) in vectors.into_iter().enumerate() {
        let expected = hex(expected);
        assert_eq!(
            keyed::hmac(key, data)[..expected.len()],
            expected[..],
            "test case {}",
            case + 1
        );
    }
    // The HMAC of the matcher is HMAC-SHA-256 under its 32 bytes, and the tag of a form is the
    // first 16 bytes of SHA-256 of the text of the binding, the place of the form and the HMAC.
    let bytes = *b"an invented key of the matcher!!";
    let message = b"a form of a value";
    let key = MatchKey::from_bytes(bytes);
    let mac = keyed::hmac(&bytes, message);
    assert_eq!(key.mac(message), mac);
    for (place, form) in (0u8..).zip(Form::ALL) {
        let mut bound = b"hive-vault place tag".to_vec();
        bound.push(place);
        bound.extend_from_slice(&mac);
        let digest = Sha256::digest(&bound);
        assert_eq!(key.tag(form, message)[..], digest[..16], "{form:?}");
        assert_eq!(keyed::bind(place, &mac)[..], digest[..16], "{form:?}");
    }
}

#[test]
fn the_place_of_a_form_is_its_place_in_the_table() {
    for (place, form) in (0u8..).zip(Form::ALL) {
        assert_eq!(form.place(), place, "{form:?}");
    }
    // A form of base64 past the offsets of a group is the form of the offset modulo 3.
    for (alphabet, first) in [(Alphabet::Standard, 1), (Alphabet::Url, 4)] {
        for offset in 0..9 {
            assert_eq!(
                Form::Base64 { alphabet, offset }.place(),
                first + offset % 3,
                "{alphabet:?} {offset}"
            );
        }
    }
}

#[test]
fn every_form_of_a_value_carries_the_anchor_of_its_window() {
    let key = key();
    let token = handle("invented/one");
    proptest!(config(), |(value in proptest::collection::vec(any::<u8>(), MIN_LEN..40))| {
        let prints = Known::prints_of(&key, &token, &value).unwrap();
        let anchor = key.anchor(value.last_chunk().unwrap());
        prop_assert!(anchor < 1 << ANCHOR_BITS);
        for print in &prints {
            prop_assert_eq!(print.anchor, anchor, "{:?}", print.form);
        }
    });
}

#[test]
fn the_anchor_reads_every_bit_of_its_window_and_no_other() {
    let key = key();
    let tail: [u8; window::TAIL] = *b"an-invented!";
    let anchor = key.anchor(&tail);
    // The window is the bits 6 to 91 of the 96 of the last 12 bytes, counted from the first.
    for bit in 0..96 {
        let mut flipped = tail;
        flipped[bit / 8] ^= 0x80 >> (bit % 8);
        let read = (6..92).contains(&bit);
        assert_eq!(key.anchor(&flipped) != anchor, read, "bit {bit}");
    }
    // Another key mixes another anchor.
    assert_ne!(MatchKey::from_bytes([1; 32]).anchor(&tail), anchor);
}

#[test]
fn an_anchor_keeps_too_few_bits_to_name_a_window() {
    // The printable windows: the low 2 bits of the first byte of the 12, all of the 10 bytes after
    // it, and the high 4 bits of the last, 0x2 to 0x7.
    let printable = 4f64.log2() + 10.0 * 94f64.log2() + 6f64.log2();
    let behind = printable - f64::from(ANCHOR_BITS);
    assert!(
        behind >= 40.0,
        "2^{behind:.1} printable windows lie behind an anchor"
    );
    const { assert!(window::BITS - ANCHOR_BITS >= 62, "windows of any bytes") };
    let token = handle("invented/one");
    for print in known(&[(&token, b"an-invented-token-0042")]).prints() {
        assert!(print.anchor < 1 << ANCHOR_BITS, "{print:?}");
    }
}

/// The search by halves of the review. Whoever holds the key reads the anchor as a sum of a part
/// for each byte of the window, as the rolling hash that it replaced was, and joins the halves of
/// a window whose parts sum to the anchor of a value. The values are written in eight letters, so
/// that a half is 8^6 = 262,144 candidates and the test is quick.
mod by_halves {
    use std::collections::HashMap;

    use super::*;

    const LETTERS: &[u8; 8] = b"etaoinsh";

    /// Every half of a window: six letters, as their places in [`LETTERS`].
    fn halves() -> Vec<[usize; 6]> {
        (0..8usize.pow(6))
            .map(|mut n| {
                let mut half = [0; 6];
                for letter in &mut half {
                    *letter = n % 8;
                    n /= 8;
                }
                half
            })
            .collect()
    }

    /// The windows whose parts sum to `target`, and whose anchor is `target` as well.
    fn candidates(key: &MatchKey, target: u32) -> Vec<[u8; 12]> {
        let zero = key.anchor(&[0; 12]);
        let mut parts = [[0u32; 8]; 12];
        for (place, row) in parts.iter_mut().enumerate() {
            for (part, &letter) in row.iter_mut().zip(LETTERS) {
                let mut tail = [0; 12];
                tail[place] = letter;
                *part = key.anchor(&tail) ^ zero;
            }
        }
        let sum = |half: &[usize; 6], from: usize| {
            half.iter()
                .enumerate()
                .fold(0, |sum, (k, &letter)| sum ^ parts[from + k][letter])
        };
        let halves = halves();
        let mut firsts: HashMap<u32, Vec<[usize; 6]>> = HashMap::new();
        for half in &halves {
            firsts.entry(sum(half, 0)).or_default().push(*half);
        }
        let mut found = Vec::new();
        for second in &halves {
            let Some(firsts) = firsts.get(&(target ^ zero ^ sum(second, 6))) else {
                continue;
            };
            for first in firsts {
                let mut tail = [0; 12];
                for (byte, &letter) in tail.iter_mut().zip(first.iter().chain(second)) {
                    *byte = LETTERS[letter];
                }
                if key.anchor(&tail) == target {
                    found.push(tail);
                }
            }
        }
        found
    }

    /// The candidates for the last 12 bytes of an invented value of `len` letters, and the value
    /// where the tag of the plain form confirms one of them with a search of the letters before.
    fn recover(len: usize, seed: u64) -> (usize, Option<Vec<u8>>) {
        let key = key();
        let mut state = seed;
        let value: Vec<u8> = (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                LETTERS[usize::try_from(state % 8).unwrap()]
            })
            .collect();
        let prints = Known::prints_of(&key, &handle("invented/searched"), &value).unwrap();
        let plain = prints
            .iter()
            .find(|print| print.form == Form::Plain)
            .unwrap();
        let found = candidates(&key, plain.anchor);
        let head = len - 12;
        for tail in &found {
            for n in 0..8usize.pow(u32::try_from(head).unwrap()) {
                let mut rest = n;
                let mut candidate: Vec<u8> = (0..head)
                    .map(|_| {
                        let letter = LETTERS[rest % 8];
                        rest /= 8;
                        letter
                    })
                    .collect();
                candidate.extend_from_slice(tail);
                if key.tag(Form::Plain, &candidate) == plain.tag {
                    return (found.len(), Some(candidate));
                }
            }
        }
        (found.len(), None)
    }

    #[test]
    fn a_search_by_halves_finds_no_candidate_in_the_prints() {
        for (len, seed) in [
            (12, 0x1234_5678_9abc_def1),
            (13, 0x0bad_cafe_f00d_1234),
            (14, 0x7777_1111_2222_3333),
        ] {
            let (found, recovered) = recover(len, seed);
            // No candidate, or more than a search of every window of eight letters would try.
            assert!(
                found == 0 || found >= 8usize.pow(12),
                "the search by halves found {found} candidates for a value of {len} letters"
            );
            assert_eq!(recovered, None, "a value of {len} letters came back");
        }
    }
}

#[test]
fn put_takes_the_place_of_the_prints_of_a_handle_and_take_takes_them_out() {
    let (one, two) = (handle("invented/one"), handle("invented/two"));
    let key = key();
    let prints = |handle: &Handle, value: &[u8]| Known::prints_of(&key, handle, value).unwrap();
    let of = |known: &Known, handle: &Handle| -> Vec<_> {
        known
            .prints()
            .iter()
            .filter(|print| &print.handle == handle)
            .cloned()
            .collect()
    };
    let mut known = Known::default();
    assert!(!known.sees(&one));
    known.put(&one, prints(&one, b"an-invented-token-0042"));
    known.put(&two, prints(&two, b"another-invented-token"));
    assert!(known.sees(&one) && known.sees(&two));
    let rotated = prints(&one, b"a-rotated-invented-token");
    known.put(&one, rotated.clone());
    assert_eq!(of(&known, &one), rotated);
    assert_eq!(of(&known, &two), prints(&two, b"another-invented-token"));
    known.take(&one);
    assert!(!known.sees(&one));
    assert!(known.sees(&two));
    assert_eq!(of(&known, &one), Vec::new());
    let text = b"an-invented-token-0042 a-rotated-invented-token another-invented-token";
    let found: Vec<Handle> = Matcher::of(key, known)
        .find(text)
        .into_iter()
        .map(|hit| hit.handle)
        .collect();
    assert_eq!(found, vec![two]);
}

#[test]
fn debug_shows_nothing_of_the_key_or_the_prints() {
    let key = key();
    assert_eq!(format!("{key:?}"), "MatchKey(..)");
    let token = handle("invented/token");
    let known = known(&[(&token, b"an-invented-token-0042")]);
    let prints = known.prints().len();
    let matcher = Matcher::of(key, known);
    assert_eq!(
        format!("{matcher:?}"),
        format!("Matcher {{ handles: 1, prints: {prints}, .. }}")
    );
}

#[test]
fn a_text_as_long_as_the_least_value_is_found() {
    let token = handle("invented/least");
    let value: &[u8] = b"twelve-bytes";
    assert_eq!(value.len(), MIN_LEN);
    assert_eq!(
        matcher(&[(&token, value)]).find(value),
        vec![Span {
            start: 0,
            end: MIN_LEN,
            handle: token,
        }]
    );
}

#[test]
fn a_matcher_wiped_holds_nothing_of_its_key_or_its_prints() {
    let token = handle("invented/token");
    let value: &[u8] = b"an-invented-token-0042";
    let mut matcher = matcher(&[(&token, value)]);
    assert_eq!(matcher.find(value).len(), 1);
    assert!(!matcher.key.is_wiped());
    matcher.wipe();
    assert!(matcher.key.is_wiped());
    assert!(!matcher.anchors.is_empty());
    assert!(matcher.anchors.iter().all(|&anchor| anchor == 0));
    assert!(
        matcher
            .prints
            .iter()
            .all(|print| print.anchor == 0 && print.tag == [0; 16])
    );
    assert!(matcher.bitmap.iter().all(|&word| word == 0));
    assert_eq!(matcher.find(value), Vec::new());
}

#[test]
fn a_matcher_handed_over_shows_nothing_and_is_wiped() {
    let token = handle("invented/token");
    let matcher = matcher(&[(&token, b"an-invented-token-0042")]);
    let handed = matcher.handed();
    assert_eq!(format!("{handed:?}"), "Handed(..)");
    assert!(handed.as_bytes().starts_with(key().bytes()));
    // The type that wipes its bytes when it is dropped.
    let _: &Zeroizing<Vec<u8>> = &handed.0;
}

#[test]
fn bytes_that_were_not_handed_give_no_matcher() {
    let token = handle("invented/token");
    let handed = matcher(&[(&token, b"an-invented-token-0042")]).handed();
    let bytes = handed.as_bytes();
    assert!(Matcher::from_handed(bytes).is_some());
    for cut in 0..bytes.len() {
        assert!(Matcher::from_handed(&bytes[..cut]).is_none(), "{cut} bytes");
    }
    // One byte changed, of the key, of the seal and of each part of the prints.
    for at in 0..bytes.len() {
        let mut other = bytes.to_vec();
        other[at] ^= 1;
        assert!(Matcher::from_handed(&other).is_none(), "byte {at}");
    }
    assert!(Matcher::from_handed(&[bytes, b"\n"].concat()).is_none());
}

/// Prints that read as such, under the seal of others: each is a matcher that finds less, and is
/// given to nobody.
#[test]
fn a_matcher_that_was_handed_with_other_prints_is_none() {
    let (one, two) = (handle("invented/one"), handle("invented/two"));
    let guards = matcher(&[
        (&one, b"an-invented-token-0042"),
        (&two, b"another-invented-1"),
    ]);
    let handed = guards.handed();
    let (front, text) = handed.as_bytes().split_at(64);
    let known = Known::from_text(text).unwrap();
    assert!(Matcher::from_handed(&[front, &known.to_text()].concat()).is_some());
    let with = |prints: Vec<Print>| Known::text_of(known.key(), &prints);
    let all = known.prints().to_vec();
    let mut swapped = all.clone();
    swapped.swap(0, 1);
    let mut crossed = all.clone();
    let tag = crossed[0].tag;
    crossed[0].tag = crossed[1].tag;
    crossed[1].tag = tag;
    for (case, prints) in [
        ("none", Vec::new()),
        ("one taken out", all[1..].to_vec()),
        (
            "those of one handle",
            all.iter()
                .filter(|print| print.handle == one)
                .cloned()
                .collect(),
        ),
        ("two swapped", swapped),
        ("the tags of two swapped", crossed),
    ] {
        let text = with(prints);
        assert!(Known::from_text(&text).is_some(), "{case} reads");
        assert!(
            Matcher::from_handed(&[front, &text].concat()).is_none(),
            "{case}"
        );
    }
    // The copy of a matcher with another key, each part of which is whole.
    let other = Matcher::of(MatchKey::from_bytes([9; 32]), Known::default()).handed();
    let (key, rest) = other.as_bytes().split_at(32);
    assert!(Matcher::from_handed(other.as_bytes()).is_some());
    assert!(Matcher::from_handed(&[key, &handed.as_bytes()[32..]].concat()).is_none());
    assert!(Matcher::from_handed(&[&handed.as_bytes()[..32], rest].concat()).is_none());
}

/// A length that a file says of a form is no length that the matcher counts with.
#[test]
fn a_form_as_long_as_a_file_can_say_gives_a_matcher() {
    let token = handle("invented/token");
    let mut prints = Known::prints_of(&key(), &token, b"an-invented-token-0042").unwrap();
    for print in &mut prints {
        print.len = usize::MAX;
    }
    let mut known = Known::under(key().id());
    known.put(&token, prints);
    let matcher = Matcher::of(key(), known);
    assert_eq!(matcher.longest(), usize::MAX);
    assert_eq!(matcher.find(b"an-invented-token-0042"), []);
}

/// Of all the forms of a value the longest is never one of base64, whose margin is then in no
/// length. So each form is asked alone, against the span that it gives in the middle of a text.
#[test]
fn the_longest_of_one_form_alone_is_the_span_that_it_gives() {
    let token = handle("invented/token");
    let value: &[u8] = b"an invented/token\xff";
    for form in Form::ALL {
        let mut known = known(&[(&token, value)]);
        let print = known.prints().iter().find(|print| print.form == form);
        let print = print.cloned().unwrap();
        known.put(&token, vec![print]);
        let matcher = Matcher::of(key(), known);
        let text = join(&[b"wxyz", &reference::form(value, form), b"wxyz"]);
        let spans = matcher.find(&text);
        assert_eq!(spans.len(), 1, "{form:?}");
        assert_eq!(matcher.longest(), spans[0].end - spans[0].start, "{form:?}");
    }
}

#[test]
fn a_matcher_that_guards_nothing_is_handed_over_and_takes_no_bytes() {
    let empty = Matcher::empty();
    assert_eq!(empty.longest(), 0);
    let handed = Matcher::from_handed(empty.handed().as_bytes()).unwrap();
    assert_eq!((handed.handles(), handed.longest()), (0, 0));
}

#[test]
fn the_forms_are_wiped_when_dropped_and_never_grown() {
    let value: &[u8] = b"invented value/\xab\xcd key";
    for (form, bytes) in forms::of(value) {
        // The type that wipes its bytes when it is dropped.
        let bytes: Zeroizing<Vec<u8>> = bytes;
        let room = match form {
            Form::Plain => value.len(),
            Form::Hex { .. } => value.len() * 2,
            Form::Url { .. } => value.len() * 3,
            Form::Base64 { .. } => bytes.len(),
        };
        assert_eq!(bytes.capacity(), room, "{form:?}");
    }
}

#[test]
fn the_fingerprints_hold_no_form_of_any_value() {
    let values: [(Handle, &[u8]); 4] = [
        (handle("invented/one"), b"an-invented-token-0042"),
        (handle("invented/two"), b"invented value/\xab\xcd key"),
        (handle("invented/three"), b"invented\xff\xff\xffvalue!"),
        (handle("invented/four"), b"\x00\x01\x02 invented bytes \xfe"),
    ];
    let pairs: Vec<(&Handle, &[u8])> = values.iter().map(|(h, v)| (h, *v)).collect();
    let text = known(&pairs).to_text();
    for (handle, value) in &values {
        let mut forms = reference::forms(value);
        forms.extend(
            forms::of(value)
                .into_iter()
                .map(|(_, bytes)| bytes.to_vec()),
        );
        for form in &forms {
            for window in form.windows(ANCHOR) {
                assert!(
                    places(&text, window).is_empty(),
                    "the fingerprints of {handle:?} hold bytes of one of its forms"
                );
            }
        }
    }
}

#[test]
fn fingerprints_that_do_not_read_give_no_matcher() {
    let token = handle("invented/token");
    let known = known(&[(&token, b"an-invented-token-0042")]);
    let text = known.to_text();
    assert_eq!(Known::from_text(&text), Some(known.clone()));
    let line = r#"{"handle":"vault:invented/token","form":{"kind":"plain"},"len":22,"anchor":"a1b2c3","tag":"00112233445566778899aabbccddeeff"}"#;
    let file = |version: u32, line: &str| format!(r#"{{"version":{version},"prints":[{line}]}}"#);
    assert!(Known::from_text(file(1, line).as_bytes()).is_some());
    let refused = [
        String::new(),
        "not json".to_owned(),
        String::from_utf8(text[..text.len() / 2].to_vec()).unwrap(),
        file(2, line),
        file(0, line),
        file(1, &line.replace("00112233", "001122")),
        file(1, &line.replace("aabbccddeeff", "AABBCCDDEEFF")),
        file(1, &line.replace("a1b2c3", "a1b2cg")),
        file(1, &line.replace("a1b2c3", "A1B2C3")),
        file(1, &line.replace("a1b2c3", "a1b2")),
        file(1, &line.replace("a1b2c3", "0123456789abcdef")),
        file(1, &line.replace(r#""len":22"#, r#""len":11"#)),
        file(
            1,
            &line.replace(
                r#"{"kind":"plain"}"#,
                r#"{"kind":"base64","alphabet":"url","offset":3}"#,
            ),
        ),
        file(1, &line.replace("vault:invented/token", "invented/token")),
        file(1, &line.replace(r#""len":22"#, r#""len":22,"value":"x""#)),
        r#"{"version":1,"prints":[],"key":"00"}"#.to_owned(),
    ];
    for text in refused {
        assert_eq!(Known::from_text(text.as_bytes()), None, "{text}");
    }
}

/// Values to hide, each with its handle, and a text made of filler and of values in their forms
/// by the tests' own encoders.
fn planted() -> impl Strategy<Value = (Vec<Vec<u8>>, Vec<u8>)> {
    let values =
        proptest::collection::vec(proptest::collection::vec(any::<u8>(), MIN_LEN..24), 1..4);
    let pieces = proptest::collection::vec(
        (
            proptest::collection::vec(any::<u8>(), 0..16),
            any::<prop::sample::Index>(),
            any::<prop::sample::Index>(),
        ),
        0..6,
    );
    (values, pieces).prop_map(|(values, pieces)| {
        let mut text = Vec::new();
        for (filler, which, form) in pieces {
            text.extend_from_slice(&filler);
            let forms = reference::forms(which.get(&values));
            text.extend_from_slice(form.get(&forms));
        }
        (values, text)
    })
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn every_occurrence_is_found_and_nothing_else((values, text) in planted()) {
        let handles: Vec<Handle> = (0..values.len()).map(|n| handle(&format!("v{n}"))).collect();
        let pairs: Vec<(&Handle, &[u8])> =
            handles.iter().zip(&values).map(|(h, v)| (h, v.as_slice())).collect();
        let mut expected = Vec::new();
        for (handle, value) in &pairs {
            for form in reference::forms(value) {
                for start in places(&text, &form) {
                    expected.push((start, start + form.len(), (*handle).clone()));
                }
            }
        }
        expected.sort();
        let matcher = matcher(&pairs);
        let hits = matcher.hits(&text);
        let found: Vec<_> = hits
            .iter()
            .map(|hit| (hit.start, hit.end, hit.handle.clone()))
            .collect();
        prop_assert_eq!(found, expected);
        for hit in &hits {
            let value = pairs.iter().find(|(h, _)| **h == hit.handle).unwrap().1;
            prop_assert_eq!(&text[hit.start..hit.end], &hit.form.encode(value)[..]);
        }
        // The spans: every form found at every place, a form of base64 at any offset widened by
        // the most that the groups of the value reach beyond a form at any offset, as the tests'
        // own encoders give them, and joined where they overlap, the naive way.
        let mut widened = Vec::new();
        for (handle, value) in &pairs {
            for form in Form::ALL {
                let bytes = reference::form(value, form);
                let (before, after) = match form {
                    Form::Base64 { .. } => reference::base64_reach(value),
                    _ => (0, 0),
                };
                for start in places(&text, &bytes) {
                    let end = (start + bytes.len() + after).min(text.len());
                    widened.push((start.saturating_sub(before), end, (*handle).clone()));
                }
            }
        }
        let spans: Vec<_> = matcher
            .find(&text)
            .into_iter()
            .map(|span| (span.start, span.end, span.handle))
            .collect();
        // Handed to another process, it gives the same spans.
        let handed = Matcher::from_handed(matcher.handed().as_bytes()).unwrap();
        prop_assert_eq!(handed.handles(), matcher.handles());
        prop_assert_eq!(handed.longest(), matcher.longest());
        prop_assert_eq!(handed.find(&text), matcher.find(&text));
        prop_assert_eq!(spans, joined(widened));
    }

    /// The longest is the longest span of one form that stands alone in a text, as the tests' own
    /// encoders write the forms, and no form gives a longer one.
    #[test]
    fn the_longest_is_the_longest_span_of_one_form(
        values in proptest::collection::vec(proptest::collection::vec(any::<u8>(), MIN_LEN..40), 1..4),
    ) {
        let handles: Vec<Handle> = (0..values.len()).map(|n| handle(&format!("v{n}"))).collect();
        let pairs: Vec<(&Handle, &[u8])> =
            handles.iter().zip(&values).map(|(h, v)| (h, v.as_slice())).collect();
        let longest = pairs
            .iter()
            .flat_map(|(_, value)| Form::ALL.map(|form| {
                let bytes = reference::form(value, form).len();
                match form {
                    Form::Base64 { .. } => bytes + 6,
                    _ => bytes,
                }
            }))
            .max()
            .unwrap();
        prop_assert_eq!(matcher(&pairs).longest(), longest);
    }

    #[test]
    fn a_value_inside_any_encoded_stream_is_found(
        before in proptest::collection::vec(any::<u8>(), 0..10),
        value in proptest::collection::vec(any::<u8>(), MIN_LEN..24),
        after in proptest::collection::vec(any::<u8>(), 0..10),
        encoding in 0usize..9,
    ) {
        let stream = join(&[&before, &value, &after]);
        let encoded = match encoding {
            0 => stream,
            1 => reference::base64(&stream, false),
            2 => reference::base64(&stream, true),
            3 => reference::url(&stream, true, false),
            4 => reference::url(&stream, false, false),
            5 => reference::url(&stream, true, true),
            6 => reference::url(&stream, false, true),
            7 => reference::hex(&stream, false),
            _ => reference::hex(&stream, true),
        };
        let token = handle("invented/stream");
        let text = join(&[b"<<", &encoded, b">>"]);
        // The characters that carry bits of the value: its bytes, its escapes, its digits, or the
        // groups of four characters of base64 that its bytes are encoded in.
        let (first, last) = match encoding {
            0 => (before.len(), before.len() + value.len()),
            1 | 2 => (before.len() / 3 * 4, (before.len() + value.len()).div_ceil(3) * 4),
            3..=6 => {
                let (upper, plus) = (encoding % 2 == 1, encoding >= 5);
                let start = reference::url(&before, upper, plus).len();
                (start, start + reference::url(&value, upper, plus).len())
            }
            _ => (2 * before.len(), 2 * (before.len() + value.len())),
        };
        let spans = matcher(&[(&token, &value)]).find(&text);
        // A span holds every one of them, so that no character beside it holds a bit of the value.
        prop_assert!(
            spans.iter().any(|span| span.handle == token && span.start <= 2 + first && 2 + last <= span.end),
            "encoding {}: {:?} against {}..{}", encoding, spans, 2 + first, 2 + last
        );
    }
}

/// For each handle, the union of each run of `spans` that overlap, by joining any two of them that
/// overlap until none do: the naive way, ordered by start, end and handle.
fn joined(mut spans: Vec<(usize, usize, Handle)>) -> Vec<(usize, usize, Handle)> {
    let overlap = |one: &(usize, usize, Handle), other: &(usize, usize, Handle)| {
        one.2 == other.2 && one.0 < other.1 && other.0 < one.1
    };
    while let Some((one, other)) = (0..spans.len())
        .flat_map(|one| (one + 1..spans.len()).map(move |other| (one, other)))
        .find(|&(one, other)| overlap(&spans[one], &spans[other]))
    {
        let (start, end, _) = spans.remove(other);
        spans[one].0 = spans[one].0.min(start);
        spans[one].1 = spans[one].1.max(end);
    }
    spans.sort();
    spans
}

#[test]
fn an_occurrence_inside_another_comes_in_the_order_of_starts() {
    let (outer, inner, head) = (handle("outer"), handle("inner"), handle("head"));
    let matcher = matcher(&[
        (&outer, b"0123456789abcdefghij"),
        (&inner, b"456789abcdef"),
        (&head, b"0123456789ab"),
    ]);
    let found: Vec<(usize, usize, Handle)> = matcher
        .find(b"0123456789abcdefghij")
        .into_iter()
        .map(|hit| (hit.start, hit.end, hit.handle))
        .collect();
    // By start, then by end: the occurrence that ends first does not come first.
    assert_eq!(found, vec![(0, 12, head), (0, 20, outer), (4, 16, inner)]);
}

#[test]
fn a_tag_that_differs_in_any_of_its_sixteen_bytes_is_no_hit() {
    let token = handle("invented/token");
    let value: &[u8] = b"an-invented-token-0042";
    let prints = Known::prints_of(&key(), &token, value).unwrap();
    let text = join(&[b"<", value, b">"]);
    let found = |prints: Vec<Print>| {
        let mut known = Known::default();
        known.put(&token, prints);
        Matcher::of(key(), known).find(&text)
    };
    assert_eq!(found(prints.clone()).len(), 1);
    for byte in 0..16 {
        let changed = prints
            .iter()
            .cloned()
            .map(|mut print| {
                print.tag[byte] ^= 1;
                print
            })
            .collect();
        assert_eq!(found(changed), Vec::new(), "the tags differ in byte {byte}");
    }
}

#[test]
fn a_drop_wipes_the_key_and_the_matcher() {
    watch::drops();
    drop(key());
    assert_eq!(watch::drops(), vec![("key", true)]);
    let token = handle("invented/token");
    let matcher = matcher(&[(&token, b"an-invented-token-0042")]);
    watch::drops();
    drop(matcher);
    // The matcher wipes its key with the rest, and the key wipes itself as it is dropped after.
    assert_eq!(watch::drops(), vec![("matcher", true), ("key", true)]);
}

/// The forms of the prints of `value` and their lengths, in their order.
fn lengths(value: &[u8]) -> Vec<(Form, usize)> {
    Known::prints_of(&key(), &handle("invented/shape"), value)
        .unwrap()
        .iter()
        .map(|print| (print.form, print.len))
        .collect()
}

/// The forms and the lengths that the prints of a value of `len` bytes have, of which a URL
/// encoder escapes `escaped` and `spaces` are spaces: every form of the table, each as long as the
/// encoders' rules make it.
fn lengths_of(len: usize, escaped: usize, spaces: usize) -> Vec<(Form, usize)> {
    Form::ALL
        .into_iter()
        .map(|form| {
            let bytes = match form {
                Form::Plain => len,
                Form::Base64 { offset, .. } => {
                    let offset = usize::from(offset);
                    (offset + len) * 8 / 6 - (offset * 8).div_ceil(6)
                }
                Form::Url { plus: false, .. } => len + 2 * escaped,
                Form::Url { plus: true, .. } => len + 2 * (escaped - spaces),
                Form::Hex { .. } => 2 * len,
            };
            (form, bytes)
        })
        .collect()
}

#[test]
fn without_the_key_the_prints_show_the_shape_of_a_value() {
    let shape = |value: &[u8]| {
        let prints = lengths(value);
        let url = |plus: bool| -> BTreeSet<usize> {
            prints
                .iter()
                .filter(|(form, _)| matches!(form, Form::Url { plus: with, .. } if *with == plus))
                .map(|(_, len)| *len)
                .collect()
        };
        (prints.len(), url(false), url(true))
    };
    // Two spaces and a slash: the forms with `+` are shorter by two bytes for each space.
    assert_eq!(
        shape(b"ab /efgh ijk"),
        (13, BTreeSet::from([18]), BTreeSet::from([14]))
    );
    assert_eq!(
        shape(b"a  /e gh ijk"),
        (13, BTreeSet::from([22]), BTreeSet::from([14]))
    );
    // A value whose bits repeat, whose forms coincide, has the prints of a value of letters.
    assert_eq!(lengths(b"UUUUUUUUUUUU"), lengths(b"abcdefghijkl"));
    assert_eq!(lengths(b"33333333333333"), lengths(b"abcdefghijklmn"));
    assert_eq!(lengths(b"UUUUUUUUUUUU"), lengths_of(12, 0, 0));
    // The same value under two handles has the same prints.
    let same = |name: &str| -> Vec<[u8; 16]> { tags(&handle(name), b"UUUUUUUUUUUU") };
    assert_eq!(same("invented/one"), same("invented/two"));
}

/// The tags of the prints of `value` under `handle`, in the order of the table.
fn tags(handle: &Handle, value: &[u8]) -> Vec<[u8; 16]> {
    Known::prints_of(&key(), handle, value)
        .unwrap()
        .iter()
        .map(|print| print.tag)
        .collect()
}

/// Values whose forms are the same bytes in places: a byte repeated, whose bits repeat every 2 or
/// 4 bits or not at all, two letters repeated, digits, letters, spaces, `%`, and bytes of no bit,
/// of every other bit and of every bit.
const COINCIDING: [&[u8]; 13] = [
    b"UUUUUUUUUUUU",
    b"UUUUUUUUUUUUU",
    b"33333333333333",
    b"DDDDDDDDDDDDDDD",
    b"wwwwwwwwwwwwwwwwwwww",
    b"abababababababab",
    b"012345678901",
    b"abcdefghijkl",
    b"            ",
    b"%%%%%%%%%%%%",
    &[0x00; 12],
    &[0xaa; 12],
    &[0xff; 12],
];

#[test]
fn no_two_tags_of_one_value_are_equal_where_its_forms_are_the_same_bytes() {
    for value in COINCIDING {
        assert!(forms::of(value).len() < Form::ALL.len(), "{value:?}");
        let tags = tags(&handle("invented/coinciding"), value);
        let distinct: BTreeSet<&[u8; 16]> = tags.iter().collect();
        assert_eq!(distinct.len(), Form::ALL.len(), "{value:?}");
    }
}

#[test]
fn every_form_of_a_value_whose_forms_coincide_is_found_once_at_each_place() {
    for value in COINCIDING {
        let token = handle("invented/coinciding");
        let matcher = matcher(&[(&token, value)]);
        let distinct = forms::of(value);
        for form in Form::ALL {
            let bytes = form.encode(value);
            let text = join(&[b"<", &bytes, b">"]);
            // Every place of every form of its own bytes, a shorter form inside a longer among
            // them.
            let mut expected: Vec<(usize, usize)> = distinct
                .iter()
                .flat_map(|(_, other)| {
                    places(&text, other)
                        .into_iter()
                        .map(|start| (start, start + other.len()))
                })
                .collect();
            expected.sort_unstable();
            let hits = matcher.hits(&text);
            // One hit at each place, though each form of the same bytes is found there.
            let found: Vec<(usize, usize)> = hits.iter().map(|hit| (hit.start, hit.end)).collect();
            assert_eq!(found, expected, "{value:?} {form:?}");
            // The hit names the first form in the table that is these bytes.
            let first = distinct
                .iter()
                .find(|(_, other)| **other == *bytes)
                .map(|(first, _)| *first)
                .unwrap();
            assert!(
                hits.contains(&Hit {
                    start: 1,
                    end: 1 + bytes.len(),
                    handle: token.clone(),
                    form: first,
                }),
                "{value:?} {form:?}: {hits:?}"
            );
        }
    }
}

/// The places in the table at which the tags of `one` and `other` are equal, after holding that
/// no tag of either is equal to a tag at another place, and that the tags at a place are equal
/// where the form at that place of the two is the same bytes and nowhere else.
fn equal_places(one: &[u8], other: &[u8]) -> Vec<u8> {
    let (left, right) = (
        tags(&handle("invented/one"), one),
        tags(&handle("invented/two"), other),
    );
    let mut equal = Vec::new();
    for ((place, form), (tag, other_tag)) in (0u8..).zip(Form::ALL).zip(left.iter().zip(&right)) {
        for (elsewhere, (left_tag, right_tag)) in (0u8..).zip(left.iter().zip(&right)) {
            if elsewhere != place {
                assert_ne!(tag, left_tag, "{one:?} at {place} and {elsewhere}");
                assert_ne!(
                    tag, right_tag,
                    "{one:?} at {place}, {other:?} at {elsewhere}"
                );
                assert_ne!(other_tag, right_tag, "{other:?} at {place} and {elsewhere}");
            }
        }
        let same_bytes = form.encode(one) == form.encode(other);
        assert_eq!(tag == other_tag, same_bytes, "{one:?} {other:?} {form:?}");
        if same_bytes {
            equal.push(place);
        }
    }
    equal
}

#[test]
fn two_values_have_equal_tags_only_at_a_place_where_a_form_is_the_same_bytes() {
    // One bit apart, in the last 4 bits, which the forms of base64 at offset 2 leave off.
    assert_eq!(equal_places(b"UUUUUUUUUUUU", b"UUUUUUUUUUU]"), vec![3, 6]);
    // Apart in the first 4 bits, which the forms of base64 at offset 1 leave off.
    assert_eq!(equal_places(b"abcdefghijkl", b"1bcdefghijkl"), vec![2, 5]);
    // A value whose bits repeat every 2 bits, and the same shifted by 2 bits: they are apart in
    // the last 2 bits, which the forms at offsets 1 and 2 leave off.
    assert_eq!(
        equal_places(b"UUUUUUUUUUUU", b"UUUUUUUUUUUW"),
        vec![2, 3, 5, 6]
    );
    // The same value: every place.
    assert_eq!(
        equal_places(b"UUUUUUUUUUUU", b"UUUUUUUUUUUU"),
        (0..13).collect::<Vec<u8>>()
    );
    // Apart in the bits that the window leaves off, the 6 highest of the first of the last 12
    // bytes and the 4 lowest of the last: the same anchor. These two are apart in the first 4
    // bits and the last 2 as well, which the forms at offset 1 leave off.
    let anchor = |value: &[u8; 12]| key().anchor(value);
    assert_eq!(anchor(b"abcdefghijkl"), anchor(b"qbcdefghijko"));
    assert_eq!(equal_places(b"abcdefghijkl", b"qbcdefghijko"), vec![2, 5]);
    // These two are apart in the fifth bit, which every form keeps: the anchor alone is the same.
    assert_eq!(anchor(b"abcdefghijkl"), anchor(b"ibcdefghijkl"));
    assert_eq!(
        equal_places(b"abcdefghijkl", b"ibcdefghijkl"),
        Vec::<u8>::new()
    );
}

#[test]
fn a_value_whose_bits_repeat_gives_the_span_of_one_whose_bits_do_not() {
    let token = handle("invented/repeating");
    let repeating: [&[u8]; 2] = [b"UUUUUUUUUUUU", &[0xaa; 12]];
    let not_repeating: [&[u8]; 3] = [b"abcdefghijkl", b"abababababab", b"qwertyuiopas"];
    // For a value of 12 bytes after 0, 1 and 2 bytes of a stream: its form at that offset, as
    // characters of the stream's encoding, and its span within `data:` and `;`, at the start of a
    // text before `;`, at the end of a text after `data:` that ends with the form, and in a text
    // of the form alone. The module doc names the first.
    let cases = [
        (0, (0, 16), [(2, 24), (0, 19), (2, 21), (0, 16)]),
        (1, (2, 17), [(4, 25), (0, 20), (4, 22), (0, 15)]),
        (2, (3, 18), [(5, 26), (0, 21), (5, 23), (0, 15)]),
    ];
    // The bytes around the value: zero bytes, and bytes of all ones, whose characters differ
    // between the alphabets. The bits of neither continue the repeat of a value that repeats.
    for fill in [0x00, 0xff] {
        for for_urls in [false, true] {
            for (before, (from, to), spans) in cases {
                let stream = |value: &[u8]| {
                    let stream = join(&[&[fill; 2][..before], value, &[fill; 3]]);
                    reference::base64(&stream, for_urls)
                };
                let form = reference::base64_decided(b"abcdefghijkl", before, for_urls);
                assert_eq!(places(&stream(b"abcdefghijkl"), &form), vec![from]);
                assert_eq!(from + form.len(), to);
                for value in repeating.into_iter().chain(not_repeating) {
                    let matcher = matcher(&[(&token, value)]);
                    let encoded = stream(value);
                    let texts = [
                        join(&[b"data:", &encoded, b";"]),
                        join(&[&encoded, b";"]),
                        join(&[b"data:", &encoded[..to]]),
                        encoded[from..to].to_vec(),
                    ];
                    for (text, span) in texts.iter().zip(spans) {
                        let case = format!(
                            "{value:?} after {before} bytes 0x{fill:02x}, for URLs {for_urls}, in {:?}",
                            String::from_utf8_lossy(text)
                        );
                        let found: Vec<(usize, usize)> = matcher
                            .find(text)
                            .iter()
                            .map(|span| (span.start, span.end))
                            .collect();
                        assert_eq!(found, vec![span], "{case}");
                        // The hits differ: a value whose bits repeat every 2 bits is found three
                        // times at byte 0, its forms at the three offsets, and at bytes 1 and 2
                        // once, where its forms at offsets 1 and 2 are the same bytes.
                        let hits = if before == 0 && repeating.contains(&value) {
                            3
                        } else {
                            1
                        };
                        assert_eq!(matcher.hits(text).len(), hits, "{case}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_span_reaches_further_where_the_bytes_beside_a_value_continue_its_repeat() {
    let token = handle("invented/continued");
    let other: &[u8] = b"abcdefghijkl";
    // Each value whose bits repeat every 2 bits, at byte 1 of a stream, after a byte whose last 2
    // bits and before a byte whose first 4 bits continue its repeat: `A` and `P` for
    // `UUUUUUUUUUUU`, 0x42 and 0xa0 for 0xaa.
    for (value, (continues_before, continues_after)) in [
        (&b"UUUUUUUUUUUU"[..], (b'A', b'P')),
        (&[0xaa; 12][..], (0x42, 0xa0)),
    ] {
        // `data:`, the base64 of the stream of `before`, the value, `after` and a zero byte, and
        // `;`, and the spans of the value in it.
        let found = |value: &[u8], before: u8, after: u8| {
            let stream = join(&[&[before], value, &[after, 0]]);
            let text = join(&[b"data:", &reference::base64(&stream, false), b";"]);
            let spans: Vec<(usize, usize)> = matcher(&[(&token, value)])
                .find(&text)
                .iter()
                .map(|span| (span.start, span.end))
                .collect();
            (text, spans)
        };
        // Bytes that continue it on neither side: its form at offset 1 is characters 7 to 22, and
        // its span is that of `abcdefghijkl`, 3 characters further on each side.
        assert_eq!(found(value, 0, 0).1, vec![(4, 25)], "{value:?}");
        // A byte that continues it before, after or on both sides: the span reaches a character
        // further on that side, where that of `abcdefghijkl` between the same bytes does not.
        let continued = [
            ((continues_before, 0), (3, 25)),
            ((0, continues_after), (4, 26)),
            ((continues_before, continues_after), (3, 26)),
        ];
        for ((before, after), span) in continued {
            assert_eq!(found(value, before, after).1, vec![span], "{value:?}");
            assert_eq!(found(other, before, after).1, vec![(4, 25)], "{value:?}");
        }
        // No print can close it: the text there holds the form of the value at offset 0 a
        // character before and a character after its form at offset 1, the bytes of a form of
        // the value, which the matcher finds wherever they are.
        let (text, _) = found(value, continues_before, continues_after);
        let at = |offset: usize| places(&text, &reference::base64_decided(value, offset, false));
        assert_eq!(at(1), vec![6, 7, 8], "{value:?}");
        assert_eq!(at(0), vec![6, 7], "{value:?}");
    }
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn the_prints_follow_from_the_length_the_escapes_and_the_spaces(
        value in proptest::collection::vec(any::<u8>(), MIN_LEN..40),
    ) {
        let unreserved = |byte: &&u8| byte.is_ascii_alphanumeric() || b"-._~".contains(*byte);
        let escaped = value.iter().filter(|byte| !unreserved(byte)).count();
        let spaces = value.iter().filter(|&&byte| byte == b' ').count();
        prop_assert_eq!(lengths(&value), lengths_of(value.len(), escaped, spaces));
    }

    #[test]
    fn two_values_share_a_tag_only_at_a_place_where_a_form_is_the_same_bytes(
        (value, other) in pairs(),
        form in proptest::sample::select(Form::ALL.to_vec()),
    ) {
        // No tag of either is equal to another of either at another place.
        equal_places(&value, &other);
        // And every form of the value is found.
        let token = handle("invented/paired");
        let bytes = form.encode(&value);
        let text = join(&[b"<", &bytes, b">"]);
        let hits = matcher(&[(&token, &value)]).hits(&text);
        prop_assert!(
            hits.iter()
                .any(|hit| (hit.start, hit.end, &hit.handle) == (1, 1 + bytes.len(), &token)),
            "{:?} {:?}: {:?}", value, form, hits
        );
    }
}

/// The bytes of a value of letters, digits and the bytes that a URL encoder keeps, with a space and
/// `%`: its forms of URL-encoding are often its plain form.
const KEPT: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-._~ %";

/// A value, often one whose forms are the same bytes in places, and a second value: the same, one
/// bit apart, often in the bits at its ends that forms of base64 leave off, or the same shifted by
/// 2 or 4 bits.
fn pairs() -> impl Strategy<Value = (Vec<u8>, Vec<u8>)> {
    let value = prop_oneof![
        proptest::collection::vec(any::<u8>(), MIN_LEN..40),
        proptest::collection::vec(proptest::sample::select(KEPT.to_vec()), MIN_LEN..40),
        (any::<u8>(), MIN_LEN..40).prop_map(|(byte, len)| vec![byte; len]),
        (any::<[u8; 2]>(), MIN_LEN / 2..20).prop_map(|(pair, count)| pair.repeat(count)),
    ];
    (
        value,
        0..5u8,
        any::<prop::sample::Index>(),
        any::<bool>(),
        any::<u8>(),
    )
        .prop_map(|(value, how, which, four, fill)| {
            let bits = value.len() * 8;
            let ends = [0, 1, 2, 3, bits - 4, bits - 3, bits - 2, bits - 1];
            let by = if four { 4 } else { 2 };
            let other = match how {
                0 => value.clone(),
                1 => flipped(&value, which.index(bits)),
                2 => flipped(&value, *which.get(&ends)),
                3 => shifted(&value, by, true, fill),
                _ => shifted(&value, by, false, fill),
            };
            (value, other)
        })
}

/// `value` with its bit `at` flipped, counted from the highest bit of its first byte.
fn flipped(value: &[u8], at: usize) -> Vec<u8> {
    let mut other = value.to_vec();
    other[at / 8] ^= 0x80 >> (at % 8);
    other
}

/// `value` with its bits moved by `by` bits, toward its start where `left`, and the bits of `fill`
/// in the room that they leave.
fn shifted(value: &[u8], by: usize, left: bool, fill: u8) -> Vec<u8> {
    let bits = value.len() * 8;
    let bit = |at: usize| (value[at / 8] >> (7 - at % 8)) & 1;
    let mut other = vec![0u8; value.len()];
    for at in 0..bits {
        let from = if left {
            Some(at + by)
        } else {
            at.checked_sub(by)
        };
        let set = match from {
            Some(from) if from < bits => bit(from),
            _ => (fill >> (at % 8)) & 1,
        };
        other[at / 8] |= set << (7 - at % 8);
    }
    other
}

/// The HMACs that a pass over a megabyte takes where no value is: the false positives of the
/// anchor, with a hundred values of 16 to 48 bytes, in a text of words, of hexadecimal digits and
/// of base64. They are counted, not timed.
#[test]
fn the_anchor_lets_few_windows_through_to_a_tag() {
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % u64::try_from(below).unwrap()).unwrap()
    };
    let value_bytes: &[u8] =
        b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 /+=?&\xab\xcd\xef\xff";
    let values: Vec<(Handle, Vec<u8>)> = (0..100)
        .map(|n| {
            let len = 16 + next(33);
            let value = (0..len)
                .map(|_| value_bytes[next(value_bytes.len())])
                .collect();
            (handle(&format!("rate/value-{n:03}")), value)
        })
        .collect();
    let pairs: Vec<(&Handle, &[u8])> = values.iter().map(|(h, v)| (h, v.as_slice())).collect();
    let matcher = matcher(&pairs);
    for (kind, bytes) in [
        ("words", &b"abcdefghijklmnopqrstuvwxyz      .,\n"[..]),
        ("hexadecimal", b"0123456789abcdef"),
        (
            "base64",
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/",
        ),
    ] {
        let text: Vec<u8> = (0..1 << 20).map(|_| bytes[next(bytes.len())]).collect();
        watch::tags();
        assert_eq!(matcher.find(&text), Vec::new(), "{kind}");
        let tags = watch::tags();
        println!("{kind}: {tags} HMACs in a megabyte with no value in it");
        // The rate that the module doc states. The bitmap alone would let through 256 times more.
        assert!(tags < 100, "{kind}: {tags} HMACs in a megabyte");
    }
}
