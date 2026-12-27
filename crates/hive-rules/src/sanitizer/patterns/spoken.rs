//! The patterns that a form does not write: a block of a private key, a signed token, the name and the
//! password behind `Basic`, and a connection string with a password in it.
//!
//! Each of them is asked at a place where a text holds what it begins with, and answers with the bytes
//! to be masked, or with nothing. Each reads as far as its bound and no further.

use std::ops::Range;

use hive_core::handle::Handle;

#[cfg(test)]
use super::super::steps;

/// The most bytes of a block of a private key, from its first line to its last. A key of RSA of 16384
/// bits takes 13 KB, and one of OpenPGP with many subkeys and names takes some times as much.
pub(super) const KEY: usize = 64 * 1024;

/// The most signs of a name with its password in base64.
pub(super) const BASIC_SIGNS: usize = 400;

/// The most bytes of one of the three parts of a signed token.
pub(super) const TOKEN: usize = 4 * 1024;

/// The most bytes of the name of a user, of a password and of the scheme of an address, and how far the
/// other settings of a connection string are looked for.
pub(super) const WORD: usize = 256;

/// The fewest signs in a row that are taken for a part of a key or for a token.
const RUN: usize = 24;

/// The fewest signs of a user behind `Basic` that are taken for a key, where next to nothing stands as its
/// password.
const USER: usize = 20;

/// The fewest signs of a row behind `Basic` that is a secret for the name of its header alone.
const ROW: usize = 16;

/// How far before `Basic` the name of the header is looked for.
const HEADER: usize = 40;

/// The fewest signs of a password. A shorter one says too little of itself, as a value of the vault that is
/// too short to be looked for does.
const PASSWORD: usize = 6;

/// What a block of a private key begins with.
pub(super) const KEY_BEGINS: &[u8] = b"-----BEGIN ";

/// The words behind which a name and its password stand in base64.
pub(super) const BASIC: [&[u8]; 3] = [b"Basic ", b"basic ", b"BASIC "];

/// What a signed token begins with: a brace and a quotation mark, in base64.
pub(super) const TOKEN_BEGINS: &[u8] = b"eyJ";

/// What stands between the scheme of an address and the rest of it.
pub(super) const ADDRESS: &[u8] = b"://";

/// The block of a private key that begins at `at`, as PEM and OpenPGP write one.
///
/// It goes from its first line to its last, whatever stands before each line, such as its number.
/// Where the last line is missing, as in the first lines of a file, it goes as far as its lines read
/// as lines of a key. A block without a key in it is none: a program that looks for the first line of
/// one holds that line as well.
pub(super) fn private_key(text: &[u8], at: usize) -> Option<Range<usize>> {
    let block = &text[at..text.len().min(at + KEY)];
    // No block reaches into the next one.
    let next = place_of(&block[KEY_BEGINS.len()..], KEY_BEGINS);
    let block = &block[..next.map_or(block.len(), |next| KEY_BEGINS.len() + next)];
    #[cfg(test)]
    steps::count(block.len());
    let name = &block[KEY_BEGINS.len()..];
    let names = name.iter().take(40).position(|&byte| byte == b'-')?;
    let (name, rest) = name.split_at(names);
    let private = name.ends_with(b"PRIVATE KEY") || name.ends_with(b"PRIVATE KEY BLOCK");
    if !private || !rest.starts_with(b"-----") {
        return None;
    }
    let first = KEY_BEGINS.len() + names + b"-----".len();
    let last = [b"-----END ".as_slice(), name, b"-----"].concat();
    if let Some(length) = place_of(&block[first..], &last)
        && is_key(&block[first..first + length])
    {
        return Some(at..at + first + length + last.len());
    }
    let mut end = None;
    let mut next = first;
    // A line ends with its line end, or with the backslash of the escape that writes one.
    for (count, line) in block[first..]
        .split_inclusive(|&byte| matches!(byte, b'\n' | b'\\'))
        .enumerate()
    {
        let whole = line.strip_suffix(b"\\").unwrap_or(line).trim_ascii_end();
        // A quotation mark ends the string in which a block stands that was cut, and what follows it is no
        // key: `"-----BEGIN PRIVATE KEY-----";` is a line of a program.
        let quote = whole.iter().position(|&byte| byte == b'"');
        let row = &whole[..quote.unwrap_or(whole.len())];
        if is_key(row) {
            end = Some(at + next + row.len());
            if quote.is_some() {
                break;
            }
        } else if !whole.iter().all(|&byte| byte == b'n' || byte == b'r') {
            let before = end.is_none() && (count == 0 && whole.len() < 8 || whole.contains(&b':'));
            if quote.is_some() || !before {
                break;
            }
        }
        next += line.len();
    }
    end.map(|end| at..end)
}

/// Whether `text` is for the most part signs of base64 in rows as long as a line of a key holds.
fn is_key(text: &[u8]) -> bool {
    let rows = text
        .split(|&byte| !is_base64(byte))
        .map(<[u8]>::len)
        .filter(|&row| row >= RUN);
    let held: usize = rows.sum();
    held > 0 && held * 2 >= text.len()
}

/// Whether `byte` is a sign of base64 or fills the last group of it.
fn is_base64(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=')
}

/// What a row of base64 says, as far as its signs make whole bytes.
pub(in super::super) fn plain(row: &[u8]) -> Vec<u8> {
    let mut said = Vec::with_capacity(row.len() / 4 * 3 + 3);
    let (mut held, mut bits) = (0_u32, 0);
    for &sign in row {
        let six = match sign {
            b'A'..=b'Z' => sign - b'A',
            b'a'..=b'z' => sign - b'a' + 26,
            b'0'..=b'9' => sign - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => break,
        };
        held = (held << 6 | u32::from(six)) & 0xffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            said.push(u8::try_from(held >> bits & 0xff).unwrap_or_default());
        }
    }
    said
}

/// How many of the first `most` bytes of `text` are a row of base64, with what fills its last group.
fn row_of(text: &[u8], most: usize) -> usize {
    let text = &text[..text.len().min(most)];
    let filled = |byte: u8| byte == b'=';
    let signs = text
        .iter()
        .take_while(|&&byte| is_base64(byte) && !filled(byte));
    let signs = signs.count();
    #[cfg(test)]
    steps::count(signs);
    let fills = text[signs..]
        .iter()
        .take(2)
        .take_while(|&&byte| filled(byte));
    signs + fills.count()
}

/// The name and the password in base64 that begin at `start`, behind the word [`BASIC`].
///
/// Behind the name of the header a row that says no name and password is one as well, such as a key as it is.
/// Elsewhere it is a word of a text.
pub(super) fn basic(text: &[u8], start: usize) -> Option<Range<usize>> {
    let row = &text[start..start + row_of(&text[start..], BASIC_SIGNS)];
    // What stands behind them can be of the same signs, as in `Basic <one>+Basic <other>`.
    let cut = row.iter().rposition(|byte| matches!(byte, b'+' | b'/'));
    let ends = [Some(row.len()), cut].into_iter().flatten();
    let mut pairs = ends.filter(|&end| holds_a_secret(&row[..end]) == Some(true));
    let before = &text[start.saturating_sub(HEADER)..start];
    let is_a_key = || {
        row.len() >= ROW
            && row.iter().any(u8::is_ascii_digit)
            && place_of(&before.to_ascii_lowercase(), b"authorization").is_some()
            && holds_a_secret(row).is_none()
    };
    let end = pairs.next().or_else(|| is_a_key().then_some(row.len()));
    end.map(|end| start..start + end)
}

/// Whether the name and the password that `row` says in base64, with a colon between them, hold a secret, or
/// `None` where it says something else.
fn holds_a_secret(row: &[u8]) -> Option<bool> {
    let said = plain(row);
    // `echo name:password | base64` puts a line end into it.
    let end = said
        .iter()
        .rposition(|byte| !matches!(byte, b'\r' | b'\n'))?;
    let said = &said[..=end];
    let middle = said.iter().position(|&byte| byte == b':')?;
    // A row that is cut can end within a character.
    let words = match std::str::from_utf8(said) {
        Ok(words) => words,
        Err(cut) if cut.error_len().is_none() => {
            std::str::from_utf8(&said[..cut.valid_up_to()]).unwrap_or_default()
        }
        Err(_) => return None,
    };
    if words.chars().any(char::is_control) {
        return None;
    }
    let (user, password) = (&said[..middle], &said[middle + 1..]);
    Some(if password.len() < PASSWORD {
        // A key stands in the place of the user, with nothing or a filler as `x` behind it.
        user.len() >= USER
    } else {
        password != user && is_secret(password)
    })
}

/// The length of the handle with which `text` begins, or `None` where it begins with none. The sign of a
/// sentence can stand behind it.
fn handle(text: &[u8]) -> Option<usize> {
    let signs = text.strip_prefix(HANDLE)?;
    let signs = signs
        .iter()
        .take(Handle::MAX_LEN)
        .take_while(|&&byte| of_a_handle(byte))
        .count();
    let mut end = HANDLE.len() + signs;
    // A dash or a slash behind it belongs to the sentence.
    for _ in 0..3 {
        let whole = std::str::from_utf8(&text[..end]).ok()?;
        if Handle::try_from(whole.to_owned()).is_ok() {
            return Some(end);
        }
        end -= usize::from(end > HANDLE.len());
    }
    None
}

/// What every handle begins with.
const HANDLE: &[u8] = b"vault:";

/// Whether `byte` can stand in a handle behind its beginning.
fn of_a_handle(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_' | b'/')
}

/// Whether `found` stands inside a handle, whose names can begin as a key does.
pub(super) fn in_a_handle(text: &[u8], found: &Range<usize>) -> bool {
    let before = text[..found.start]
        .iter()
        .rev()
        .take(Handle::MAX_LEN)
        .take_while(|&&byte| of_a_handle(byte))
        .count();
    let names = found.start - before;
    let Some(begins) = names.checked_sub(HANDLE.len()) else {
        return false;
    };
    text[begins..names] == *HANDLE
        && handle(&text[begins..]).is_some_and(|length| begins + length >= found.end)
}

/// Whether the letter before `at` ends the escape by which a terminal shows what follows in a colour,
/// `ESC [ 3 2 m`, or another of its settings, as `ESC [ ? 2 5 h`, and is no letter of a word.
pub(super) fn ends_a_colour(text: &[u8], at: usize) -> bool {
    /// The signs of the longest that is looked for: two colours of three numbers each.
    const LONGEST: usize = 48;
    /// How the first sign is written.
    const ESCAPES: [&[u8]; 11] = [
        b"\x1b", b"\\u001b", b"\\u001B", b"\\u{1b}", b"\\u{1B}", b"\\x1b", b"\\x1B", b"\\033",
        b"\\e", b"\\E", b"^[",
    ];
    let before = &text[at.saturating_sub(LONGEST)..at];
    let Some((_, numbers)) = before
        .split_last()
        .filter(|(last, _)| last.is_ascii_alphabetic())
    else {
        return false;
    };
    let digits = numbers
        .iter()
        .rev()
        .take_while(|&&byte| byte.is_ascii_digit() || matches!(byte, b';' | b':' | b'?'))
        .count();
    numbers[..numbers.len() - digits]
        .strip_suffix(b"[")
        .is_some_and(|escape| ESCAPES.iter().any(|begins| escape.ends_with(begins)))
}

/// The signed token that begins at `at`: three parts in the base64 of addresses with a point between
/// them, of which the first two are JSON. With it comes the byte before which no other begins that
/// reaches further: the next one can begin within the last part, as in `<one>-<other>`.
pub(super) fn signed_token(text: &[u8], at: usize) -> (Option<Range<usize>>, usize) {
    let part = |from: usize| {
        let rest = text.get(from..).unwrap_or_default();
        let digits = rest
            .iter()
            .take(TOKEN)
            .take_while(|&&byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
        let digits = digits.count();
        #[cfg(test)]
        steps::count(digits);
        from + digits
    };
    let first = part(at);
    let begins = [b".".as_slice(), TOKEN_BEGINS].concat();
    if first - at < 12 || !text[first..].starts_with(&begins) {
        return (None, first);
    }
    let second = part(first + 1);
    let third = part(second + 1);
    let signed = text.get(second) == Some(&b'.') && third - second > 16;
    (signed.then_some(at..third), first)
}

/// The password of the address whose `://` stands at `at`, or the token that stands in the place of its
/// user where the password says that it is none.
pub(super) fn address(text: &[u8], at: usize) -> Option<Range<usize>> {
    let scheme = text[at.saturating_sub(WORD)..at]
        .iter()
        .rev()
        .take_while(|&&byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
        .count();
    if scheme < 2 {
        return None;
    }
    let start = at + ADDRESS.len();
    let rest = &text[start..text.len().min(start + 2 * WORD + 2)];
    #[cfg(test)]
    steps::count(scheme + rest.len());
    let length = rest
        .iter()
        .take_while(|&&byte| !byte.is_ascii_whitespace() && !b"/?#\"'`<>\\|".contains(&byte))
        .count();
    // A password can hold the sign that ends it.
    let end = rest[..length].iter().rposition(|&byte| byte == b'@')?;
    let middle = rest[..end].iter().position(|&byte| byte == b':')?;
    let (user, password) = (&rest[..middle], &rest[middle + 1..end]);
    if matches!(password, b"" | b"x-oauth-basic" | b"x") {
        return (user.len() >= RUN).then_some(start..start + middle);
    }
    (password != user && is_secret(password)).then_some(start + middle + 1..start + end)
}

/// The secret key of AWS behind its name, which ends at `end`: forty signs that say nothing of
/// themselves.
pub(super) fn aws_secret(text: &[u8], end: usize) -> Option<Range<usize>> {
    const SIGNS: usize = 40;
    let rest = &text[end..];
    let marks = rest
        .iter()
        .take(9)
        .take_while(|&&byte| b" \t=:\"'".contains(&byte))
        .count();
    let signs = rest[marks..]
        .iter()
        .take(SIGNS + 1)
        .take_while(|&&byte| byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'+'))
        .count();
    // The id of a commit has as many digits.
    let mut row = rest[marks..marks + signs].iter();
    let id = row.all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'));
    (marks > 0 && signs == SIGNS && !id).then_some(end + marks..end + marks + SIGNS)
}

/// The names of the setting that holds the password in a list of settings, with the sign behind them and
/// with a space before it.
pub(super) const PASSWORDS: [&[u8]; 12] = [
    b"password=",
    b"Password=",
    b"PASSWORD=",
    b"pwd=",
    b"Pwd=",
    b"PWD=",
    b"password =",
    b"Password =",
    b"PASSWORD =",
    b"pwd =",
    b"Pwd =",
    b"PWD =",
];

/// The names of the settings that make a list of settings a connection string.
const SETTINGS: [&str; 17] = [
    "server",
    "host",
    "hostaddr",
    "data source",
    "address",
    "addr",
    "user id",
    "userid",
    "uid",
    "user",
    "username",
    "database",
    "databasename",
    "initial catalog",
    "dbname",
    "port",
    "persist security info",
];

/// The password of the list of settings whose setting for it, `name`, stands at `at`: the settings stand
/// one beside the other with `;`, `&` or one space between them, and one of the two beside it is one of
/// [`SETTINGS`].
///
/// The value can stand between quotation marks, or between the braces of ODBC. A program writes the same
/// signs around its own words, so what reads as a part of one is no password.
pub(super) fn setting(text: &[u8], at: usize, name: &[u8]) -> Option<Range<usize>> {
    // Where `;` or a space parts the settings an `&` is a sign of the password, but for a query behind a word
    // of a text, as in `sent password=<one>&user=<other>`.
    let parted = matches!(text[..at].last(), Some(b';' | b' '));
    if parted && let Some(found) = setting_to(text, at, name, false) {
        return Some(found);
    }
    let start = at + name.len();
    let holds_one = || text[start..text.len().min(start + WORD)].contains(&b'&');
    if parted && !holds_one() {
        return None;
    }
    setting_to(text, at, name, true)
}

/// The password as [`setting`] finds it, where `and_ends` says whether an `&` ends one without marks.
fn setting_to(text: &[u8], at: usize, name: &[u8], and_ends: bool) -> Option<Range<usize>> {
    let apart = name.ends_with(b" =");
    let start = at + name.len();
    let start = start + usize::from(apart && text.get(start) == Some(&b' '));
    let mark = text.get(start).copied();
    let closes = match mark {
        Some(b'{') => Some(b'}'),
        mark => mark.filter(|mark| matches!(mark, b'\'' | b'"')),
    };
    let start = start + usize::from(closes.is_some());
    let rest = &text[start..text.len().min(start + WORD)];
    #[cfg(test)]
    steps::count(rest.len());
    let before = &text[at.saturating_sub(WORD)..at];
    // Between two `;` a value can hold a space.
    let spaced = before.trim_ascii_end().last() == Some(&b';');
    let end = match closes {
        Some(sign) => rest
            .iter()
            .position(|&byte| byte == sign || matches!(byte, b'\n' | b'\r'))
            .filter(|&end| rest[end] == sign)?,
        None => rest
            .iter()
            .position(|&byte| match byte {
                b' ' => !spaced,
                b'&' => and_ends,
                _ => byte.is_ascii_whitespace() || b";\"'`<>\\)".contains(&byte),
            })
            .unwrap_or(rest.len()),
    };
    let value = &rest[..end];
    let is_folder = name[1..].to_ascii_lowercase().starts_with(b"wd")
        && match value {
            [b'/' | b'~', ..] => true,
            [drive, b':', ..] => drive.is_ascii_alphabetic(),
            _ => false,
        };
    let of_a_program = match (mark, closes) {
        // `{password}` is the place of a value in the text of a program.
        (Some(b'{'), _) => is_a_place(value),
        // `"Password=" + given + ";"` ends one text of a program and begins the next.
        (_, Some(_)) => stands_between_texts(value),
        // `password = given;` is a line of a program, and `password = given2[1];` as well.
        _ if apart => {
            value
                .iter()
                .all(|&byte| of_a_name(byte) && !byte.is_ascii_digit())
                || value.iter().any(|byte| b"([".contains(byte))
                || value.ends_with(b",")
        }
        _ => value.ends_with(b","),
    };
    if is_folder || of_a_program {
        return None;
    }
    let end = end + usize::from(closes.is_some());
    let behind = &text[start + end..text.len().min(start + end + WORD)];
    let beside = before
        .last()
        .is_some_and(|&sign| belongs(before, sign, true, apart))
        || behind
            .first()
            .is_some_and(|&sign| belongs(behind, sign, false, apart));
    (beside && is_secret(value)).then_some(start..start + value.len())
}

/// Whether `value`, which stood between braces, is what a program puts a value for: `{password}`,
/// `{given["password"]}`, `{password:?}` of Rust, `{password!r}` of Python and `{{ .password | quote }}` of
/// a template, of which the second brace is left here.
fn is_a_place(value: &[u8]) -> bool {
    /// The most signs that say how the value is to be written.
    const HOW: usize = 4;
    if let Some(value) = value.strip_prefix(b"{") {
        return value
            .iter()
            .all(|&byte| of_a_name(byte) || b" .|$-[]()'\"".contains(&byte));
    }
    let how = value.iter().position(|byte| b"!:".contains(byte));
    if let Some((name, how)) = how.map(|how| value.split_at(how))
        && how.len() <= HOW
        && matches!(how, [b':', ..] | [b'!', b'r' | b's' | b'a', ..])
        && (name.iter()).all(|&byte| of_a_name(byte) && !byte.is_ascii_digit())
    {
        return true;
    }
    value
        .iter()
        .all(|&byte| of_a_name(byte) || b".[]()'\"".contains(&byte))
}

/// Whether `value`, which stood between two quotation marks, is what a program writes between the end of one
/// text and the beginning of the next: a sign that joins two values stands at both of its ends, or the mark of
/// the texts themselves, as in `"password='" + given + "'"`. The next text can have a letter before its mark,
/// as `f"` and `$"`.
fn stands_between_texts(value: &[u8]) -> bool {
    const JOINS: &[u8] = b" +.,;:&|\"'`";
    let ends = |byte: &u8| JOINS.contains(byte) || b")]".contains(byte);
    let begins = |byte: &u8| JOINS.contains(byte) || b"([".contains(byte);
    let marked = |before: &[u8]| match before {
        [
            ..,
            sign,
            b'f' | b'F' | b'r' | b'R' | b'b' | b'B' | b'u' | b'L' | b'$' | b'@',
        ] => begins(sign),
        _ => false,
    };
    value.first().is_some_and(ends) && (value.last().is_some_and(begins) || marked(value))
}

/// Whether `byte` can stand in a name of a program.
fn of_a_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Whether the setting on one side of a password is one of a connection string, where `sign` is what
/// stands between the two.
///
/// Where a list has a space before its `=`, which `apart` says, it reads as lines of a program do:
/// `password = given.password; const host = given.host;`. So it counts on one line only, and only by a setting
/// whose name stands by itself or at the beginning of a text.
fn belongs(side: &[u8], sign: u8, before: bool, apart: bool) -> bool {
    if !matches!(sign, b';' | b'&' | b' ') {
        return false;
    }
    let side = String::from_utf8_lossy(side);
    // `;` can have a space behind it, and a space alone parts settings whose values hold none.
    let part = if sign == b'&' { '&' } else { ';' };
    let trimmed = side.trim_matches(' ');
    let parted = side.trim_matches(|sign| sign == ' ' || sign == part);
    let by_space = sign == b' ' && parted.len() == trimmed.len();
    let parts = |sign: char| sign == part || (by_space && sign == ' ');
    let one = if before {
        parted.rsplit(parts).next()
    } else {
        parted.split(parts).next()
    };
    // The first setting of a list stands behind whatever the text says before it.
    let named = one.and_then(|one| one.rsplit_once('='));
    named.is_some_and(|(name, value)| {
        if apart && [name, value].iter().any(|part| part.contains(['\n', '\r'])) {
            return false;
        }
        let name = name.trim().to_ascii_lowercase();
        let is_one = |setting: &str| {
            name.strip_suffix(setting).is_some_and(|rest| {
                if apart {
                    let rest = rest.trim_end();
                    rest.is_empty() || rest.ends_with(['"', '\'', '`', '>', '=', ':'])
                } else {
                    !rest.ends_with(|sign: char| sign.is_alphanumeric())
                }
            })
        };
        !value.ends_with(',') && SETTINGS.iter().any(|setting| is_one(setting))
    })
}

/// Words that stand in the place of a password and are none. The last two are those of the example of the
/// standard on `Basic`.
const WORDS: [&[u8]; 14] = [
    b"password",
    b"passwd",
    b"secret",
    b"changeme",
    b"example",
    b"your-password",
    b"your_password",
    b"yourpassword",
    b"your_password_here",
    b"mypassword",
    b"redacted",
    b"undefined",
    b"open sesame",
    b"opensesame",
];

/// Whether what stands in the place of a password can be one: no handle, no variable, no name of a program,
/// no word that says that a password belongs there, no row of one sign, and not shorter than [`PASSWORD`].
fn is_secret(password: &[u8]) -> bool {
    let [first, behind @ .., last] = password else {
        return false;
    };
    let small = password.to_ascii_lowercase();
    let letters = |byte: &u8| byte.is_ascii_alphabetic() || *byte == b'_';
    let variable = match first {
        b'$' => behind
            .first()
            .is_some_and(|byte| letters(byte) || b"{(".contains(byte)),
        b'{' => *last == b'}',
        // What this function finds is given back in brackets, and so is a handle.
        b'[' => {
            let said = &password[1..];
            *last == b']' || said.starts_with(b"masked:") || said.starts_with(HANDLE)
        }
        b'<' | b'(' => true,
        b':' | b'@' => behind.iter().chain([last]).all(letters),
        b'#' => behind.first() == Some(&b'{'),
        // `%DB_PASSWORD%` reads as an escape of an address too, and is then no text any more.
        b'%' => *last == b'%' || behind.first() == Some(&b'('),
        _ => *last == b'%' && std::str::from_utf8(password).is_err(),
    } || place_of(password, b"***").is_some();
    // `settings.password`, `process.env.SECRET`, `config::PASSWORD`.
    let joins = |sign: &u8| matches!(sign, b'.' | b':');
    let of_a_program = password.iter().any(joins)
        && std::str::from_utf8(password).is_ok_and(|password| {
            (password.split("::").flat_map(|part| part.split('.')))
                .all(|part| !part.is_empty() && part.as_bytes().iter().all(letters))
        });
    let row = password.iter().all(|byte| byte == first);
    let none = variable || of_a_program || row || handle(password).is_some();
    !(none || password.len() < PASSWORD || WORDS.contains(&small.as_slice()))
}

/// The place of `what` in `text`.
fn place_of(text: &[u8], what: &[u8]) -> Option<usize> {
    let first = *what.first()?;
    let mut from = 0;
    while let Some(at) = text[from..].iter().position(|&byte| byte == first) {
        if text[from + at..].starts_with(what) {
            return Some(from + at);
        }
        from += at + 1;
    }
    None
}
