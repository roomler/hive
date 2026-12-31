//! The key of a home by which the texts are known that the person allowed, and the print that it takes of one
//! (`docs/concepts/sanitizer.md`, the rules).
//!
//! `sanitizer.toml` holds a print for each such text and never the text, since the person can be wrong. A plain hash
//! would give a password back to whoever tries a list of them. So a print is an HMAC under a key that Hive draws
//! once for a home, at the first text that is allowed, into the file [`KEY`] of it, which its owner alone reads. A
//! copy of `sanitizer.toml` says nothing without that file.
//!
//! **No key, no allowance.** Where the file is gone, does not read, or can be read by others, no print can be taken,
//! so nothing is allowed until the person allows it anew.

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::Path;

use hive_api::contract::proof::hmac_sha256;
use hive_core::clock::Entropy;
use hive_core::handle::PatternName;
use hive_rules::sanitizer::patterns::{Allows, TextPrint};
use hive_vault::folder::Files as _;

use super::consent::Entry;
use crate::vault::files::HomeFiles;

/// The file of the key, at the top of the home.
pub const KEY: &str = "sanitizer.key";

/// The key of a home. It is written nowhere but in its file.
#[derive(Clone, PartialEq, Eq)]
pub struct AllowKey([u8; 32]);

impl fmt::Debug for AllowKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("AllowKey")
    }
}

impl AllowKey {
    /// The key of these bytes, which are drawn.
    pub fn new(drawn: [u8; 32]) -> Self {
        Self(drawn)
    }

    /// The key of `home`, or `None` where it has none.
    pub fn of(home: &Path) -> io::Result<Option<Self>> {
        let digits = match HomeFiles.read(&home.join(KEY)) {
            Ok(digits) => digits,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let digits = std::str::from_utf8(&digits).unwrap_or_default();
        // A key is written as a print is.
        let key = digits.trim_end().parse::<TextPrint>();
        let key = key.map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{KEY} holds no key of 64 digits"),
            )
        })?;
        Ok(Some(Self(key.0)))
    }

    /// The key of `home`, which is drawn and written where it has none.
    pub fn made(home: &Path, entropy: &dyn Entropy) -> io::Result<Self> {
        if let Some(key) = Self::of(home)? {
            return Ok(key);
        }
        let mut key = [0; 32];
        for part in key.chunks_mut(8) {
            let drawn = entropy
                .draw()
                .map_err(|_| io::Error::other("the system gave no signs drawn by chance"))?;
            part.copy_from_slice(&drawn[..part.len()]);
        }
        let digits = format!("{}\n", TextPrint(key));
        match HomeFiles.create(&home.join(KEY), digits.as_bytes()) {
            Ok(()) => Ok(Self(key)),
            // Another command drew one meanwhile.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                Self::of(home)?.ok_or(error)
            }
            Err(error) => Err(error),
        }
    }

    /// Its bytes, for the keeper of a session, which knows an allowed text by them too.
    pub(super) fn bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The print of `text`, which the pattern `pattern` found.
    pub fn print(&self, pattern: &PatternName, text: &[u8]) -> TextPrint {
        // No name holds a zero, so no text goes on where a name ends.
        let message = [pattern.as_str().as_bytes(), &[0], text].concat();
        TextPrint(hmac_sha256(&self.0, &message))
    }
}

/// The bytes of a [`Code`]: 80 bits, so that nobody finds an entry whose code is that of another by trying.
const CODE_BYTES: usize = 10;

/// The signs of a [`Code`], five bits each: the digits and the letters without I, L, O and U, which read like others.
const SIGNS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The code of one entry as it reads, by which the person knows it again: `hive sanitize --allow` says it once, and the
/// question about the entry opens with it. Whoever writes another entry gets another code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Code([u8; CODE_BYTES]);

impl fmt::Display for Code {
    /// 16 signs in groups of four, as `7K2M-9QXT-04BN-C5RD`.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bits = (self.0.iter()).fold(0_u128, |bits, byte| (bits << 8) | u128::from(*byte));
        for nth in 0..16_u32 {
            if nth > 0 && nth % 4 == 0 {
                formatter.write_str("-")?;
            }
            let sign = usize::try_from((bits >> (75 - 5 * nth)) & 31).unwrap_or_default();
            write!(formatter, "{}", char::from(SIGNS[sign]))?;
        }
        Ok(())
    }
}

impl AllowKey {
    /// The code of `entry`, of each of its parts with its length before it. The line at which it stands is no part.
    pub fn code(&self, entry: impl Into<Entry>) -> Code {
        let entry = entry.into();
        // It begins with a zero, which no name of a pattern holds, so no print is made of the same bytes. The word behind
        // it is another one for a file, so an entry for a text and one for a file never have one code.
        let to = if entry.is_of_a_file() {
            b"\0file"
        } else {
            b"\0code"
        };
        let mut message = to.to_vec();
        for part in entry.parts() {
            message.extend_from_slice(&part.len().to_be_bytes());
            message.extend_from_slice(part.as_bytes());
        }
        let mut code = [0; CODE_BYTES];
        for (byte, of) in code.iter_mut().zip(hmac_sha256(&self.0, &message)) {
            *byte = of;
        }
        Code(code)
    }
}

/// What the file of a home allows, by the key of the home.
#[derive(Clone, Debug)]
pub struct Allowed {
    key: AllowKey,
    /// Each with the number of its entry, from 0.
    texts: BTreeMap<(PatternName, TextPrint), usize>,
}

impl Allowed {
    /// These texts, each by the pattern that found it and by its print under `key`.
    pub fn new(key: AllowKey, texts: impl IntoIterator<Item = (PatternName, TextPrint)>) -> Self {
        let mut by_number = BTreeMap::new();
        for (nth, text) in texts.into_iter().enumerate() {
            by_number.entry(text).or_insert(nth);
        }
        Self {
            key,
            texts: by_number,
        }
    }

    /// The number of the entry that allows `text`, which the pattern `pattern` found. Of two the first is it.
    pub fn entry(&self, pattern: &PatternName, text: &[u8]) -> Option<usize> {
        // Most patterns find nothing that is allowed, and then no print is taken.
        let is_asked = self.texts.keys().any(|(name, _)| name == pattern);
        let print = || (pattern.clone(), self.key.print(pattern, text));
        is_asked
            .then(print)
            .and_then(|text| self.texts.get(&text).copied())
    }

    /// The key, with each text by the pattern that found it and by its print, for whoever hands them to another
    /// process.
    pub(super) fn parts(&self) -> (&AllowKey, impl Iterator<Item = &(PatternName, TextPrint)>) {
        (&self.key, self.texts.keys())
    }
}

impl Allows for Allowed {
    fn allows(&self, pattern: &PatternName, text: &[u8]) -> bool {
        self.entry(pattern, text).is_some()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use hive_core::clock::{NoEntropy, SeededEntropy};
    use hive_core::id::RANDOM_BYTES;
    use hive_testkit::runner::home::Home;

    use super::*;

    fn name(text: &str) -> PatternName {
        text.parse().expect("a name")
    }

    /// The print is of the text and of the name of its pattern, under a key that each home draws for itself.
    #[test]
    fn a_text_is_known_by_the_key_of_its_home() {
        let (home, other) = (Home::new("allow-key"), Home::new("allow-key"));
        let (home, other) = (home.expect("a home"), other.expect("a home"));
        assert_eq!(
            AllowKey::of(home.folder()).expect("no file is no error"),
            None
        );
        let key = AllowKey::made(home.folder(), &SeededEntropy::new(1)).expect("a key");
        // It is drawn once.
        for seed in [1, 2] {
            let again = AllowKey::made(home.folder(), &SeededEntropy::new(seed));
            assert!(again.expect("the key stands") == key);
        }
        assert!(AllowKey::of(home.folder()).expect("it reads") == Some(key.clone()));
        let another = AllowKey::made(other.folder(), &SeededEntropy::new(2)).expect("a key");
        let (one, two) = (name("github-token"), name("npm-token"));
        let print = key.print(&one, b"text");
        assert_eq!(print, key.print(&one, b"text"));
        assert_ne!(print, key.print(&two, b"text"));
        assert_ne!(print, key.print(&one, b"texts"));
        assert_ne!(print, another.print(&one, b"text"));
        let other = (two.clone(), key.print(&two, b"other"));
        let texts = [other, (one.clone(), print), (one.clone(), print)];
        let allowed = Allowed::new(key.clone(), texts);
        assert!(allowed.allows(&one, b"text"));
        assert_eq!(allowed.entry(&one, b"text"), Some(1));
        assert!(!allowed.allows(&one, b"texts") && !allowed.allows(&two, b"text"));
        assert!(!Allowed::new(another, [(one.clone(), print)]).allows(&one, b"text"));
        // No word of a log or of a test shows it.
        assert_eq!(format!("{key:?}"), "AllowKey");
    }

    /// Where another command draws a key meanwhile, that one holds: a text can be allowed by it already.
    #[test]
    fn a_key_that_another_command_drew_meanwhile_holds() {
        struct Meanwhile<'h>(&'h Path, OnceLock<AllowKey>);
        impl Entropy for Meanwhile<'_> {
            fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
                let other = || AllowKey::made(self.0, &SeededEntropy::new(1)).expect("its key");
                self.1.get_or_init(other);
                SeededEntropy::new(2).draw()
            }
        }
        let home = Home::new("allow-key").expect("a home");
        let late = Meanwhile(home.folder(), OnceLock::new());
        let key = AllowKey::made(home.folder(), &late).expect("a key");
        assert!(late.1.get() == Some(&key), "it goes by another key");
        assert!(AllowKey::of(home.folder()).expect("it reads") == Some(key));
    }

    /// A file that is no key is none, and is never written over: what it was may come back.
    #[test]
    fn a_file_that_holds_no_key_is_an_error_and_stays() {
        let home = Home::new("allow-key").expect("a home");
        let file = home.folder().join(KEY);
        for text in ["", "a1", &"g".repeat(64)] {
            HomeFiles.write(&file, text.as_bytes()).expect("a file");
            let why = AllowKey::made(home.folder(), &SeededEntropy::new(1)).expect_err("no key");
            assert_eq!(why.kind(), io::ErrorKind::InvalidData, "{why}");
            assert_eq!(std::fs::read(&file).expect("the file"), text.as_bytes());
        }
    }

    /// The key is its owner's alone, and one that others may read is none.
    #[cfg(unix)]
    #[test]
    fn a_key_that_others_may_read_is_none() {
        use std::os::unix::fs::PermissionsExt as _;
        let home = Home::new("allow-key").expect("a home");
        let file = home.folder().join(KEY);
        AllowKey::made(home.folder(), &SeededEntropy::new(1)).expect("a key");
        let mode = std::fs::metadata(&file)
            .expect("the file")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).expect("a mode");
        let why = AllowKey::of(home.folder()).expect_err("others may read it");
        assert_eq!(why.kind(), io::ErrorKind::PermissionDenied, "{why}");
    }
}
