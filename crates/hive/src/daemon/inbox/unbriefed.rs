//! A launch that the end of the daemon cut before the session had its brief: what the inbox then says of it.
//!
//! A launch is recorded as `session.launched` before anything is done. The daemon then starts the harness, and gives it
//! the brief as its first prompt. Where the daemon ends in between, the harness waits for words that nobody sends, while
//! the person takes the session for one that works. So the part that holds it (`launched/part.rs`) ends such a session as
//! the daemon starts again, and says it through [`Write::not_briefed`](crate::daemon::served::Write::not_briefed), and the
//! person has an item. The brief is not sent late: the person may have launched the same again meanwhile, and two sessions
//! would then work on the same files.
//!
//! **The item** is a question that recommends nothing, so no standing rule takes it, and it stands at the run, both as
//! that of a stop and for its reasons (`unstopped.rs`). There is one of each launch at the most, however often the part
//! says it. It repeats the brief, which no surface shows otherwise, and gives the command that starts a session. It does not
//! name the folder: no event holds the path of a workspace.
//!
//! **Nothing is written of what the log does not hold**: a session that Hive did not launch, or one that has no end.
//!
//! **It goes** as the person answers it, and by itself after [`STANDS`].
//!
//! With the setting steer off no item is raised, as no other is.

use hive_core::body::BodyRef;
use hive_core::event::{Data, Event, EventId};
use hive_core::id::{AgentId, ExternalId, RunId, SessionId};
use hive_core::needs::{NeedsYouId, NeedsYouKind, NeedsYouOption, RaisedItem, RaisedItemFields};
use hive_core::time::Duration;
use hive_orch::inbox::record::Inbox;
use hive_store::contract::Blobs;

use super::unstopped::Ends;
use super::{Around, Unwritten, Words, event};

/// How long an item stands, in milliseconds: a day.
pub const STANDS: u64 = 86_400_000;

/// The most characters of a brief, or of what else the person said, that an item repeats.
const SHOWN: usize = 1_000;

/// A launch whose session never had its brief, and which Hive ended.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotBriefed {
    /// The session.
    pub session: SessionId,
    /// Its run.
    pub run: RunId,
    /// Its agent.
    pub agent: AgentId,
    /// The event that records the launch.
    pub launch: EventId,
    /// The brief that it never had, where the log names one.
    pub brief: Option<BodyRef>,
}

/// The one option of the items, with what follows it.
const SEEN: (&str, &str) = (
    "I have seen it",
    "The point leaves the inbox. Hive does nothing more about this launch.",
);

/// The command that starts a session, on the last line of the question.
pub const AGAIN: &str = "hive steer launch --brief \"...\"";

/// The id of the item about the launch that `launch` records.
fn item_of(session: SessionId, launch: EventId) -> Option<NeedsYouId> {
    let named = ExternalId::from_reported(&format!("hive:launch:{launch}")).ok()?;
    Some(NeedsYouId::derived(session, &named))
}

/// As much of `words` as an item repeats, and how many there are where that is not all.
pub(super) fn shown(words: &str) -> String {
    let (shown, all) = (words.chars().take(SHOWN), words.chars().count());
    let rest = if all > SHOWN {
        format!(" ... ({all} characters in all)")
    } else {
        String::new()
    };
    format!("{}{rest}", shown.collect::<String>())
}

/// The question of the item about the launch of `session`, whose brief was `brief` where the store still holds it. The
/// command stands on the last line alone, so that no surface breaks it between two rows.
fn question(session: SessionId, brief: Option<&str>) -> String {
    let brief = brief.map(str::trim).filter(|brief| !brief.is_empty());
    let read = brief.map_or_else(String::new, |brief| {
        format!(" The brief was:\n{}", shown(brief))
    });
    format!(
        "Hive launched the session {session}, and the daemon ended before the session had its brief. \
         Hive ends such a session: it did no work. \
         Hive does not start it again by itself, since you may have done that meanwhile. \
         To start it again, go to the folder in which it was to work, and give it the brief once more, \
         by the command on the last line.{read}\n{AGAIN}"
    )
}

/// The events of a launch whose session never had its brief, as `told` says it (the module doc), by what the log says of
/// its session (`ends`) and the `inbox` as the writer sees them.
///
/// # Errors
///
/// Where the store takes no body, or an event cannot be made.
pub fn told(
    told: NotBriefed,
    (ends, inbox): (&Ends, &Inbox),
    blobs: &mut dyn Blobs,
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    let NotBriefed {
        session,
        run,
        agent: _,
        launch,
        brief,
    } = told;
    let item = item_of(session, launch).filter(|item| inbox.entry(*item).is_none());
    let Some(item) = item.filter(|_| ends.is_over()) else {
        return Ok(Vec::new());
    };
    let at = around.clock.now();
    let brief = brief.and_then(|brief| blobs.get(&brief).ok());
    let brief = brief.and_then(|brief| String::from_utf8(brief).ok());
    let mut body = |words: &str| Words::of(around.sanitizer, words).body(blobs, around.entropy);
    let raised = RaisedItem::new(RaisedItemFields {
        id: item,
        kind: NeedsYouKind::Question {},
        question: body(&question(session, brief.as_deref()))?,
        options: vec![NeedsYouOption {
            text: body(SEEN.0)?,
            then: body(SEEN.1)?,
        }],
        recommended: None,
        deadline: Duration::from_millis(STANDS)
            .ok()
            .and_then(|stands| at.checked_add(stands)),
    })
    .map_err(Unwritten::Item)?;
    let place = (Some(run), None, None, None);
    let raised = Data::NeedsYouRaised(raised);
    Ok(vec![event(around, at, place, None, raised)?])
}

#[cfg(test)]
mod tests {
    use hive_core::id::RANDOM_BYTES;
    use hive_core::time::Timestamp;

    use super::*;

    /// The question repeats the brief, the start of one that is long, and ends with the command alone on its line. It does
    /// so without a brief as well.
    #[test]
    fn the_question_repeats_the_brief_and_ends_with_the_command() {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let session = SessionId::new(at, [1; RANDOM_BYTES]);
        let long = "\u{e4}".repeat(SHOWN + 1);
        let cut = format!(
            "{} ... ({} characters in all)",
            "\u{e4}".repeat(SHOWN),
            SHOWN + 1
        );
        for (brief, says) in [
            (
                Some(" Count the jars.\nThen the lids. "),
                Some("Count the jars.\nThen the lids."),
            ),
            (Some(long.as_str()), Some(cut.as_str())),
            (Some(" \n"), None),
            (None, None),
        ] {
            let question = question(session, brief);
            let end = says.map_or_else(
                || format!("on the last line.\n{AGAIN}"),
                |says| format!("on the last line. The brief was:\n{says}\n{AGAIN}"),
            );
            assert!(question.ends_with(&end), "{question}");
        }
    }
}
