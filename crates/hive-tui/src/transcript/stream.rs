//! The live stream of a conversation, as the reader of a connection takes it
//! ([`crate::live::Reader`]).

use hive_api::contract::cursor::TranscriptCursor;
use hive_api::contract::live::BadFrame;
use hive_api::contract::transcripts::TranscriptFrame;
use hive_core::id::{AgentId, SessionId};

use crate::live::Given;

/// The most bytes of one frame of the stream of a conversation. A frame ends at the line whose text
/// reaches `TEXT_OF_PAGE_MOST`, and one line may hold many texts, each up to `TEXT_MOST`. In JSON a
/// control character takes six bytes, so a frame of a terminal's output is several times as long as
/// its text.
pub const FRAME_MOST: usize = 64 * 1024 * 1024;

impl Given for TranscriptFrame {
    const MOST: usize = FRAME_MOST;

    type Place = TranscriptCursor;

    fn place(place: &TranscriptCursor) -> &str {
        place.as_str()
    }

    fn read(text: &str) -> Result<Option<Self>, BadFrame> {
        TranscriptFrame::read(text)
    }
}

/// The path of the pages of the conversation of `session`.
pub fn path(session: SessionId) -> String {
    format!("/v1/transcripts/{session}")
}

/// The target of the live stream of the conversation of `session`, or of its worker `agent`, after
/// `after` where it is given.
pub fn target(
    session: SessionId,
    agent: Option<AgentId>,
    after: Option<&TranscriptCursor>,
) -> String {
    let mut target = format!("{}/live", path(session));
    let agent = agent.map(|agent| ("agent", agent.to_string()));
    let after = after.map(|after| ("after", after.as_str().to_owned()));
    for (at, (name, value)) in agent.into_iter().chain(after).enumerate() {
        // An id and a cursor are made of letters that a query takes as they are.
        target.push(if at == 0 { '?' } else { '&' });
        target.push_str(&format!("{name}={value}"));
    }
    target
}

#[cfg(test)]
mod tests {
    use hive_api::contract::door::Token;
    use hive_api::contract::proof::{Nonce, ProofKey};
    use hive_api::contract::transcripts::{
        TranscriptCaughtUp, TranscriptReset, TranscriptResetReason,
    };

    use super::*;
    use crate::live::{Reader, request, wire};

    fn cursor(text: &str) -> TranscriptCursor {
        text.parse().expect("a cursor of the grammar")
    }

    #[test]
    fn the_reader_takes_the_frames_of_a_conversation_at_any_cut_and_passes_over_later_ones() {
        let (nonce, key) = (Nonce::from_bytes([1; 16]), ProofKey::from_bytes([8; 32]));
        let frames = [
            TranscriptFrame::Retry,
            TranscriptFrame::CaughtUp(TranscriptCaughtUp {
                cursor: cursor("120.a"),
            }),
            TranscriptFrame::Alive,
            TranscriptFrame::Reset(TranscriptReset {
                reason: TranscriptResetReason::Replaced,
                cursor: cursor("7.b"),
            }),
        ];
        let mut text = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nHive-Proof: {}\r\n\r\n",
            key.prove(&nonce)
        );
        for frame in &frames {
            text.push_str(&frame.text());
            text.push_str("id: 9.z\nevent: transcript_of_later\ndata: {}\n\n");
        }
        for step in [1, 7, text.len()] {
            let mut reader = Reader::<TranscriptFrame>::new(nonce, key.clone());
            let mut got = Vec::new();
            for bytes in text.as_bytes().chunks(step) {
                got.extend(reader.feed(bytes).expect("the stream reads"));
            }
            assert_eq!(got, frames, "in pieces of {step}");
        }
    }

    #[test]
    fn a_frame_may_be_longer_than_one_of_the_events() {
        const { assert!(<TranscriptFrame as Given>::MOST > 8 * wire::FRAME_MOST) };
    }

    #[test]
    fn a_connection_again_names_the_last_cursor_and_the_target_whose_conversation_it_is() {
        let session: SessionId = "019af463-8f9b-7004-8203-040506070809"
            .parse()
            .expect("an id");
        let agent: AgentId = "019af463-8f9b-7003-8203-040506070809"
            .parse()
            .expect("an id");
        assert_eq!(
            target(session, Some(agent), Some(&cursor("120.a"))),
            format!("/v1/transcripts/{session}/live?agent={agent}&after=120.a")
        );
        assert_eq!(
            target(session, None, Some(&cursor("120.a"))),
            format!("/v1/transcripts/{session}/live?after=120.a")
        );
        assert_eq!(
            target(session, None, None),
            format!("/v1/transcripts/{session}/live")
        );
        let asked = request::<TranscriptFrame>(
            4000,
            "/x",
            &Token::from_bytes([7; 32]),
            &Nonce::from_bytes([1; 16]),
            Some(&cursor("7.b")),
        );
        let asked = String::from_utf8(asked).expect("a request is text");
        assert!(asked.contains("Last-Event-ID: 7.b\r\n"), "{asked}");
    }
}
