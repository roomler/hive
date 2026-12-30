//! What the words of `hive answer` mean for an item, before anything is sent.
//!
//! Each word has one meaning (`docs/concepts/needs-you.md`, Where items come from, and how answers
//! go back):
//!
//! - `yes` and `no` alone answer a permission, and nothing else: they choose the option that lets
//!   the call run or the one that refuses it. The option is found by its words, which Hive wrote
//!   ([`PERMISSION_OPTIONS`]), and by its place for a refusal alone, below. Where no single option
//!   says so, `yes` and `no` choose nothing.
//! - A question of a session comes as a permission whose first option takes an answer ([`is_one`], by which
//!   the terminal UI tells it too). Any words answer it and go with that option, `yes`, `no` and a number
//!   among them, so no word there says yes or no to a tool. That option without words is refused, and
//!   `--option` with the number of the refusal leaves the question unanswered. A question that is not
//!   shown whole takes no words.
//! - `--option <n>` chooses the option numbered `n`, from 1, as the item is shown, and takes no
//!   words beside it.
//! - No permission is granted that is not shown whole: where the daemon does not hold the question
//!   or the words of one of the options, of the one that is not chosen as well, or gave only the
//!   start of them, only an option that is known to refuse the call is taken.
//! - A permission can be refused whatever is missing. Where the words of its last option are, that
//!   option is the refusal by the order in which Hive raises its options ([`PERMISSION_OPTIONS`]; an
//!   item whose call Hive does not hold has the refusal alone), which a daemon of a later revision
//!   keeps. It is the one meaning that a place gives, and `yes` never takes it: a place grants
//!   nothing.
//! - Any other words are the person's own, sent as they were typed. They answer no permission but such a
//!   question.
//!   A number alone is refused where the item offers options, since it reads as one of them.
//! - `--defer` takes a time in UTC, as `2026-12-06T10:30Z`, or a wait of a number and `m`, `h` or
//!   `d`, which counts from the time at which the daemon read the item.

use hive_api::contract::inbox::{AnswerRequest, InboxItemView, OptionSaid, WayView, Words as Said};
use hive_core::event::permission::PermissionVerdict;
use hive_core::needs::NeedsYouKind;
use hive_core::time::{Duration, Timestamp};
use hive_orch::inbox::source::PERMISSION_OPTIONS;
use hive_tui::actions::chat::question::is_one;

/// What the words of an answer ask, before the item is known.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Words {
    /// The number of `--option`, from 1.
    pub option: Option<u32>,
    /// The words, as they were typed, joined by a space; empty where none were given.
    pub text: String,
}

/// What the option at `place`, from 0, of the permission `item` does with the call: `None` for an
/// item of another kind, and where the words of the option are cut or not Hive's. Where they are
/// missing, the last option refuses the call ([`refuses_by_place`]), and any other says nothing.
pub fn verdict(item: &InboxItemView, place: u32) -> Option<PermissionVerdict> {
    if !matches!(item.kind, NeedsYouKind::Permission { .. }) {
        return None;
    }
    let place = usize::try_from(place).ok()?;
    let Some(said) = words_of(item, place) else {
        return refuses_by_place(item, place).then_some(PermissionVerdict::Deny);
    };
    let [(allow, _), (deny, _)] = PERMISSION_OPTIONS;
    match said.text.as_str() {
        _ if said.cut => None,
        text if text == allow => Some(PermissionVerdict::Allow),
        text if text == deny => Some(PermissionVerdict::Deny),
        _ => None,
    }
}

/// The words of the option at `place`, from 0, or `None` where the daemon does not hold them.
fn words_of(item: &InboxItemView, place: usize) -> Option<&Said> {
    item.said.as_ref()?.options.get(place)?.text.as_ref()
}

/// Whether the option at `place`, from 0, of a permission whose words are missing refuses the call:
/// it is the last of at most the two that Hive raises, and the one before it says nothing else than that the
/// call runs, or that it takes the answer to a question.
fn refuses_by_place(item: &InboxItemView, place: usize) -> bool {
    let offered = item.options.len();
    let [(allow, _), _] = PERMISSION_OPTIONS;
    place + 1 == offered
        && offered <= PERMISSION_OPTIONS.len()
        && ((0..place).all(|place| words_of(item, place).is_none_or(|said| said.text == allow))
            || is_one(item))
}

/// Whether the permission `item` can be refused alone: every option that it offers refuses the call.
fn refused_alone(item: &InboxItemView) -> bool {
    let mut places = (0..u32::MAX).take(item.options.len());
    !item.options.is_empty()
        && places.all(|place| verdict(item, place) == Some(PermissionVerdict::Deny))
}

/// Whether the option at `place`, from 0, of the permission `item` may be chosen: it refuses the call,
/// or the daemon gave the question and the words of every option whole, so that the person sees what
/// they let run, and what they could choose instead.
fn may_grant(item: &InboxItemView, place: u32) -> bool {
    let whole = |words: Option<&Said>| words.is_some_and(|words| !words.cut);
    verdict(item, place) == Some(PermissionVerdict::Deny)
        || item.said.as_ref().is_some_and(|said| {
            let option = |place| {
                let of: Option<&OptionSaid> = said.options.get(place);
                of.is_some_and(|of| whole(of.text.as_ref()) && whole(of.then.as_ref()))
            };
            whole(said.question.as_ref()) && (0..item.options.len()).all(option)
        })
}

/// What the person writes after `hive answer <item>` to refuse the permission `item`: `no`, or the option of
/// the refusal where the item is a question, at which `no` is a word of the answer.
pub fn refusal(item: &InboxItemView) -> String {
    if !is_one(item) {
        return "no".to_owned();
    }
    let offered = u32::try_from(item.options.len()).unwrap_or(u32::MAX);
    let place = (0..offered).find(|place| verdict(item, *place) == Some(PermissionVerdict::Deny));
    format!("--option {}", place.map_or(offered, |place| place + 1))
}

/// The option that answers the question `item` of a session, and the words that go with it: the first with
/// the words of the person, or the refusal with none.
fn to_question(item: &InboxItemView, words: &Words) -> Result<(u32, Option<String>), String> {
    let number = item.number;
    let offered = u32::try_from(item.options.len()).unwrap_or(u32::MAX);
    let refusal = refusal(item);
    if let Some(option) = words.option {
        let Some(place) = option.checked_sub(1).filter(|place| *place < offered) else {
            return Err(format!(
                "Item {number} offers {offered} options: --option takes a number from 1 to {offered}. A choice of its question is none of them: write that in words."
            ));
        };
        if verdict(item, place) == Some(PermissionVerdict::Deny) {
            return Ok((place, None));
        }
        if place > 0 {
            return Err(format!(
                "Item {number} asks a question, and what option {option} does to it is not known here: answer it in words, or in the session itself."
            ));
        }
    }
    if matches!(item.way, WayView::Attach { .. }) {
        return Err(format!(
            "Item {number} asks a question that the terminal of its session alone takes the answer to, as Hive did not launch the session."
        ));
    }
    let text = words.text.trim();
    if text.is_empty() {
        return Err(format!(
            "Item {number} asks a question, which your words answer, and none are given. Write them after the item: hive answer {} <your words>. {refusal} leaves it unanswered.",
            item.item
        ));
    }
    if !may_grant(item, 0) {
        return Err(format!(
            "Item {number} does not show the whole of its question, as words of it are missing or cut: {refusal} leaves it unanswered here, and it is answered in the session itself alone."
        ));
    }
    Ok((0, Some(text.to_owned())))
}

/// The body of `inbox.answer` for `item`, from the words, or the sentence that says why the words
/// answer nothing.
///
/// # Errors
///
/// A sentence for the person where the words choose no option that the item offers, or answer it in
/// a way that the module says it does not take.
pub fn body(item: &InboxItemView, words: &Words) -> Result<AnswerRequest, String> {
    let seen = item.answer.as_ref().map(|answer| answer.event);
    if is_one(item) {
        let (choice, text) = to_question(item, words)?;
        return Ok(AnswerRequest {
            choice: Some(choice),
            text,
            seen,
        });
    }
    let number = item.number;
    let offered = u32::try_from(item.options.len()).unwrap_or(u32::MAX);
    let lone = words.text.trim();
    let permission = matches!(item.kind, NeedsYouKind::Permission { .. });
    let verdict_asked = if lone.eq_ignore_ascii_case("yes") {
        Some(PermissionVerdict::Allow)
    } else if lone.eq_ignore_ascii_case("no") {
        Some(PermissionVerdict::Deny)
    } else {
        None
    };
    let (choice, text) = match (words.option, verdict_asked) {
        (Some(_), _) if offered == 0 => {
            return Err(format!(
                "Item {number} offers no option: say the answer in words."
            ));
        }
        (Some(place), _) if place == 0 || place > offered => {
            return Err(format!(
                "Item {number} offers {offered} options: --option takes a number from 1 to {offered}."
            ));
        }
        (Some(place), _) => (Some(place - 1), None),
        (None, Some(asked)) if permission => {
            let mut those = (0..offered).filter(|place| verdict(item, *place) == Some(asked));
            match (those.next(), those.next()) {
                (Some(place), None) => (Some(place), None),
                // The daemon offers the refusal alone where it cannot show the call.
                _ if asked == PermissionVerdict::Allow && refused_alone(item) => {
                    return Err(format!(
                        "Item {number} offers no yes, as it does not show the whole of what it asks to be allowed: no refuses it here, and it is allowed in the session itself alone."
                    ));
                }
                _ => {
                    return Err(format!(
                        "Item {number} does not say which of its options is {lone}: choose one with --option."
                    ));
                }
            }
        }
        (None, Some(_)) => {
            return Err(format!(
                "{lone} alone answers a permission, and item {number} asks for none: choose with --option, or say the answer in more words."
            ));
        }
        (None, None) if permission => {
            return Err(format!(
                "Item {number} asks for a permission: answer yes or no, or choose with --option."
            ));
        }
        (None, None) if offered > 0 && lone.bytes().all(|byte| byte.is_ascii_digit()) => {
            return Err(format!(
                "Item {number} offers options: choose one with --option, or say the answer in more words."
            ));
        }
        (None, None) if lone.is_empty() => {
            return Err(format!("Say the answer to item {number} in words."));
        }
        (None, None) => (None, Some(lone.to_owned())),
    };
    if permission && choice.is_some_and(|place| !may_grant(item, place)) {
        let refusable =
            (0..offered).any(|place| verdict(item, place) == Some(PermissionVerdict::Deny));
        let way = if refusable {
            "no refuses it here, and it is allowed in the session itself alone"
        } else {
            "answer it in the session itself"
        };
        return Err(format!(
            "Item {number} does not show the whole of what it asks to be allowed, as words of it are missing or cut: {way}."
        ));
    }
    Ok(AnswerRequest { choice, text, seen })
}

/// The time until which `--defer <until>` puts an item aside, given the time at which the daemon
/// read it, or `None` where the words are neither a time nor a wait.
pub fn until(words: &str, read_at: Timestamp) -> Option<Timestamp> {
    if let Some(at) = instant(words) {
        return Some(at);
    }
    let unit = words.chars().last()?;
    let minutes: u64 = match unit {
        'm' => 1,
        'h' => 60,
        'd' => 60 * 24,
        _ => return None,
    };
    let count = words.get(..words.len() - 1)?;
    if !count.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let count: u64 = count.parse().ok()?;
    let millis = count.checked_mul(minutes)?.checked_mul(60_000)?;
    read_at.checked_add(Duration::from_millis(millis).ok()?)
}

/// A time in UTC as a person writes it: `2026-12-06T10:30Z`, with its seconds and its milliseconds
/// or without them.
fn instant(words: &str) -> Option<Timestamp> {
    let time = words.strip_suffix('Z')?;
    ["", ".000", ":00.000"]
        .iter()
        .find_map(|rest| format!("{time}{rest}Z").parse().ok())
}
