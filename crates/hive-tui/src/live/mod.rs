//! The live stream as the cockpit reads it: bytes in, frames out.
//!
//! The binary opens the connection and feeds what it reads to a [`Reader`], which takes the head of
//! the answer, holds it to the proof of `api.json`, takes the body apart, chunked or ending with
//! the connection ([`wire`]), splits it into frames at the line ends of the contract
//! (`hive_api::contract::live::LineEnds`), and reads each with `Frame::read` ([`Got`]). A frame of
//! a later revision is passed over, but where it carries an `id`: an id says that the log changed,
//! so such a frame makes every list stale ([`Got::Later`]). A stream of another resource has frames
//! of its own, and the same reader takes them ([`Given`]).
//!
//! The stream is a signal of change, and the cockpit keeps no events: an event marks what it
//! changed as stale ([`crate::load::Stale`]), and a load asks the API again. So the rules are few:
//!
//! - The first connection names the cursor of the first load (`after=<cursor>`), so the stream
//!   never starts at the beginning of the log, and an event between the load and the connection
//!   comes in the backlog.
//! - A connection again sends `Last-Event-ID` with the cursor of the last frame taken
//!   ([`Position`]), `caught_up` and `reset` among them, or names the cursor of the last load where
//!   it took none. It waits `RETRY_MS`, the `retry` that the contract fixes and that the server
//!   sends first on every connection.
//! - A `reset` makes everything stale.
//! - A connection on which nothing came for twice `ALIVE_AFTER_MS` is dead: the binary sets that
//!   bound as the read timeout of its socket ([`SILENT_MOST_MS`]).
//!
//! What the stream sends is bounded on its way to the drawing. The thread of a connection folds
//! its frames into [`News`] as they come, and the channel of the cockpit holds one news at a time
//! and wakes the drawing once for it (`crate::cockpit::inputs`). So a burst of frames holds a
//! bounded memory, the flags, the last cursor and at most [`RUNS_MOST`] runs, and wakes the drawing
//! once, and a sign of life, `: alive`, folds to nothing and wakes nobody.

pub mod wire;

use core::marker::PhantomData;

use hive_api::contract::cursor::Cursor;
use hive_api::contract::door::Token;
use hive_api::contract::live::{
    ALIVE_AFTER_MS, BadFrame, CONTENT_TYPE, Frame, LAST_EVENT_ID, LineEnds, LineStep, lines,
};
use hive_api::contract::proof::{NONCE, Nonce, ProofKey};
use hive_api::contract::query::ProjectSet;

use crate::cockpit::Ended;
use crate::load::Stale;

/// How long a connection of the stream may stay silent before the cockpit takes it for dead: twice
/// the silence after which the daemon writes `: alive`.
pub const SILENT_MOST_MS: u64 = 2 * ALIVE_AFTER_MS;

/// The path of the stream.
pub const PATH: &str = "/v1/events/live";

/// The most runs whose trees one news marks stale one by one. A burst that marks more makes
/// everything stale, which one load asks again, and keeps no run.
pub const RUNS_MOST: usize = 64;

/// The target of the stream: narrowed as the page is, and after `after` where it is given.
pub fn target(narrowing: &ProjectSet, after: Option<&Cursor>) -> String {
    let after = after.map(|cursor| ("after", cursor.as_str()));
    let params: Vec<(&str, &str)> = after.into_iter().collect();
    crate::load::target(PATH, &params, narrowing)
}

/// What the frames of a stream of the API give: the reader of a connection ([`Reader`]) takes every
/// stream alike and leaves to this what a frame means, how long one may be, and what names a place in
/// the stream.
pub trait Given: Sized {
    /// The most bytes of one frame.
    const MOST: usize;

    /// The cursor of a place in the stream, which a connection again sends as `Last-Event-ID`.
    type Place;

    /// The text of a place, as it goes on the wire.
    fn place(place: &Self::Place) -> &str;

    /// What the text of one frame gives, or `None` for a frame that is passed over.
    fn read(text: &str) -> Result<Option<Self>, BadFrame>;
}

/// The request of a stream on the port of `api.json`: the token, a nonce that the answer proves,
/// and the cursor of the last frame taken where there is one. The connection stays open.
pub fn request<G: Given>(
    port: u16,
    target: &str,
    token: &Token,
    nonce: &Nonce,
    last_id: Option<&G::Place>,
) -> Vec<u8> {
    let mut head = format!(
        "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\n{NONCE}: {}\r\nAccept: text/event-stream\r\n",
        token.as_str(),
        nonce.text()
    );
    if let Some(place) = last_id {
        head.push_str(&format!("{LAST_EVENT_ID}: {}\r\n", G::place(place)));
    }
    head.push_str("\r\n");
    head.into_bytes()
}

/// What a frame of the stream gives the cockpit.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Got {
    /// A frame of the contract.
    Frame(Frame),
    /// A frame of a kind of a later revision that carries an `id`: the log changed, and every list
    /// is stale. It moves no position, since its id is a cursor of no kind that this build knows.
    Later,
}

impl From<Frame> for Got {
    fn from(frame: Frame) -> Self {
        Self::Frame(frame)
    }
}

impl Given for Got {
    const MOST: usize = wire::FRAME_MOST;

    type Place = Cursor;

    fn place(place: &Cursor) -> &str {
        place.as_str()
    }

    /// A frame of a later revision is passed over, or gives [`Got::Later`] where it carries an `id`.
    fn read(text: &str) -> Result<Option<Self>, BadFrame> {
        Ok(match Frame::read(text)? {
            Some(frame) => Some(Self::Frame(frame)),
            None => carries_id(text).then_some(Self::Later),
        })
    }
}

/// Why a connection of the stream is given up. The cockpit connects again after `RETRY_MS`, and
/// finds the daemon again first where the answer was refused.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Broken {
    /// The answer has this status, not `200`.
    Status(u16),
    /// The answer does not carry the proof of the nonce, or its head does not read: the server is
    /// not the daemon of this home, and nothing that it sent is kept.
    NotProven,
    /// The answer is not `text/event-stream`.
    NotAStream,
    /// The body comes in a transfer coding that is not chunked: the value of the proven head.
    Coding(String),
    /// A chunk of the body is malformed.
    Chunk(String),
    /// A frame is longer than [`Given::MOST`].
    TooLong,
    /// A frame does not read as the contract says.
    Frame(BadFrame),
}

/// Reads one connection of a stream: its head, then its frames, those of the events where nothing
/// else is named.
pub struct Reader<G = Got> {
    nonce: Nonce,
    proof: ProofKey,
    state: wire::State,
    /// The bytes of the head so far, then the line of a chunk's size so far.
    pending: Vec<u8>,
    /// The frame so far.
    frames: Frames,
    gives: PhantomData<fn() -> G>,
}

impl<G: Given> Reader<G> {
    /// A reader for the answer to a request that carried `nonce`, proven by the key `proof` of
    /// `api.json`.
    pub fn new(nonce: Nonce, proof: ProofKey) -> Self {
        Self {
            nonce,
            proof,
            state: wire::State::default(),
            pending: Vec::new(),
            frames: Frames::default(),
            gives: PhantomData,
        }
    }

    /// What the frames that these bytes end give, in order. Bytes that end no frame are kept for
    /// the next.
    pub fn feed(&mut self, bytes: &[u8]) -> Result<Vec<G>, Broken> {
        let mut frames = Vec::new();
        let body: Vec<u8>;
        let rest: &[u8] = if self.state == wire::State::Head {
            self.pending.extend_from_slice(bytes);
            let Some((head, length)) = wire::head(&self.pending)? else {
                return Ok(frames);
            };
            self.state = self.admit(head)?;
            body = self.pending.split_off(length);
            self.pending.clear();
            &body
        } else {
            bytes
        };
        match &mut self.state {
            wire::State::Head => {}
            wire::State::Plain => self.frames.split(rest, &mut frames)?,
            wire::State::Chunked(chunk) => {
                let mut data = Vec::new();
                wire::unchunk(chunk, &mut self.pending, rest, &mut data)?;
                self.frames.split(&data, &mut frames)?;
            }
        }
        Ok(frames)
    }

    /// Holds the head of the answer to the contract: the proof of the nonce first, since nothing
    /// of a server that is not the daemon of this home is taken, then the status, the type and the
    /// framing. It gives where the reader stands in the body.
    fn admit(&self, head: wire::Head) -> Result<wire::State, Broken> {
        let proven = head
            .proof
            .as_deref()
            .is_some_and(|proof| self.proof.proves(&self.nonce, proof));
        if !proven {
            return Err(Broken::NotProven);
        }
        if head.status != 200 {
            return Err(Broken::Status(head.status));
        }
        let media = head
            .content_type
            .as_deref()
            .and_then(|value| value.split(';').next())
            .map(str::trim);
        if !media.is_some_and(|media| media.eq_ignore_ascii_case(CONTENT_TYPE)) {
            return Err(Broken::NotAStream);
        }
        match head.framing {
            wire::Framing::Plain => Ok(wire::State::Plain),
            wire::Framing::Chunked => Ok(wire::State::Chunked(wire::Chunk::Size)),
            wire::Framing::Other(coding) => Err(Broken::Coding(coding)),
        }
    }
}

/// The frames of a body: its lines split at the line ends of the contract, and a frame at each
/// empty line.
#[derive(Default)]
struct Frames {
    ends: LineEnds,
    /// The lines of the frame so far, each ended by a line feed, and the line so far.
    frame: Vec<u8>,
    /// The bytes of the line so far.
    line: usize,
}

impl Frames {
    /// Splits `data` and adds what each frame that it ends gives to `out`.
    fn split<G: Given>(&mut self, data: &[u8], out: &mut Vec<G>) -> Result<(), Broken> {
        for &byte in data {
            match self.ends.step(byte) {
                LineStep::Passed => {}
                LineStep::Byte => {
                    self.push(byte, G::MOST)?;
                    self.line += 1;
                }
                LineStep::End if self.line > 0 => {
                    self.push(b'\n', G::MOST)?;
                    self.line = 0;
                }
                LineStep::End => {
                    if self.frame.is_empty() {
                        continue;
                    }
                    let text = String::from_utf8(core::mem::take(&mut self.frame))
                        .map_err(|_| Broken::Frame(BadFrame("it is no text".to_owned())))?;
                    out.extend(G::read(&text).map_err(Broken::Frame)?);
                }
            }
        }
        Ok(())
    }

    fn push(&mut self, byte: u8, most: usize) -> Result<(), Broken> {
        if self.frame.len() >= most {
            return Err(Broken::TooLong);
        }
        self.frame.push(byte);
        Ok(())
    }
}

/// Whether the text of a frame holds an `id` with a value, read as `Frame::read` reads a field:
/// `name: value`, with one space after the colon left out.
fn carries_id(text: &str) -> bool {
    lines(text).into_iter().any(|line| {
        let (name, value) = line.split_once(':').unwrap_or((line, ""));
        name == "id" && !value.strip_prefix(' ').unwrap_or(value).is_empty()
    })
}

/// Where the cockpit stands in the stream: the cursor of the last frame taken.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Position {
    last: Option<Cursor>,
}

impl Position {
    /// Takes the frame's cursor, where the frame moves the position: an event, `caught_up` and
    /// `reset`. `retry` and `: alive` move nothing.
    pub fn take(&mut self, frame: &Frame) {
        let cursor = match frame {
            Frame::Event(item) => Some(item.cursor()),
            Frame::CaughtUp(caught_up) => Some(&caught_up.cursor),
            Frame::Reset(reset) => Some(&reset.cursor),
            Frame::Retry | Frame::Alive => None,
        };
        if let Some(cursor) = cursor {
            self.last = Some(cursor.clone());
        }
    }

    /// The cursor of the last frame taken, which a connection again sends as `Last-Event-ID`.
    pub fn last(&self) -> Option<&Cursor> {
        self.last.as_ref()
    }

    /// Goes on to where `later` stands, the position of frames taken after these, where it moved.
    pub fn add(&mut self, later: Position) {
        if later.last.is_some() {
            self.last = later.last;
        }
    }
}

/// What came on a connection of the stream since the cockpit last took it, folded as it comes: a
/// burst of any length holds the flags, the last cursor and at most [`RUNS_MOST`] runs. A news
/// that holds nothing, as one of `: alive` alone, wakes nobody.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct News {
    /// Whether the first frame of the connection, `retry`, came.
    pub opened: bool,
    /// What the frames made stale.
    pub stale: Stale,
    /// Where the frames left the position of the stream.
    pub position: Position,
    /// How the connection ended, where it did. Nothing of the connection comes after it.
    pub ended: Option<Ended>,
}

impl News {
    /// Folds in what a frame gave: `retry` opens, an event marks what it changed, a `reset` makes
    /// everything stale, a frame of a later revision with an id makes every list stale, and each
    /// frame that moves the position moves it. `: alive` changes nothing.
    pub fn take(&mut self, got: impl Into<Got>) {
        let frame = match got.into() {
            Got::Frame(frame) => frame,
            Got::Later => {
                self.stale.lists = true;
                return;
            }
        };
        match &frame {
            Frame::Retry => self.opened = true,
            Frame::Event(item) => {
                if !self.stale.all {
                    self.stale.mark(item);
                }
                if self.stale.runs.len() > RUNS_MOST {
                    self.stale.all = true;
                }
            }
            Frame::Reset(_) => self.stale.all = true,
            Frame::CaughtUp(_) | Frame::Alive => {}
        }
        if self.stale.all {
            self.stale.runs.clear();
        }
        self.position.take(&frame);
    }

    /// Folds in what came on the same connection after these.
    pub fn add(&mut self, later: News) {
        self.opened |= later.opened;
        self.stale.all |= later.stale.all;
        self.stale.lists |= later.stale.lists;
        if self.stale.all {
            self.stale.runs.clear();
        } else {
            self.stale.runs.extend(later.stale.runs);
            if self.stale.runs.len() > RUNS_MOST {
                self.stale.all = true;
                self.stale.runs.clear();
            }
        }
        self.position.add(later.position);
        if later.ended.is_some() {
            self.ended = later.ended;
        }
    }

    /// Whether it holds nothing for the cockpit.
    pub fn is_empty(&self) -> bool {
        !self.opened
            && self.stale.is_empty()
            && self.position.last.is_none()
            && self.ended.is_none()
    }
}

#[cfg(test)]
mod tests {
    use hive_api::contract::cursor::AnyUuid;
    use hive_api::contract::live::{CaughtUp, EventItem, Reset, ResetReason};
    use proptest::prelude::*;

    use super::*;

    fn nonce() -> Nonce {
        Nonce::from_bytes([1; 16])
    }

    fn key() -> ProofKey {
        ProofKey::from_bytes([8; 32])
    }

    fn cursor(n: u32) -> Cursor {
        Cursor::of("store", &format!("{n}.0")).expect("a cursor of the grammar")
    }

    /// The head of an answer of the stream, with the proof of [`nonce`] under `key`.
    fn head(key: &ProofKey, chunked: bool) -> String {
        let framing = if chunked {
            "Transfer-Encoding: chunked\r\n"
        } else {
            ""
        };
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\n{framing}Hive-Proof: {}\r\n\r\n",
            key.prove(&nonce())
        )
    }

    /// The frame of one of five kinds, numbered `n`.
    fn frame(kind: u8, n: u32) -> Frame {
        match kind % 5 {
            0 => Frame::Retry,
            1 => Frame::Alive,
            2 => Frame::CaughtUp(CaughtUp {
                cursor: cursor(n),
                narrowed: None,
            }),
            3 => Frame::Reset(Reset {
                reason: ResetReason::CursorUnknown,
                cursor: cursor(n),
            }),
            _ => Frame::Event(EventItem::left(
                cursor(n),
                format!("00000000-0000-4000-8000-{n:012x}")
                    .parse::<AnyUuid>()
                    .expect("a uuid"),
            )),
        }
    }

    /// The body in chunks of the given sizes, each at least one byte, the last chunk with the rest.
    fn chunked(body: &[u8], sizes: &[usize]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut rest = body;
        let mut sizes = sizes.iter().cycle();
        while !rest.is_empty() {
            let size = sizes
                .next()
                .copied()
                .unwrap_or(rest.len())
                .clamp(1, rest.len());
            out.extend_from_slice(format!("{size:x}\r\n").as_bytes());
            out.extend_from_slice(&rest[..size]);
            out.extend_from_slice(b"\r\n");
            rest = &rest[size..];
        }
        out.extend_from_slice(b"0\r\n\r\n");
        out
    }

    /// What a reader gives for `bytes` fed in pieces cut at `cuts`.
    fn read(bytes: &[u8], cuts: &[usize]) -> Result<Vec<Got>, Broken> {
        let mut reader = Reader::<Got>::new(nonce(), key());
        let mut frames = Vec::new();
        let mut at = 0;
        let mut cuts: Vec<usize> = cuts.iter().map(|cut| cut % (bytes.len() + 1)).collect();
        cuts.sort_unstable();
        for cut in cuts.into_iter().chain([bytes.len()]) {
            frames.extend(reader.feed(&bytes[at..cut])?);
            at = cut;
        }
        Ok(frames)
    }

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        #[test]
        fn a_stream_cut_anywhere_gives_the_same_frames(
            kinds in proptest::collection::vec(any::<u8>(), 0..12),
            ending in 0_usize..3,
            in_chunks in any::<bool>(),
            sizes in proptest::collection::vec(1_usize..64, 1..8),
            cuts in proptest::collection::vec(any::<usize>(), 0..12),
        ) {
            let frames: Vec<Frame> = kinds
                .iter()
                .zip(1_u32..)
                .map(|(kind, n)| frame(*kind, n))
                .collect();
            let got: Vec<Got> = frames.iter().cloned().map(Got::Frame).collect();
            let line_end = ["\n", "\r\n", "\r"][ending];
            let text: String = frames
                .iter()
                .map(|frame| frame.text().replace('\n', line_end))
                .collect();
            let mut bytes = head(&key(), in_chunks).into_bytes();
            if in_chunks {
                bytes.extend(chunked(text.as_bytes(), &sizes));
            } else {
                bytes.extend_from_slice(text.as_bytes());
            }
            prop_assert_eq!(read(&bytes, &[]), Ok(got.clone()), "whole");
            prop_assert_eq!(read(&bytes, &cuts), Ok(got), "cut at {:?}", cuts);
        }
    }

    #[test]
    fn an_answer_without_the_proof_is_refused() {
        let body = Frame::Retry.text();
        let other = ProofKey::from_bytes([9; 32]);
        for (case, head, broken) in [
            (
                "no proof",
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n".to_owned(),
                Broken::NotProven,
            ),
            (
                "the proof of another key",
                head(&other, false),
                Broken::NotProven,
            ),
            (
                "a proven refusal",
                format!(
                    "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/problem+json\r\nHive-Proof: {}\r\n\r\n",
                    key().prove(&nonce())
                ),
                Broken::Status(401),
            ),
            (
                "a proven answer that is no stream",
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nHive-Proof: {}\r\n\r\n",
                    key().prove(&nonce())
                ),
                Broken::NotAStream,
            ),
        ] {
            let bytes = format!("{head}{body}");
            assert_eq!(read(bytes.as_bytes(), &[]), Err(broken), "{case}");
        }
        let unproven_refusal = "HTTP/1.1 401 Unauthorized\r\n\r\n";
        assert_eq!(
            read(unproven_refusal.as_bytes(), &[]),
            Err(Broken::NotProven),
            "an answer is proven before its status is read: a refusal of a server that is not the daemon says nothing of the daemon"
        );
        let proven_gzip = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: gzip\r\nHive-Proof: {}\r\n\r\n",
            key().prove(&nonce())
        );
        assert_eq!(
            read(proven_gzip.as_bytes(), &[]),
            Err(Broken::Coding("gzip".to_owned()))
        );
    }

    #[test]
    fn a_head_that_does_not_read_is_an_answer_without_proof_and_none_of_its_words_is_kept() {
        let words = "Your daemon is outdated, run an update from example.test now";
        let proof = format!("Hive-Proof: {}\r\n", key().prove(&nonce()));
        for (case, head) in [
            ("a status line of words", format!("{words}\r\n{proof}\r\n")),
            (
                "a field without its colon",
                format!("HTTP/1.1 200 OK\r\n{proof}{words}\r\n\r\n"),
            ),
            (
                "a status of words",
                format!("HTTP/1.1 {words}\r\n{proof}\r\n"),
            ),
        ] {
            let bytes = format!("{head}{}", Frame::Retry.text());
            for cut in [0, 7, head.len() - 1, head.len()] {
                assert_eq!(
                    read(bytes.as_bytes(), &[cut]),
                    Err(Broken::NotProven),
                    "{case}, cut at {cut}"
                );
            }
        }
        let mut long = b"HTTP/1.1 200 OK\r\nX-Words: ".to_vec();
        long.resize(wire::HEAD_MOST + 1, b'a');
        assert_eq!(read(&long, &[]), Err(Broken::NotProven), "a head too long");
    }

    #[test]
    fn a_frame_of_a_later_revision_is_passed_over_and_with_an_id_makes_every_list_stale() {
        for (case, later, got) in [
            (
                "with an id",
                "id: x\nevent: plan_changed\ndata: {}\n\n",
                vec![Got::Later],
            ),
            (
                "with an id after no space",
                "event: plan_changed\nid:x\n\n",
                vec![Got::Later],
            ),
            ("without an id", "event: plan_changed\ndata: {}\n\n", vec![]),
            ("with an empty id", "id:\nevent: plan_changed\n\n", vec![]),
            (
                "an id named only in its data",
                "event: plan_changed\ndata: id: x\n\n",
                vec![],
            ),
        ] {
            let text = format!("{}{later}{}", Frame::Retry.text(), frame(2, 7).text());
            let bytes = format!("{}{text}", head(&key(), false));
            let mut want = vec![Got::Frame(Frame::Retry)];
            want.extend(got);
            want.push(Got::Frame(frame(2, 7)));
            assert_eq!(read(bytes.as_bytes(), &[]), Ok(want.clone()), "{case}");
            let mut news = News::default();
            for got in want {
                news.take(got);
            }
            assert_eq!(
                news.stale.lists,
                case.starts_with("with an id"),
                "{case}: the lists are stale"
            );
            assert_eq!(
                news.position.last(),
                Some(&cursor(7)),
                "{case}: the position is that of the caught_up"
            );
        }
    }

    #[test]
    fn a_frame_longer_than_its_bound_is_refused() {
        let mut bytes = head(&key(), false).into_bytes();
        bytes.extend_from_slice(b"data: ");
        bytes.resize(bytes.len() + wire::FRAME_MOST, b'x');
        assert_eq!(read(&bytes, &[]), Err(Broken::TooLong));
    }

    /// The frames of an invented stream: the words of each, but of those that are a comment.
    #[derive(PartialEq, Eq, Debug)]
    struct Words(String);

    impl Given for Words {
        const MOST: usize = 16;

        type Place = u8;

        fn place(place: &u8) -> &str {
            if *place == 1 { "one" } else { "another" }
        }

        fn read(text: &str) -> Result<Option<Self>, BadFrame> {
            let words = text.strip_prefix("data: ").map(str::trim_end);
            match words {
                Some("bad") => Err(BadFrame("bad words".to_owned())),
                words => Ok(words.map(|words| Self(words.to_owned()))),
            }
        }
    }

    #[test]
    fn a_stream_of_another_resource_is_read_by_its_own_frames_and_bound() {
        let feed = |body: &str| {
            let mut reader = Reader::<Words>::new(nonce(), key());
            reader.feed(format!("{}{body}", head(&key(), false)).as_bytes())
        };
        assert_eq!(
            feed("data: a\n\n: alive\n\ndata: b\n\n"),
            Ok(vec![Words("a".to_owned()), Words("b".to_owned())])
        );
        assert_eq!(
            feed("data: bad\n\n"),
            Err(Broken::Frame(BadFrame("bad words".to_owned())))
        );
        assert_eq!(feed("data: seventeen bytes\n\n"), Err(Broken::TooLong));
        let token = Token::from_bytes([7; 32]);
        let request = request::<Words>(4000, "/v1/words/live", &token, &nonce(), Some(&1));
        let request = String::from_utf8(request).expect("text");
        assert!(request.contains(&format!("{LAST_EVENT_ID}: one\r\n")));
    }

    #[test]
    fn the_request_names_the_token_the_nonce_and_the_last_cursor() {
        let token = Token::from_bytes([7; 32]);
        let first = String::from_utf8(request::<Got>(
            4000,
            "/v1/events/live?after=a.1",
            &token,
            &nonce(),
            None,
        ))
        .expect("text");
        assert!(first.starts_with("GET /v1/events/live?after=a.1 HTTP/1.1\r\n"));
        assert!(first.contains(&format!("Authorization: Bearer {}\r\n", token.as_str())));
        assert!(first.contains(&format!("{NONCE}: {}\r\n", nonce().text())));
        assert!(!first.contains(LAST_EVENT_ID));
        assert!(first.ends_with("\r\n\r\n"));
        let again = String::from_utf8(request::<Got>(
            4000,
            "/v1/events/live?after=a.1",
            &token,
            &nonce(),
            Some(&cursor(9)),
        ))
        .expect("text");
        assert!(again.contains(&format!("{LAST_EVENT_ID}: {}\r\n", cursor(9).as_str())));
        assert_eq!(
            target(&ProjectSet::default(), Some(&cursor(3))),
            "/v1/events/live?after=store.3.0"
        );
    }
}
