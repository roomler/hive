//! What is said where there is no conversation to read, or no more of one: the reason, and a sentence
//! with the way on.

use hive_api::contract::transcripts::{TranscriptUnread, UnreadWhy};

/// The reason `why` with its sentence, which each surface shows as it is.
pub fn says(why: UnreadWhy) -> TranscriptUnread {
    let says = match why {
        UnreadWhy::NoneListed => {
            "No transcript of this session lies in a folder that Hive follows. hive import transcripts <folder> makes it follow one."
        }
        UnreadWhy::NotLooked => {
            "Hive has not looked through every folder of the transcripts yet. The conversation comes once it has. If it does not, hive import transcripts <folder> says why Hive does not read that folder."
        }
        UnreadWhy::Gone => {
            "The transcript of this session is gone: the harness removes old ones, and Hive keeps no copy."
        }
        UnreadWhy::Refused => {
            "Another account can or could write the transcript of this session, or a folder above it, so Hive reads none of it. hive import transcripts <folder> says why, for the folder that Hive follows."
        }
        UnreadWhy::Locked => {
            "The system does not open the transcript at the moment, as while another program holds it. The conversation comes once it does."
        }
        UnreadWhy::OtherNode => {
            "This session runs on another node, and its transcript stays there. Open it in the Hive of that node."
        }
        UnreadWhy::NoReader => {
            "This build of Hive reads no transcripts of the harness of this session."
        }
        UnreadWhy::Unmasked => {
            "The vault guards values that Hive cannot tell in a text at the moment, so it shows none of the conversation. hive secrets check says why and mends it."
        }
        UnreadWhy::Other => "The transcript of this session does not read at the moment.",
    };
    TranscriptUnread {
        why,
        says: says.to_owned(),
    }
}

/// What is said on the page before which lines are held back: they stood in the file while another
/// account could write it.
pub fn held_back() -> TranscriptUnread {
    TranscriptUnread {
        why: UnreadWhy::Refused,
        says: "Another account could write this transcript when the lines before this one stood in it, so Hive shows none of them."
            .to_owned(),
    }
}
