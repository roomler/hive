//! The proof of an answer: how a client that read `api.json` tells the server that wrote the file
//! from a program that took its port after that server ended.
//!
//! The file holds two secrets of the server, both drawn from the system's randomness at each of
//! its starts: the token, which a client sends with every request, and the proof key
//! ([`ProofKey`]), which nobody sends. The token cannot tell the two apart: a program on the port
//! learns it from the first request that reaches it.
//!
//! A request may carry the header [`NONCE`], `Hive-Nonce`: 16 bytes of the client's randomness as
//! 32 hexadecimal digits ([`Nonce`]), fresh for each request. A server answers every request that
//! carries one nonce of that form with the header [`PROOF`], `Hive-Proof`: the HMAC-SHA256
//! (RFC 2104) of the nonce's 16 bytes under the proof key, as 64 hexadecimal digits in lower case
//! ([`ProofKey::prove`]). It does so whatever it answers, a refusal at the door among them
//! ([`proof_header`]). A head that does not read is no request, and the server's own `400` or `431`
//! to it carries no proof. A nonce of another form, or one given twice, gets no proof and changes
//! nothing else of the answer: it is no refusal.
//!
//! A client sends a fresh nonce and takes an answer only where its proof is the right one
//! ([`ProofKey::proves`], a comparison in constant time). A program that does not know the key
//! cannot make the proof of a nonce that it has not seen, so what it answers is not taken. The
//! command line of Hive asks so with every request.
//!
//! The HMAC is built here from SHA-256 ([`hmac_sha256`]), and a test holds it to the cases of
//! RFC 4231.

use core::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The header of a request that asks for a proof: one [`Nonce`].
pub const NONCE: &str = "Hive-Nonce";

/// The header of an answer that proves it: the proof of the nonce of its request.
pub const PROOF: &str = "Hive-Proof";

/// The form of a nonce: 32 hexadecimal digits, in either case.
pub const NONCE_PATTERN: &str = "^[0-9A-Fa-f]{32}$";

/// The form of a proof, and of the proof key in `api.json`: 64 hexadecimal digits in lower case.
pub const PROOF_PATTERN: &str = "^[0-9a-f]{64}$";

/// What the header [`NONCE`] holds, for the document.
pub const NONCE_ABOUT: &str = "16 bytes of the client's randomness as 32 hexadecimal digits, fresh for each request. Every answer to a request with one nonce of this form carries Hive-Proof. A nonce of another form, or one given twice, gets no proof and is no refusal.";

/// What the header [`PROOF`] holds, for the document.
pub const PROOF_ABOUT: &str = "The HMAC-SHA256 (RFC 2104) of the 16 bytes of the request's Hive-Nonce under the proof key of api.json, as 64 hexadecimal digits in lower case. Every answer to a request with one well-formed nonce carries it, and a client that read api.json takes an answer only where it is right.";

/// The bytes of a block of SHA-256, to which HMAC pads its key.
const BLOCK: usize = 64;

/// The HMAC-SHA256 of `message` under `key` (RFC 2104): a key longer than a block of SHA-256 is
/// hashed first, and the key is padded with zeros to a block.
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block = [0_u8; BLOCK];
    if key.len() > BLOCK {
        let hashed: [u8; 32] = Sha256::digest(key).into();
        block[..hashed.len()].copy_from_slice(&hashed);
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let inner: [u8; 32] = Sha256::new()
        .chain_update(block.map(|byte| byte ^ 0x36))
        .chain_update(message)
        .finalize()
        .into();
    Sha256::new()
        .chain_update(block.map(|byte| byte ^ 0x5c))
        .chain_update(inner)
        .finalize()
        .into()
}

/// Bytes as hexadecimal digits in lower case, two to a byte.
pub(super) fn digits(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(HEX[usize::from(byte >> 4)]));
        text.push(char::from(HEX[usize::from(byte & 15)]));
    }
    text
}

/// The `N` bytes that `text` writes as hexadecimal digits, two to a byte: in lower case, and in
/// upper case as well where `upper` takes it. `None` for a text of another length or of another
/// character.
fn bytes_of<const N: usize>(text: &str, upper: bool) -> Option<[u8; N]> {
    let digit = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' if upper => Some(c - b'A' + 10),
        _ => None,
    };
    let text = text.as_bytes();
    if text.len() != 2 * N {
        return None;
    }
    let mut bytes = [0; N];
    for (byte, [high, low]) in bytes.iter_mut().zip(text.as_chunks::<2>().0) {
        *byte = (digit(*high)? << 4) | digit(*low)?;
    }
    Some(bytes)
}

/// A nonce: 16 bytes of a client's randomness, fresh for each request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Nonce([u8; 16]);

impl Nonce {
    /// The nonce made from 16 bytes that the caller draws from the system's randomness.
    pub fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    /// The nonce that the value of a header writes: 32 hexadecimal digits in either case, with the
    /// spaces and tabs around them passed over. `None` for any other text.
    pub fn read(text: &str) -> Option<Self> {
        bytes_of(text.trim_matches([' ', '\t']), true).map(Self)
    }

    /// The text of the nonce, for its header: 32 hexadecimal digits in lower case.
    pub fn text(&self) -> String {
        digits(&self.0)
    }
}

/// The proof key of `api.json`: 32 bytes of the system's randomness, which the server draws at each
/// start beside its token and which nobody sends. It is written as 64 hexadecimal digits in lower
/// case, and prints as `ProofKey(..)`, so that no log holds it. Serialised as its text.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "key_schema")]
pub struct ProofKey([u8; 32]);

fn key_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "string",
        "pattern": PROOF_PATTERN,
        "minLength": 64,
        "maxLength": 64,
    })
}

impl ProofKey {
    /// The key made from 32 bytes that the caller draws from the system's randomness.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// The proof of `nonce` under this key: the HMAC-SHA256 of its 16 bytes, as 64 hexadecimal
    /// digits in lower case.
    pub fn prove(&self, nonce: &Nonce) -> String {
        digits(&hmac_sha256(&self.0, &nonce.0))
    }

    /// Whether `proof` is the proof of `nonce` under this key, in a time that depends on the
    /// length of `proof` and not on where it differs.
    pub fn proves(&self, nonce: &Nonce, proof: &str) -> bool {
        let want = self.prove(nonce);
        want.len() == proof.len()
            && want
                .bytes()
                .zip(proof.bytes())
                .fold(0_u8, |differ, (a, b)| differ | (a ^ b))
                == 0
    }

    /// The text of the key, as `api.json` holds it.
    pub fn text(&self) -> String {
        digits(&self.0)
    }
}

impl fmt::Debug for ProofKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ProofKey(..)")
    }
}

/// A text that is no proof key: not 64 hexadecimal digits in lower case.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoKey;

impl fmt::Display for NoKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("64 hexadecimal digits in lower case")
    }
}

impl std::error::Error for NoKey {}

impl TryFrom<String> for ProofKey {
    type Error = NoKey;

    fn try_from(text: String) -> Result<Self, NoKey> {
        bytes_of(&text, false).map(Self).ok_or(NoKey)
    }
}

impl From<ProofKey> for String {
    fn from(key: ProofKey) -> Self {
        key.text()
    }
}

/// The header that proves the answer to a request with `headers`, each name in any case, under
/// `key`: [`PROOF`] with the proof of its nonce where it carries one nonce of the form of
/// [`NONCE`], and `None` where it carries none, one of another form, or two.
pub fn proof_header(key: &ProofKey, headers: &[(&str, &str)]) -> Option<(&'static str, String)> {
    let mut nonces = headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case(NONCE))
        .map(|(_, value)| *value);
    match (nonces.next(), nonces.next()) {
        (Some(text), None) => Nonce::read(text).map(|nonce| (PROOF, key.prove(&nonce))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes that `text` writes in hexadecimal digits, for the cases of RFC 4231.
    fn hex(text: &str) -> Vec<u8> {
        text.as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                let pair = core::str::from_utf8(pair).expect("the digits of a case are text");
                u8::from_str_radix(pair, 16).expect("the digits of a case are hexadecimal")
            })
            .collect()
    }

    #[test]
    fn the_hmac_is_that_of_rfc_4231() {
        let long = "This is a test using a larger than block-size key and a larger than block-size data. The key needs to be hashed before being used by the HMAC algorithm.";
        let cases: [(Vec<u8>, Vec<u8>, &str); 7] = [
            (
                vec![0x0b; 20],
                b"Hi There".to_vec(),
                "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
            ),
            (
                b"Jefe".to_vec(),
                b"what do ya want for nothing?".to_vec(),
                "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
            ),
            (
                vec![0xaa; 20],
                vec![0xdd; 50],
                "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe",
            ),
            (
                hex("0102030405060708090a0b0c0d0e0f10111213141516171819"),
                vec![0xcd; 50],
                "82558a389a443c0ea4cc819899f2083a85f0faa3e578f8077a2e3ff46729665b",
            ),
            // The case of truncation states the first 128 bits alone.
            (
                vec![0x0c; 20],
                b"Test With Truncation".to_vec(),
                "a3b6167473100ee06e0c796c2955552b",
            ),
            (
                vec![0xaa; 131],
                b"Test Using Larger Than Block-Size Key - Hash Key First".to_vec(),
                "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54",
            ),
            (
                vec![0xaa; 131],
                long.as_bytes().to_vec(),
                "9b09ffa71b942fcb27635fbcd5b0e944bfdc63644f0713938a7f51535c3a35e2",
            ),
        ];
        for (number, (key, data, want)) in cases.iter().enumerate() {
            let got = digits(&hmac_sha256(key, data));
            assert_eq!(
                &got[..want.len()],
                *want,
                "test case {} of RFC 4231",
                number + 1
            );
        }
    }

    /// A key of a test, and a nonce.
    fn key() -> ProofKey {
        ProofKey::from_bytes([42; 32])
    }

    fn nonce() -> Nonce {
        Nonce::from_bytes([7; 16])
    }

    #[test]
    fn a_proof_is_the_hmac_of_the_nonce_s_bytes_in_lower_case() {
        let proof = key().prove(&nonce());
        assert_eq!(proof, digits(&hmac_sha256(&[42; 32], &[7; 16])));
        assert_eq!(proof.len(), 64);
        assert!(
            proof
                .bytes()
                .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase()),
            "a proof is in lower case: {proof}"
        );
        assert!(key().proves(&nonce(), &proof), "the right proof proves");
        for (case, wrong) in [
            (
                "the proof of another nonce",
                key().prove(&Nonce::from_bytes([8; 16])),
            ),
            (
                "the proof under another key",
                ProofKey::from_bytes([43; 32]).prove(&nonce()),
            ),
            ("the proof in upper case", proof.to_ascii_uppercase()),
            ("the proof cut short", proof[..63].to_owned()),
            ("the proof and a byte more", format!("{proof}0")),
            ("no proof", String::new()),
        ] {
            assert!(!key().proves(&nonce(), &wrong), "{case} proves nothing");
        }
    }

    #[test]
    fn a_nonce_is_32_hexadecimal_digits_in_either_case() {
        let text = nonce().text();
        assert_eq!(text, "07".repeat(16));
        assert_eq!(Nonce::read(&text), Some(nonce()));
        assert_eq!(
            Nonce::read(&"aB".repeat(16)),
            Some(Nonce::from_bytes([0xab; 16]))
        );
        assert_eq!(Nonce::read(&format!(" {text}\t")), Some(nonce()));
        for bad in [
            String::new(),
            "07".repeat(15),
            "07".repeat(17),
            format!("{}0", "07".repeat(15)),
            format!("{}g7", "07".repeat(15)),
            format!("{}+7", "07".repeat(15)),
            format!("{} 7", "07".repeat(15)),
        ] {
            assert_eq!(Nonce::read(&bad), None, "{bad:?} is no nonce");
        }
    }

    #[test]
    fn one_well_formed_nonce_gets_a_proof_and_no_other_does() {
        let text = nonce().text();
        let proof = Some((PROOF, key().prove(&nonce())));
        assert_eq!(proof_header(&key(), &[(NONCE, &text)]), proof);
        assert_eq!(
            proof_header(&key(), &[("Host", "127.0.0.1:1"), ("hive-nonce", &text)]),
            proof,
            "the name of the header in any case"
        );
        let upper = text.to_ascii_uppercase();
        assert_eq!(
            proof_header(&key(), &[(NONCE, &upper)]),
            proof,
            "a nonce in upper case"
        );
        for (case, headers) in [
            ("no nonce", vec![("Host", "127.0.0.1:1")]),
            ("a nonce of 31 digits", vec![(NONCE, &text[..31])]),
            ("a nonce that is no number", vec![(NONCE, "nonce")]),
            (
                "two nonces",
                vec![(NONCE, text.as_str()), (NONCE, text.as_str())],
            ),
        ] {
            assert_eq!(proof_header(&key(), &headers), None, "{case}");
        }
    }

    #[test]
    fn the_key_is_written_as_64_digits_in_lower_case_and_prints_none() {
        let key = ProofKey::from_bytes([0xab; 32]);
        let text = serde_json::to_string(&key).expect("a key is written as JSON");
        assert_eq!(text, format!("\"{}\"", "ab".repeat(32)));
        let read: ProofKey = serde_json::from_str(&text).expect("the key reads back");
        assert_eq!(read, key);
        for bad in [
            "AB".repeat(32),
            "ab".repeat(31),
            "ab".repeat(33),
            "xy".repeat(32),
        ] {
            assert_eq!(
                ProofKey::try_from(bad.clone()),
                Err(NoKey),
                "{bad:?} is no key"
            );
        }
        assert_eq!(format!("{key:?}"), "ProofKey(..)");
        assert_eq!(NoKey.to_string(), "64 hexadecimal digits in lower case");
    }
}
