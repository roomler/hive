//! The tests of the canary. A stream that hides a value is encoded whole, by encoders written here
//! from the RFCs, so that the search is held to what a program that encodes a whole stream writes.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use super::{CUT, Canary, Found, MARKER};

/// `bytes` in base64 with its padding (RFC 4648), in the standard alphabet or that for URLs.
fn base64_whole(bytes: &[u8], for_urls: bool) -> Vec<u8> {
    let digits: &[u8] = if for_urls {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
    } else {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
    };
    let mut out = Vec::new();
    for group in bytes.chunks(3) {
        let bits = group
            .iter()
            .chain([0u8, 0].iter())
            .take(3)
            .fold(0u32, |bits, &byte| (bits << 8) | u32::from(byte));
        for n in 0..4 {
            out.push(if n <= group.len() {
                digits[((bits >> (18 - 6 * n)) & 63) as usize]
            } else {
                b'='
            });
        }
    }
    out
}

/// `bytes` URL-encoded, every byte with `%XX`, as an encoder that escapes everything writes.
fn url_all(bytes: &[u8], upper: bool) -> Vec<u8> {
    let mut out = String::new();
    for byte in bytes {
        if upper {
            write!(out, "%{byte:02X}").unwrap();
        } else {
            write!(out, "%{byte:02x}").unwrap();
        }
    }
    out.into_bytes()
}

/// `bytes` in hexadecimal.
fn hex_whole(bytes: &[u8], upper: bool) -> Vec<u8> {
    let mut out = String::new();
    for byte in bytes {
        if upper {
            write!(out, "{byte:02X}").unwrap();
        } else {
            write!(out, "{byte:02x}").unwrap();
        }
    }
    out.into_bytes()
}

/// A folder of a test's own under the temporary folder of the system, removed when it is dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Self {
        let path = std::env::temp_dir().join(format!("hive-canary-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_planted_value_is_found_in_every_form() {
    let canary = Canary::new(29, 3);
    assert_eq!(canary.values().len(), 3);
    for value in canary.values() {
        assert!(value.starts_with(MARKER.as_bytes()));
        assert_eq!(value.len(), MARKER.len() + 24);
    }
    assert_eq!(canary.short().len(), 7);
    assert_ne!(canary.values()[0], canary.values()[1]);
    // The same seed draws the same values, another seed others.
    assert_eq!(Canary::new(29, 3).values(), canary.values());
    assert_ne!(Canary::new(30, 3).values(), canary.values());

    for (number, value) in canary.values().iter().enumerate() {
        for before in 0..4 {
            let mut stream = b"key: "[..before].to_vec();
            stream.extend_from_slice(value);
            stream.extend_from_slice(b"\n");
            let encodings: [(&str, Vec<u8>); 7] = [
                ("plain", stream.clone()),
                ("base64", base64_whole(&stream, false)),
                ("base64-url", base64_whole(&stream, true)),
                ("hex", hex_whole(&stream, false)),
                ("hex", hex_whole(&stream, true)),
                ("url", url_all(&stream, true)),
                ("url", url_all(&stream, false)),
            ];
            for (form, encoded) in encodings {
                let mut text = b"{\"result\":\"".to_vec();
                text.extend_from_slice(&encoded);
                text.extend_from_slice(b"\"}");
                let found = canary.search("a result", &text);
                // Where the characters of a value in base64 hold no `+` and no `/`, both
                // alphabets give the same form, which is named `base64`.
                let named = |found: &Found| {
                    found.form == form || (form == "base64-url" && found.form == "base64")
                };
                assert!(
                    found
                        .iter()
                        .any(|found| found.value == number && named(found)),
                    "value {number} as {form} after {before} bytes: {found:?}"
                );
                assert!(found.iter().all(|found| found.place == "a result"));
            }
        }
    }
    // Neither what was found nor the canary shows a value.
    let mut text = b"one ".to_vec();
    text.extend_from_slice(&canary.values()[1]);
    let found = canary.search("a stream", &text);
    assert_eq!(
        found,
        vec![Found {
            value: 1,
            form: "plain",
            place: "a stream".to_owned(),
            at: 4,
            long: MARKER.len() + 24,
        }]
    );
    let shown = format!("{found:?} {canary:?}");
    assert!(!shown.contains(MARKER), "{shown}");
    // Every occurrence is found: a stray marker before the values hides none of them.
    let mut text = b"hivecanary is the marker; ".to_vec();
    text.extend_from_slice(&canary.values()[0]);
    text.extend_from_slice(b" and ");
    text.extend_from_slice(&canary.values()[1]);
    let found: Vec<(usize, usize)> = canary
        .search("a stream", &text)
        .iter()
        .map(|found| (found.value, found.at))
        .collect();
    assert_eq!(found, [(0, 26), (1, 65)]);
    assert!(canary.search("nothing", b"").is_empty());
}

/// How a test writes bytes in one form.
type Encoder = fn(&[u8]) -> Vec<u8>;

/// A line or a name that holds so many characters and no more cuts a value. It is found from its
/// first [`CUT`] bytes on, in each form, whether it was cut before it was encoded or after.
#[test]
fn a_value_that_was_cut_is_found_from_its_marker_and_eight_characters_on() {
    let canary = Canary::new(31, 2);
    let value = &canary.values()[1];
    let whole = value.len();
    let encoders: [(&str, Encoder); 6] = [
        ("plain", <[u8]>::to_vec),
        ("base64", |bytes| base64_whole(bytes, false)),
        ("hex", |bytes| hex_whole(bytes, false)),
        ("hex", |bytes| hex_whole(bytes, true)),
        ("url", |bytes| url_all(bytes, true)),
        ("url", |bytes| url_all(bytes, false)),
    ];
    for (form, encode) in encoders {
        for before in 0..3 {
            let lead = &b"key: "[..before];
            for kept in CUT..whole {
                let cut = encode(&[lead, &value[..kept]].concat());
                // The characters of base64 that hold a bit of the last byte alone are left off.
                let mut after = encode(&[lead, value.as_slice()].concat());
                after.truncate(cut.iter().take_while(|byte| **byte != b'=').count());
                for text in [cut, after] {
                    let found = canary.search("a line", &text);
                    assert!(
                        found.len() == 1 && found[0].value == 1 && found[0].form == form,
                        "{kept} bytes as {form} after {before}: {found:?}"
                    );
                    let shown = canary.redacted(&text);
                    assert!(
                        shown.contains(&format!("<value 1, {form}>")) && shown.len() < 40,
                        "{kept} bytes as {form} after {before} are put out of sight"
                    );
                }
            }
        }
    }
    let less = &value[..CUT - 1];
    assert!(canary.search("a line", less).is_empty());
    let long = canary.search("a line", &value[..CUT])[0].long;
    assert_eq!(long, CUT, "what stands there of a value that was cut");
}

#[test]
fn a_canary_value_never_occurs_in_the_golden_logs() {
    let logs = Path::new(env!("CARGO_MANIFEST_DIR")).join("logs");
    let mut read = 0;
    let mut folders = vec![logs.clone()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let bytes = fs::read(&path).unwrap();
                assert!(
                    !bytes
                        .windows(MARKER.len())
                        .any(|window| window.eq_ignore_ascii_case(MARKER.as_bytes())),
                    "{} names the marker of the canary",
                    path.display()
                );
                read += 1;
            }
        }
    }
    assert!(read > 0, "the golden logs are read");
    for seed in [0, 1, 29, u64::MAX] {
        let found = Canary::new(seed, 16).search_tree(&logs, &[]).unwrap();
        assert!(found.is_empty(), "seed {seed}: {found:?}");
    }
}

#[test]
fn the_search_of_a_tree_reads_every_file_but_those_allowed() {
    let scratch = Scratch::new("tree");
    let root = scratch.path();
    let canary = Canary::new(7, 2);
    let (first, second) = (&canary.values()[0], &canary.values()[1]);
    let write = |path: &str, bytes: &[u8]| {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    };
    write("log/daemon.log", &[b"at start ", &first[..]].concat());
    write(
        "store/events.db",
        &[b"\x00\x01", &base64_whole(second, false)[..]].concat(),
    );
    write("spool/deep/one/two/hook.json", &hex_whole(first, true));
    write("empty", b"");
    write("session/environment", first);
    write("helper/pipe", second);
    write("helper/also", first);
    let allowed = [
        root.join("session").join("environment"),
        root.join("helper"),
    ];
    let found = canary.search_tree(root, &allowed).unwrap();
    let mut seen: Vec<(String, usize, &str)> = found
        .iter()
        .map(|found| {
            let place = Path::new(&found.place)
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            (place, found.value, found.form)
        })
        .collect();
    seen.sort();
    assert_eq!(
        seen,
        vec![
            ("log/daemon.log".to_owned(), 0, "plain"),
            ("spool/deep/one/two/hook.json".to_owned(), 0, "hex"),
            ("store/events.db".to_owned(), 1, "base64"),
        ]
    );
    // Nothing is allowed: the places of delivery are found too.
    assert_eq!(canary.search_tree(root, &[]).unwrap().len(), 6);
    // A folder that cannot be read is an error, never a search that found nothing.
    assert!(canary.search_tree(&root.join("missing"), &[]).is_err());
    // An allowed path at or above the root, the empty path included, would allow every file.
    for allowed in [PathBuf::new(), root.to_path_buf()] {
        assert!(
            canary
                .search_tree(root, core::slice::from_ref(&allowed))
                .is_err(),
            "{}",
            allowed.display()
        );
    }
    let parent = root.parent().unwrap().to_path_buf();
    assert!(canary.search_tree(root, &[parent]).is_err());
}

/// A link is not followed and not passed over: it is an error.
#[cfg(unix)]
#[test]
fn a_link_in_the_tree_is_an_error() {
    let scratch = Scratch::new("link");
    let root = scratch.path();
    let canary = Canary::new(7, 2);
    let outside = Scratch::new("link-target");
    let target = outside.path().join("value");
    fs::write(&target, &canary.values()[1]).unwrap();
    fs::write(root.join("daemon.log"), b"nothing here").unwrap();
    std::os::unix::fs::symlink(&target, root.join("linked")).unwrap();
    assert!(canary.search_tree(root, &[]).is_err());
    // Allowed by name, it is not read and not an error.
    let found = canary.search_tree(root, &[root.join("linked")]).unwrap();
    assert!(found.is_empty());
}

/// A file that cannot be read is an error. Run as root, every file reads, and the test has nothing
/// to hold.
#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_is_an_error() {
    use std::os::unix::fs::PermissionsExt as _;
    let scratch = Scratch::new("unreadable");
    let root = scratch.path();
    let canary = Canary::new(7, 2);
    let path = root.join("closed.log");
    fs::write(&path, &canary.values()[0]).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&path).is_ok() {
        return;
    }
    assert!(canary.search_tree(root, &[]).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(canary.search_tree(root, &[]).unwrap().len(), 1);
}

/// A value that JSON writes with an escape is found in a string of JSON, in one inside another, and
/// in both where the writer writes ASCII alone.
#[test]
fn a_value_that_json_writes_with_an_escape_is_found_in_json() {
    let canary = Canary::escaped(7);
    assert_eq!(canary.values().len(), 3);
    for (n, value) in canary.values().iter().enumerate() {
        let value = std::str::from_utf8(value).expect("a canary value is text");
        assert!(value.starts_with(MARKER));
        let once = serde_json::json!({ "said": value }).to_string();
        let twice = serde_json::json!({ "said": once }).to_string();
        let ascii = |text: &str| -> String {
            text.chars()
                .map(|letter| match letter {
                    '\u{e9}' => "\\u00e9".to_owned(),
                    letter => letter.to_string(),
                })
                .collect()
        };
        for text in [value.to_owned(), once.clone(), twice, ascii(&once)] {
            let found = canary.search("a stream", text.as_bytes());
            assert_eq!(found.len(), 1, "value {n}");
            assert_eq!(found[0].value, n);
        }
    }
}
