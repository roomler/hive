//! What stands beside a find and says that it is none: how often drawn signs hold a secret of each form, by
//! calculation and in drawn texts, and the id of a key in a signed link.

use super::*;
use crate::sanitizer::patterns::shipped::{BY_CHANCE, ENDS, SHIPPED};

const USUAL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const OF_ADDRESSES: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// The signs of the texts for which a chance is told: 64 MiB.
const SIGNS: u32 = 64 << 20;

/// `length` signs, each one of the 16 or 64 of `alphabet`, always the same ones for one `seed`.
fn by_chance(seed: u64, alphabet: &[u8], length: usize) -> Vec<u8> {
    let mut state = seed;
    let mut left = 0;
    let mut drawn = 0_u64;
    let signs = (0..length).map(|_| {
        if left == 0 {
            // SplitMix64.
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            drawn = (state ^ state >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            drawn = (drawn ^ drawn >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
            drawn ^= drawn >> 31;
            left = 10;
        }
        let sign = alphabet[usize::try_from(drawn & 63).unwrap_or_default() % alphabet.len()];
        drawn >>= 6;
        left -= 1;
        sign
    });
    signs.collect()
}

/// `text` in lines of `length` signs.
fn in_lines(text: &[u8], length: usize) -> Vec<u8> {
    text.chunks(length).collect::<Vec<_>>().join(&b'\n')
}

/// How often each form is found in 64 MiB of drawn base64, where nothing but a letter or a digit right before it speaks
/// against it. So a form that comes with a beginning which is as short belongs into the list as well.
#[test]
fn the_forms_that_base64_holds_by_chance_are_those_of_the_list() {
    let forms = SHIPPED.iter().flat_map(|shipped| shipped.forms);
    let mut listed = 0;
    for form in forms {
        let read: Form = form.parse().expect("a form");
        let found = |alphabet| {
            // One sign in 32 is neither a letter nor a digit, and what begins behind one of the others is passed over.
            f64::from(SIGNS) * read.chance(alphabet) / 32.0
        };
        let found = found(USUAL).max(found(OF_ADDRESSES));
        let is_an_id = form.ends_with("IA[A-Z2-7]{16}");
        if BY_CHANCE.contains(form) {
            listed += 1;
        }
        if is_an_id {
            // What says so of these are fonts, and no calculation.
            assert!(BY_CHANCE.contains(form) && found < 0.001, "{form}");
        } else if BY_CHANCE.contains(form) {
            assert!(found > 0.1, "{form} is found {found} times");
        } else {
            assert!(found < 0.2, "{form} is found {found} times");
        }
        // No digit of a hash begins one.
        assert!(read.chance(HEX) == 0.0, "{form}");
    }
    assert_eq!(listed, BY_CHANCE.len(), "each is a form that ships");
    assert!(ENDS.iter().all(|form| BY_CHANCE.contains(form)));
    // What no form writes is found by a sign that no base64 has: a space, a point, a colon or an equals sign.
    for text in [USUAL, OF_ADDRESSES] {
        assert!(!text.iter().any(|sign| b" .:=".contains(sign)));
    }
}

/// 64 MiB of each writing in which a file or a sum comes. The same texts hold thirteen finds where nothing
/// beside them is asked.
#[test]
fn drawn_signs_hold_no_secret() {
    let patterns = Patterns::new([]);
    let as_added = with(["cio[A-Za-z0-9]{32}".to_owned()]);
    let mut of_a_person = 0;
    let mut found: Vec<String> = Vec::new();
    for part in 0..64 {
        let usual = by_chance(part, USUAL, 1 << 20);
        let texts = [
            // An image, an archive or a font in a page.
            usual.clone(),
            // As `base64` and a mail break it, and as PEM does.
            in_lines(&usual, 76),
            in_lines(&usual, 64),
            // The sums of a lock file.
            in_lines(&usual, 86),
            by_chance(part, OF_ADDRESSES, 1 << 20),
            by_chance(part, HEX, 1 << 20),
        ];
        for (nth, text) in texts.iter().enumerate() {
            let hits = patterns.find(text);
            found.extend(hits.iter().map(|hit| format!("{:?} in {nth}", hit.secret)));
        }
        of_a_person += as_added.find(&usual).len();
    }
    assert_eq!(found, Vec::<String>::new());
    // A form of the person is found as it is written, in the middle of a word too.
    assert!(of_a_person > 60, "{of_a_person}");
}

/// A key beside which a long row of base64 stands is a part of it, and one beside anything else is found.
#[test]
fn a_key_in_the_midst_of_a_long_row_of_base64_is_none() {
    let row = |alphabet, length| {
        let row = by_chance(3, alphabet, length);
        String::from_utf8(row).expect("a text")
    };
    for (name, key) in [
        ("cargo-token", format!("cio{}", letters(32))),
        ("huggingface-token", format!("hf_{}", letters(34))),
        ("openai-key", format!("sk-{}", letters(48))),
        ("google-api-key", format!("AIza{}", letters(35))),
        ("aws-access-key", format!("AKIA{}", drawn(BIG, 16))),
        ("aws-access-key", format!("ASIA{}", drawn(BIG, 16))),
    ] {
        let is = looks(name);
        for (alphabet, two) in [(USUAL, ["+", "/"]), (OF_ADDRESSES, ["-", "_"])] {
            // No row of the usual alphabet holds a key with a sign of the other one.
            let can_be = key.bytes().all(|sign| alphabet.contains(&sign));
            for sign in two {
                // With the two signs between them the first three rows are 128 signs, and the last three 127.
                for (before, behind, is_long) in [
                    (0, 126, true),
                    (63, 63, true),
                    (126, 0, true),
                    (900, 900, true),
                    (0, 125, false),
                    (62, 63, false),
                    (125, 0, false),
                ] {
                    let text = [row(alphabet, before), key.clone(), row(alphabet, behind)];
                    let is_found = masked(&text.join(sign)).contains(&is);
                    let is_none = is_long && can_be;
                    assert_eq!(is_found, !is_none, "{name} {before} {behind}");
                }
            }
        }
        let long = "a-part-of-the-path/and_another/".repeat(9);
        for (before, behind) in [
            // Words of one kind of letters, a path, and a line between two parts of a text.
            (long.as_str(), ""),
            ("/srv/", &format!("/{long}")),
            (&"-".repeat(300), &"-".repeat(300)),
            (&"A/".repeat(300), ""),
            // A row that is ended before the key begins, and one that begins behind it.
            (&(row(USUAL, 400) + "="), ""),
            (&(row(USUAL, 400) + "\n"), ""),
            (&(row(OF_ADDRESSES, 400) + "."), ""),
            ("token=", &("&of=".to_owned() + &row(USUAL, 400))),
        ] {
            let text = format!("{before}{key}{behind}");
            let now = format!("{before}{is}{behind}");
            assert_eq!(masked(&text), now, "{name}");
        }
    }
}

/// A long row in which capitals, small letters or digits are wanting is none of base64, but a path or a name in words. One
/// that has them all is told from it by nothing.
#[test]
fn a_long_row_without_one_kind_of_sign_hides_no_key() {
    let key = format!("AIza{}", letters(35));
    let is = looks("google-api-key");
    for (words, hides) in [
        ("srv/pears/2026/", false),
        ("SRV/PEARS/2026/", false),
        ("Users/Shared/Pears/", false),
        ("Users/Shared/Pears2026/", true),
    ] {
        let row = words.repeat(200 / words.len() + 1);
        let now = if hides { &key } else { &is };
        assert_eq!(masked(&format!("/{row}{key}")), format!("/{row}{now}"));
        assert_eq!(masked(&format!("{key}/{row}")), format!("{now}/{row}"));
    }
}

/// A token of Cargo is as long as its form, so one with a letter or a digit right behind it is a part of something
/// longer where the signs beside it are those of base64, as in a line of it that is too short to be told by its length.
/// What a command prints right behind a file without a line end is none.
#[test]
fn a_token_that_goes_on_behind_its_form_is_none() {
    let key = format!("cio{}", letters(32));
    let is = looks("cargo-token");
    let row = "QUJDx9+aGk/bG8wMTIzNDU2Nzg5";
    for goes_on in ["a", "Z", "7"] {
        for (before, behind, is_none) in [
            ("", &row[..23], true),
            ("", &row[..22], false),
            ("QUJDx9+aGk/bG8+", &row[..8], true),
            ("QUJDx9+aGk/bG8+", &row[..7], false),
            // A path and words, which no base64 are.
            ("", "srv/of/the/pears/and/the/apples", false),
        ] {
            let text = |key: &str| format!("{before}{key}{goes_on}{behind}");
            let now = if is_none { text(&key) } else { text(&is) };
            assert_eq!(masked(&text(&key)), now);
        }
    }
    // Two files without a line end, of which the second is found once the first gave way, and what a command prints behind
    // one.
    assert_eq!(masked(&format!("{key}{key}")), format!("{is}{is}"));
    for behind in ["ok", "Cargo.lock\nsrc\n", "1", "The token of Cargo"] {
        assert_eq!(masked(&format!("{key}{behind}")), format!("{is}{behind}"));
    }
    for ends in [
        "+QUJD", "/", "_", "-old", "=", "\"", "\\n", "\n7", "%0A", ".", "é",
    ] {
        assert_eq!(
            masked(&format!("token={key}{ends}")),
            format!("token={is}{ends}")
        );
    }
    // Of the others some are longer than their form.
    for key in [
        format!("sk-{}", letters(60)),
        format!("npm_{}", letters(40)),
    ] {
        assert!(masked(&key).starts_with("[masked: looks like "));
    }
}

/// The id of a key of AWS, and a link that it signed, in each writing.
fn id() -> String {
    format!("AKIA{}", drawn(BIG, 16))
}

fn links() -> Vec<String> {
    let id = id();
    let signature = drawn(HEX, 64);
    let ends =
        format!("&X-Amz-Date=20260102T030405Z&X-Amz-Expires=900&X-Amz-Signature={signature}");
    let begins = "https://pears.s3.example/a.zip?X-Amz-Algorithm=AWS4-HMAC-SHA256";
    let scope = "20260102/eu-west-1/s3/aws4_request";
    let escaped = scope.replace('/', "%2F");
    let small = scope.replace('/', "%2f");
    let of_php = scope.replace('/', "\\/");
    let session = format!("ASIA{}", &id[4..]);
    vec![
        format!("{begins}&X-Amz-Credential={id}%2F{escaped}{ends}"),
        format!("{begins}&X-Amz-Credential={session}%2f{small}{ends}"),
        format!("{begins}&X-Amz-Credential={id}/{scope}{ends}"),
        format!("{{\"url\":\"{begins}&X-Amz-Credential={id}\\/{of_php}{ends}\"}}"),
        format!("{{\"url\":\"{begins}\\u0026X-Amz-Credential\\u003d{id}\\u002F{escaped}\"}}"),
        format!(
            "curl -F \"X-Amz-Credential={id}/{scope}\" -F file=@a.zip https://pears.s3.example/"
        ),
        format!("curl -F x-amz-credential={id}/{scope} -F file=@a.zip https://pears.s3.example/"),
        // The link as a setting of another one.
        format!(
            "https://db.example/?of=https%3A%2F%2Fpears.s3.example%2Fa%3FX-Amz-Credential%3D{id}%252F{}%26a%3Db",
            scope.replace('/', "%252F")
        ),
        // As links were signed before.
        format!(
            "https://pears.s3.example/a?AWSAccessKeyId={id}&Expires=1767312000&Signature=aB3%2Bd%3D"
        ),
        format!(
            "https://pears.s3.example/a?Signature=aB3%2Bd%3D&Expires=1767312000&AWSAccessKeyId={id}"
        ),
        format!(
            "<a href=\"https://pears.s3.example/a?AWSAccessKeyId={id}&amp;Expires=1&amp;Signature=aB3\">"
        ),
    ]
}

/// The id says who signed a link and opens nothing without the secret key, so the link goes on whole.
#[test]
fn the_id_of_a_key_passes_in_a_link_that_it_signed() {
    for link in links() {
        assert_eq!(masked(&link), link);
        let mut text = link;
        for depth in 1..=3 {
            text = serde_json::json!({ "link": text, "n": [1] }).to_string();
            assert_eq!(masked(&text), text, "depth {depth}");
        }
    }
}

/// Everywhere else the id is found, beside such a link too, and so is the secret key.
#[test]
fn the_id_of_a_key_is_found_everywhere_else() {
    let id = id();
    let is = looks("aws-access-key");
    let scope = "20260102/eu-west-1/s3/aws4_request";
    let far = "a".repeat(600);
    for text in [
        "AWS_ACCESS_KEY_ID=<>".to_owned(),
        "aws_access_key_id = <>".into(),
        "\"AccessKeyId\": \"<>\"".into(),
        // The name of the setting without the day behind the id, and the day without the name.
        "X-Amz-Credential=<>".into(),
        "X-Amz-Credential=<>&X-Amz-Date=20260102".into(),
        "X-Amz-Credential=<>/2026010".into(),
        "X-Amz-Credential=<>/eu-west-1/20260102".into(),
        "X-Amz-Credential=<>u002F20260102".into(),
        format!("X-Amz-Credential: <>/{scope}"),
        format!("X-Amz-Credential= <>/{scope}"),
        format!("AWS4-HMAC-SHA256 Credential=<>/{scope}, SignedHeaders=host"),
        format!("<>/{scope}"),
        // The older name without a signature in the same link.
        "https://pears.s3.example/a?AWSAccessKeyId=<>&Expires=1".into(),
        "https://pears.s3.example/a?AWSAccessKeyId=<> and &Signature=aB3".into(),
        "[\"https://pears.s3.example/a?AWSAccessKeyId=<>\",\"?a=b&Signature=aB3\"]".into(),
        "['/a?Signature=aB3&a=b','?AWSAccessKeyId=<>']".into(),
        "https://pears.s3.example/a?AWSAccessKeyId=<>&TheSignature=aB3".into(),
        "AWSAccessKeyId=<>&Signature=aB3".into(),
        format!("https://pears.s3.example/a?AWSAccessKeyId=<>&a={far}&Signature=aB3"),
    ] {
        let came = text.replace("<>", &id);
        assert_eq!(masked(&came), text.replace("<>", &is));
    }
    // A key of another kind in the place of the id is no id.
    let other = format!("ghp_{}", letters(36));
    let text =
        |key: &str| format!("a?X-Amz-Credential={key}/{scope}&AWSAccessKeyId={key}&Signature=aB3");
    assert_eq!(masked(&text(&other)), text(&looks("github-token")));
    let secret = letters(40);
    for link in links() {
        let text = |id: &str, secret: &str| {
            format!("{link}\nAWS_ACCESS_KEY_ID={id}\nAWS_SECRET_ACCESS_KEY={secret}\n")
        };
        assert_eq!(
            masked(&text(&id, &secret)),
            text(&is, &looks("aws-secret-key"))
        );
    }
}

/// A text that is made of such names and ids takes no more than its bounds.
#[test]
fn a_made_text_of_ids_and_keys_is_read_in_few_steps() {
    let patterns = Patterns::new([]);
    let id = id();
    for text in [
        format!("&AWSAccessKeyId={id}"),
        format!("X-Amz-Credential={id}/20260102"),
        format!("/cio{}", letters(32)),
        format!("-hf_{}", letters(34)),
        "-sk-".to_owned() + &letters(48),
        "AIza".into(),
    ] {
        let text = text.repeat((64 << 10) / text.len());
        steps::within(96 * text.len(), || patterns.find(text.as_bytes()));
    }
}
