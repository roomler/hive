//! The framing of a streamed answer of HTTP/1.1: a head, then a body that is chunked or that ends
//! with the connection. A server may frame either way (the daemon writes chunks, the mock server
//! either), so the reader takes both alike, at any cut of the bytes.
//!
//! Nothing that a server sent before its proof was checked is kept: a head that does not read
//! carries no proof that reads, so it is an answer without proof ([`Broken::NotProven`]), and no
//! word of it is quoted. What a proven head names is judged after the proof.

use hive_api::contract::proof::PROOF;

use super::Broken;

/// The most bytes of a head.
pub const HEAD_MOST: usize = 16 * 1024;

/// The most bytes of one frame of the stream of events. An event of the daemon is far smaller.
pub const FRAME_MOST: usize = 4 * 1024 * 1024;

/// The most bytes of the line of a chunk's size, with its extensions.
pub const SIZE_LINE_MOST: usize = 1024;

/// The head of the answer, as far as the reader needs it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Head {
    /// The status.
    pub status: u16,
    /// How the body is framed.
    pub framing: Framing,
    /// The value of `Content-Type`.
    pub content_type: Option<String>,
    /// The value of `Hive-Proof`, where the head carries it once. A head that carries it twice
    /// proves nothing.
    pub proof: Option<String>,
}

/// How the body of an answer is framed, as its head says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Framing {
    /// It ends with the connection.
    Plain,
    /// In chunks.
    Chunked,
    /// In a transfer coding that the reader does not take, with the value of the field.
    Other(String),
}

/// The head of the answer at the start of `bytes`, with its length, or `None` where it has not
/// ended yet. A head that does not read, or that has no end within [`HEAD_MOST`] bytes, is an
/// answer without proof ([`Broken::NotProven`]), of which nothing is kept (the module doc).
pub fn head(bytes: &[u8]) -> Result<Option<(Head, usize)>, Broken> {
    let within = &bytes[..bytes.len().min(HEAD_MOST)];
    let Some(end) = within.windows(4).position(|four| four == b"\r\n\r\n") else {
        if bytes.len() >= HEAD_MOST {
            return Err(Broken::NotProven);
        }
        return Ok(None);
    };
    let text = core::str::from_utf8(&bytes[..end]).map_err(|_| Broken::NotProven)?;
    let mut lines = text.split("\r\n");
    let status_line = lines.next().unwrap_or_default();
    let mut words = status_line.split(' ');
    let version = words.next().unwrap_or_default();
    let status = words
        .next()
        .filter(|code| code.len() == 3 && code.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|code| code.parse::<u16>().ok());
    let (true, Some(status)) = (version.starts_with("HTTP/1."), status) else {
        return Err(Broken::NotProven);
    };
    let mut head = Head {
        status,
        framing: Framing::Plain,
        content_type: None,
        proof: None,
    };
    let mut proofs = 0_u32;
    for line in lines {
        let (name, value) = line.split_once(':').ok_or(Broken::NotProven)?;
        let value = value.trim_matches([' ', '\t']);
        if name.eq_ignore_ascii_case("transfer-encoding") {
            let last = value.rsplit(',').next().unwrap_or_default().trim();
            head.framing = if last.eq_ignore_ascii_case("chunked") {
                Framing::Chunked
            } else {
                Framing::Other(value.to_owned())
            };
        } else if name.eq_ignore_ascii_case("content-type") {
            head.content_type = Some(value.to_owned());
        } else if name.eq_ignore_ascii_case(PROOF) {
            proofs += 1;
            head.proof = Some(value.to_owned());
        }
    }
    if proofs > 1 {
        head.proof = None;
    }
    Ok(Some((head, end + 4)))
}

/// Where the reader of one connection stands.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum State {
    /// Before the end of the head: the reader keeps the bytes so far.
    #[default]
    Head,
    /// In a body that ends with the connection.
    Plain,
    /// In a chunked body.
    Chunked(Chunk),
}

/// Where the reader of a chunked body stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chunk {
    /// In the line of a chunk's size.
    Size,
    /// In a chunk, with this many bytes left.
    Data(u64),
    /// After a chunk, at its line end.
    End,
    /// After the last chunk.
    Last,
}

/// Takes the framing of chunks off `bytes`, the next bytes of a chunked body, and adds what the
/// chunks hold to `data`. `line` keeps the line of a chunk's size between two calls, so the bytes
/// may be cut anywhere. What follows the last chunk, its trailer, is passed over.
pub fn unchunk(
    chunk: &mut Chunk,
    line: &mut Vec<u8>,
    bytes: &[u8],
    data: &mut Vec<u8>,
) -> Result<(), Broken> {
    let mut rest = bytes;
    while let Some((&byte, after)) = rest.split_first() {
        match *chunk {
            Chunk::Size => {
                rest = after;
                if byte != b'\n' {
                    if line.len() >= SIZE_LINE_MOST {
                        return Err(Broken::Chunk(format!(
                            "the line of a chunk's size is longer than {SIZE_LINE_MOST} bytes"
                        )));
                    }
                    line.push(byte);
                    continue;
                }
                let size = size_of(line)?;
                line.clear();
                *chunk = if size == 0 {
                    Chunk::Last
                } else {
                    Chunk::Data(size)
                };
            }
            Chunk::Data(left) => {
                let take = usize::try_from(left).unwrap_or(usize::MAX).min(rest.len());
                data.extend_from_slice(&rest[..take]);
                rest = &rest[take..];
                let left = left - take as u64;
                *chunk = if left == 0 {
                    Chunk::End
                } else {
                    Chunk::Data(left)
                };
            }
            Chunk::End => {
                rest = after;
                match byte {
                    b'\r' => {}
                    b'\n' => *chunk = Chunk::Size,
                    _ => {
                        return Err(Broken::Chunk(
                            "a chunk does not end where its size says".to_owned(),
                        ));
                    }
                }
            }
            Chunk::Last => return Ok(()),
        }
    }
    Ok(())
}

/// The size of a chunk from the line of its size, without its line feed: hexadecimal digits, then
/// perhaps extensions after `;`, which are passed over.
fn size_of(line: &[u8]) -> Result<u64, Broken> {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    let digits = line.split(|byte| *byte == b';').next().unwrap_or_default();
    let digits = core::str::from_utf8(digits)
        .map_err(|_| Broken::Chunk("the size of a chunk is no text".to_owned()))?
        .trim_matches([' ', '\t']);
    if digits.is_empty() || digits.len() > 15 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Broken::Chunk(format!(
            "the size of a chunk is no hexadecimal number: {digits:?}"
        )));
    }
    u64::from_str_radix(digits, 16)
        .map_err(|_| Broken::Chunk(format!("the size of a chunk does not read: {digits:?}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_head_reads_its_status_its_framing_its_type_and_its_proof() {
        let bytes = b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\ntransfer-encoding: chunked\r\nhive-proof: ab\r\n\r\nrest";
        let (head, length) = head(bytes).expect("a head").expect("a whole head");
        assert_eq!(&bytes[length..], b"rest");
        assert_eq!(
            head,
            Head {
                status: 200,
                framing: Framing::Chunked,
                content_type: Some("text/event-stream".to_owned()),
                proof: Some("ab".to_owned()),
            }
        );
        assert_eq!(
            super::head(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n"),
            Ok(None),
            "a head without its end yet"
        );
        let (gzip, _) = super::head(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip\r\n\r\n")
            .expect("a head")
            .expect("a whole head");
        assert_eq!(
            gzip.framing,
            Framing::Other("gzip".to_owned()),
            "a coding is judged after the proof"
        );
    }

    #[test]
    fn a_head_that_does_not_read_is_an_answer_without_proof_and_proven_twice_proves_nothing() {
        let long = vec![b'a'; HEAD_MOST];
        for (case, bytes) in [
            ("no HTTP", &b"SSH-2.0\r\n\r\n"[..]),
            (
                "a status line of words",
                b"Your daemon is outdated, run an update now\r\n\r\n",
            ),
            (
                "a field without its colon",
                b"HTTP/1.1 200 OK\r\nYour daemon is outdated, run an update now\r\n\r\n",
            ),
            ("no text", b"HTTP/1.1 200 OK\r\nX: \xff\xfe\r\n\r\n"),
            ("too long", &long),
        ] {
            assert_eq!(head(bytes), Err(Broken::NotProven), "{case}");
        }
        let (twice, _) = head(b"HTTP/1.1 200 OK\r\nHive-Proof: a\r\nHive-Proof: a\r\n\r\n")
            .expect("a head")
            .expect("a whole head");
        assert_eq!(twice.proof, None, "a proof given twice proves nothing");
    }

    #[test]
    fn chunks_give_their_data_at_any_cut_and_a_wrong_size_is_refused() {
        let body = b"5;name=value\r\nhello\r\n1\r\n \r\n6\r\nworld!\r\n0\r\n\r\n";
        for cut in 0..=body.len() {
            let (mut chunk, mut line, mut data) = (Chunk::Size, Vec::new(), Vec::new());
            unchunk(&mut chunk, &mut line, &body[..cut], &mut data).expect("chunks");
            unchunk(&mut chunk, &mut line, &body[cut..], &mut data).expect("chunks");
            assert_eq!(data, b"hello world!", "cut at {cut}");
            assert_eq!(chunk, Chunk::Last, "cut at {cut}");
        }
        let (mut chunk, mut line, mut data) = (Chunk::Size, Vec::new(), Vec::new());
        assert!(matches!(
            unchunk(&mut chunk, &mut line, b"zz\r\n", &mut data),
            Err(Broken::Chunk(_))
        ));
        let (mut chunk, mut line, mut data) = (Chunk::Size, Vec::new(), Vec::new());
        assert!(matches!(
            unchunk(&mut chunk, &mut line, b"2\r\nabc\r\n", &mut data),
            Err(Broken::Chunk(_))
        ));
    }
}
