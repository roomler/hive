//! Which entries of `sanitizer.toml` hold at the doors of Hive: those to which the person said yes in the inbox
//! (`crate::sanitizer::consent`). The daemon knows them, so the command asks the daemon of the home. It works without
//! one all the same, and then says that nobody can tell.
//!
//! The log has each yes, whether the inbox is served or not, but for one that was given within the last minute, which
//! the next tick of the daemon records. So the command reads the log, and asks the inbox for the item of an entry that
//! it does not find there, whose answer it reads as the daemon does ([`Asking::says`]). The inbox is served while the
//! setting steer is on, and nobody can say yes while it is off.
//!
//! A daemon that refuses to say it is not one that did not answer. A yes is the person's to read, so the daemon may
//! refuse it to whoever runs the command, and the command then says so, in the words of the daemon. No yes is taken
//! as given there ([`Yeses::refused`]).

use std::collections::BTreeSet;
use std::io;
use std::path::Path;
use std::time::Duration;

use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::inbox::InboxItemView;
use hive_api::contract::live::{EventItem, EventPage};
use hive_api::contract::views::One;
use hive_core::event::{Data, ReadEvent};
use hive_core::needs::NeedsYouId;
use hive_registry::kinds::sanitizer::{AllowedText, FILE};

use crate::cli::client::{Answered, Client};
use crate::cli::out::text::printable;
use crate::sanitizer::allowed::AllowKey;
use crate::sanitizer::consent::{self, Asking, Found, Spent, Yes};
use crate::sanitizer::{at_lines, without_a_yes};

/// How long the command waits for one answer.
const WAIT: Duration = Duration::from_secs(5);

/// The events that say it, as many of them on a page as the API gives.
const PAGE: &str = "/v1/events?kind=secret.allowed,secret.allowance_ended&limit=1000";

/// The most pages that are read. A file allows 256 texts at the most, so what lies behind them is of entries that
/// went long ago, but for a person who allows without end.
const PAGES: usize = 16;

/// What the daemon says of the yeses of the person.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Yeses {
    /// Those that the person gave.
    given: BTreeSet<Yes>,
    /// Those of them that hold no more, since their entry left the file.
    spent: Spent,
    /// Those that nobody asked the person for yet.
    unasked: BTreeSet<Yes>,
    /// Whether the inbox is not served, since the setting steer is off, so that nobody can be asked.
    is_off: bool,
    /// The problem of the daemon where it refused to say it. Then nothing else is known, and no entry has a yes here.
    refused: Option<Problem>,
}

impl Yeses {
    /// The yes that `entry` needs now.
    fn to(&self, entry: &AllowedText) -> Yes {
        Yes::now(entry, &self.spent)
    }

    /// Those of a daemon that refused to say them with this problem.
    fn refused(problem: Problem) -> Self {
        Self {
            refused: Some(problem),
            ..Self::default()
        }
    }

    /// Whether the person said yes to `entry`, and it holds.
    fn holds(&self, entry: &AllowedText) -> bool {
        self.given.contains(&self.to(entry))
    }
}

/// What the daemon of `home` says of the yeses to `entries`, or `None` where none said it. It does not wait for a
/// daemon that starts.
pub fn given(home: &Path, entries: &[AllowedText]) -> Option<Yeses> {
    if entries.is_empty() {
        return None;
    }
    given_by(&Client::find(home).ok()?, home, entries)
}

/// The same, asked of the daemon that `client` found.
pub fn given_by(client: &Client, home: &Path, entries: &[AllowedText]) -> Option<Yeses> {
    let key = AllowKey::of(home).ok().flatten();
    said_to(entries, key.as_ref(), |target| {
        client.ask("GET", target, b"", WAIT)
    })
}

/// The same, where `asks` gives the answer to a read. Without the key of the home nobody is asked about an entry
/// (`HomeSanitizer::asks`), so the inbox is not read.
fn said_to(
    entries: &[AllowedText],
    key: Option<&AllowKey>,
    mut asks: impl FnMut(&str) -> io::Result<Answered>,
) -> Option<Yeses> {
    let mut yeses = match in_the_log(&mut asks) {
        Ok(yeses) => yeses,
        Err(unread) => return unread.said(),
    };
    let Some(key) = key else {
        return Some(yeses);
    };
    for entry in entries {
        if yeses.holds(entry) {
            continue;
        }
        let mut asking = Asking::of(entry.clone(), key, &yeses.spent);
        let found = asking.found(|asking, item| {
            let answered = asks(&of_the_inbox(item)).map_err(|_| Unread::Unsaid)?;
            match answered.status {
                200 => {}
                404 => return Ok(None),
                501 => return Err(Unread::NotServed),
                _ => return Err(Unread::of(&answered)),
            }
            let one: One<InboxItemView> =
                serde_json::from_slice(&answered.body).map_err(|_| Unread::Unsaid)?;
            let answer = one.item.answer.as_ref();
            let answer = answer.map(|given| (&given.by, given.choice));
            Ok(Some((asking.says(&one.item.question, answer), ())))
        });
        match found {
            Ok(Found::Yes(())) => {
                yeses.given.insert(asking.yes);
            }
            Ok(Found::NoYes) => {}
            Ok(Found::Nothing) => {
                yeses.unasked.insert(asking.yes);
            }
            Err(Unread::NotServed) => {
                yeses.is_off = true;
                break;
            }
            Err(unread) => return unread.said(),
        }
    }
    Some(yeses)
}

/// Why an item of the inbox, or the log, was not read.
enum Unread {
    /// The inbox is not served.
    NotServed,
    /// The daemon did not say it.
    Unsaid,
    /// The daemon refused to say it.
    Refused(Problem),
}

impl Unread {
    /// Why `answered`, which is no success, holds nothing: a refusal where its body is a problem.
    fn of(answered: &Answered) -> Self {
        serde_json::from_slice(&answered.body).map_or(Self::Unsaid, Self::Refused)
    }

    /// What is known of the yeses then: nothing, whatever was read before it.
    fn said(self) -> Option<Yeses> {
        match self {
            Self::Refused(problem) => Some(Yeses::refused(problem)),
            Self::NotServed | Self::Unsaid => None,
        }
    }
}

/// The route of `item`.
fn of_the_inbox(item: NeedsYouId) -> String {
    format!("/v1/inbox/{item}")
}

/// Each yes that the log has, and each of which it says that it is spent, also where neither the daemon nor this build
/// reads all of the event that says it ([`Spent`]).
fn in_the_log(asks: &mut impl FnMut(&str) -> io::Result<Answered>) -> Result<Yeses, Unread> {
    let mut yeses = Yeses::default();
    let mut target = PAGE.to_owned();
    for _ in 0..PAGES {
        let answered = asks(&target).map_err(|_| Unread::Unsaid)?;
        if answered.status != 200 {
            return Err(Unread::of(&answered));
        }
        let page: EventPage = serde_json::from_slice(&answered.body).map_err(|_| Unread::Unsaid)?;
        for item in &page.items {
            match item {
                EventItem::Read { event, .. } => {
                    let Ok(event) = event.read() else { continue };
                    yeses.spent.extend(consent::end_of(&event));
                    if let ReadEvent::Read(event) = event
                        && let Data::SecretAllowed(_) = event.data
                    {
                        yeses.given.insert(Yes(event.id));
                    }
                }
                EventItem::Unread { unread, .. } if consent::is_an_end(unread.kind.as_ref()) => {
                    yeses.spent.extend([*unread.id.0.as_bytes()]);
                }
                _ => {}
            }
        }
        let Some(next) = page.next else { break };
        target = format!("{PAGE}&after={}", next.as_str());
    }
    Ok(yeses)
}

/// What the person is told of the entries `allowed`, where the daemon knows of `yeses`: at which lines one stands that
/// has none, or that nobody can say it, or that the daemon refused to. `None` where each has one, and where the file
/// allows nothing.
pub fn said(allowed: &[AllowedText], yeses: Option<&Yeses>) -> Option<String> {
    let lines_of_all = || at_lines(allowed.iter().map(|one| one.line));
    match yeses {
        _ if allowed.is_empty() => None,
        Some(Yeses {
            refused: Some(problem),
            ..
        }) => {
            let lines = lines_of_all();
            let whose = if problem.error == ErrorCode::OriginRefused {
                ". It is the person's to read, in a terminal of their own"
            } else {
                ""
            };
            Some(format!(
                "the daemon of the home refused to say whether what `{FILE}` allows {lines} has the yes of the person \
                 in the inbox{whose}. Without it Hive holds the text in its sessions and in what it stores. The daemon \
                 says: {}",
                printable(&problem.message)
            ))
        }
        Some(yeses) => {
            let line = without_a_yes(allowed.iter().filter(|one| !yeses.holds(one)))?;
            if yeses.is_off {
                return Some(format!(
                    "{line}. Nobody can ask you about it while the setting steer is off"
                ));
            }
            let unasked = allowed
                .iter()
                .filter(|one| yeses.unasked.contains(&yeses.to(one)));
            let mut lines = unasked.map(|one| one.line).peekable();
            if lines.peek().is_none() {
                return Some(line);
            }
            let lines = at_lines(lines);
            Some(format!(
                "{line}. You were not asked yet about what stands {lines}: the log of the daemon says why where that \
                 stays so"
            ))
        }
        None => {
            let lines = lines_of_all();
            Some(format!(
                "nobody can say now whether what `{FILE}` allows {lines} has the yes of the person in the inbox, since \
                 no daemon of the home answered. Without it Hive holds the text in its sessions and in what it stores"
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use hive_api::contract::inbox::{AnswerInForce, ItemState, WayView};
    use hive_core::body::BodyRef;
    use hive_core::decider::Decider;
    use hive_core::event::EventId;
    use hive_core::id::{NodeId, PersonId, RANDOM_BYTES};
    use hive_core::needs::NeedsYouKind;
    use hive_core::time::Timestamp;
    use hive_rules::sanitizer::patterns::TextPrint;
    use sha2::{Digest as _, Sha256};

    use super::*;

    /// The entry of the `n`-th millisecond, at the line `line`.
    fn entry(n: i64, line: u32) -> AllowedText {
        AllowedText {
            pattern: "shop".parse().expect("a name"),
            print: "0".repeat(64).parse::<TextPrint>().expect("a print"),
            at: Timestamp::from_unix_millis(n).expect("a time"),
            note: "a test".to_owned(),
            line,
        }
    }

    /// The yes that `entry` needs where none was spent.
    fn first(entry: &AllowedText) -> Yes {
        Yes::now(entry, &Spent::default())
    }

    /// The key of the home of the test.
    fn key() -> AllowKey {
        AllowKey::new([7; 32])
    }

    /// What is asked about `entry` where none was spent.
    fn asking(entry: &AllowedText) -> Asking {
        Asking::of(entry.clone(), &key(), &Spent::default())
    }

    /// What a daemon says that knows the first yes to each of `given`, and that those to `spent` are spent.
    fn yeses_to(given: &[&AllowedText], spent: &[&AllowedText]) -> Yeses {
        let end = |one: &&AllowedText| *first(one).end().as_bytes();
        Yeses {
            given: given.iter().map(|one| first(one)).collect(),
            spent: spent.iter().map(end).collect(),
            ..Yeses::default()
        }
    }

    /// The command names the lines of the entries without a yes, says where nobody can tell, and nothing else.
    #[test]
    fn the_lines_of_the_entries_without_a_yes_are_said() {
        let (one, two) = (entry(1, 5), entry(2, 11));
        let both = [one.clone(), two.clone()];
        let with = |yeses: &[&AllowedText]| yeses_to(yeses, &[]);
        for (yeses, lines) in [
            (Some(with(&[])), Some("at lines 5, 11")),
            (Some(with(&[&one])), Some("at line 11")),
            (Some(with(&[&one, &two])), None),
            (
                None,
                Some("nobody can say now whether what `sanitizer.toml` allows at lines 5, 11"),
            ),
        ] {
            let words = said(&both, yeses.as_ref());
            assert_eq!(words.is_some(), lines.is_some(), "{words:?}");
            assert!(
                words
                    .unwrap_or_default()
                    .contains(lines.unwrap_or_default())
            );
        }
        assert_eq!(said(&[], None), None);
        assert_eq!(said(&[], Some(&with(&[&one]))), None);
    }

    /// A person, and a rule that takes what it is offered.
    fn deciders() -> (Decider, Decider) {
        let person = PersonId::new(entry(1, 1).at, [8; RANDOM_BYTES]);
        let rule = "takes-all".parse().expect("a name");
        (
            Decider::Person { person },
            Decider::Rule {
                rule,
                project: None,
            },
        )
    }

    /// A page of the log with the yes to each of `of`, and `next` as its next cursor.
    fn page(of: &[&AllowedText], next: &str) -> (u16, String) {
        let items = of.iter().map(|entry| {
            let (by, node) = (deciders().0, NodeId::new(entry.at, [7; RANDOM_BYTES]));
            let event = consent::given((entry, first(entry)), (by.into(), entry.at), node)
                .expect("an event");
            let text = serde_json::value::to_raw_value(&event).expect("its text");
            let cursor = "store.5".parse().expect("a cursor");
            EventItem::of(cursor, text, false).expect("an item").0
        });
        let items = serde_json::to_string(&items.collect::<Vec<_>>()).expect("the items");
        (
            200,
            format!(
                r#"{{"cursor":"store.9","at":"2030-01-01T00:00:00.000Z","narrowed":null,"items":{items},"next":{next}}}"#
            ),
        )
    }

    /// The item about `entry`, with the answer `choice` of `by` where there is one.
    fn item(entry: &AllowedText, answer: Option<(Decider, u32)>) -> (u16, String) {
        asked(entry, &consent::question(&asking(entry)), answer)
    }

    /// The same, where it asks `words`.
    fn asked(entry: &AllowedText, words: &str, answer: Option<(Decider, u32)>) -> (u16, String) {
        let digest = Sha256::digest(words);
        let digest: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        let question = BodyRef::try_from(format!("sha256:{digest}")).expect("a reference");
        let answer = answer.map(|(by, choice)| {
            let event = EventId::new(entry.at, [9; RANDOM_BYTES]);
            AnswerInForce::new(event, by, entry.at, Some(choice))
        });
        let item = InboxItemView {
            item: first(entry).item(),
            number: 1,
            kind: NeedsYouKind::Question {},
            question,
            options: Vec::new(),
            recommended: None,
            deadline: None,
            raised_at: entry.at,
            project: None,
            run: None,
            agent: None,
            session: None,
            state: ItemState::Open,
            answer,
            aside_until: None,
            blocked: 0,
            cold_at: None,
            late_costs: None,
            unpriced: false,
            way: WayView::Hive,
            rule_takes: None,
            said: None,
        };
        let cursor = "store.9".parse().expect("a cursor");
        let one = One {
            cursor,
            at: entry.at,
            item,
        };
        (200, serde_json::to_string(&one).expect("an item is JSON"))
    }

    /// What is read of `entries` where a daemon gives `answers`, one after the other, and what it was asked.
    fn read(entries: &[AllowedText], answers: &[(u16, String)]) -> (Option<Yeses>, Vec<String>) {
        let mut asked = Vec::new();
        let read = said_to(entries, Some(&key()), |target| {
            let answer = answers.get(asked.len()).cloned();
            asked.push(target.to_owned());
            let (status, body) = answer.ok_or(io::ErrorKind::NotFound)?;
            Ok(Answered {
                status,
                body: body.into_bytes(),
            })
        });
        (read, asked)
    }

    /// The log is read page by page, and the inbox is asked for the entries that it does not have, where it is served.
    /// The yes of a person alone is one.
    #[test]
    fn the_log_and_the_inbox_say_which_entries_have_a_yes() {
        let all: Vec<AllowedText> = (1..=7).map(|n| entry(i64::from(n), n)).collect();
        let (person, rule) = deciders();
        let gone = entry(9, 9);
        let pages = [
            page(&[&all[0], &gone], r#""store.7""#),
            page(&[&all[1]], "null"),
        ];
        let items = [
            item(&all[2], Some((person.clone(), 0))),
            (404, String::new()),
            item(&all[3], Some((person, 1))),
            item(&all[4], Some((rule, 0))),
            item(&all[5], None),
            (404, String::new()),
            (404, String::new()),
        ];
        let (yeses, asked) = read(&all, &[&pages[..], &items].concat());
        let known = [&all[0], &gone, &all[1], &all[2]];
        let known_now = Yeses {
            unasked: BTreeSet::from([first(&all[6])]),
            ..yeses_to(&known, &[])
        };
        assert_eq!(yeses, Some(known_now.clone()));
        let words = said(&all, Some(&known_now)).expect("some have no yes");
        assert!(
            words.contains("not asked yet about what stands at line 7:"),
            "{words}"
        );
        let mut targets = vec![PAGE.to_owned(), format!("{PAGE}&after=store.7")];
        for (one, reads) in all[2..].iter().zip([2, 1, 1, 2, 1]) {
            targets.extend(first(one).items().take(reads).map(of_the_inbox));
        }
        assert_eq!(asked, targets);
        // An inbox that is not served has no yes that the log does not have, and is asked once.
        let (yeses, asked) = read(&all, &[&pages[..], &[(501, String::new())]].concat());
        let known_now = Yeses {
            is_off: true,
            ..yeses_to(&known[..3], &[])
        };
        assert_eq!(yeses, Some(known_now.clone()));
        let words = said(&all, Some(&known_now)).expect("some have no yes");
        assert!(words.contains("while the setting steer is off"), "{words}");
        assert_eq!(asked.len(), 3);
    }

    /// An entry whose yes is spent has none, and the command asks for the item of the next one. So it is where the end is
    /// one of a later version, which the daemon gives unread, or gives as one that this build does not read.
    #[test]
    fn a_yes_that_is_spent_is_none() {
        let one = entry(1, 5);
        let spent = Spent::from_iter([*first(&one).end().as_bytes()]);
        let node = NodeId::new(one.at, [7; RANDOM_BYTES]);
        let end = consent::ended(first(&one), one.at, node).expect("an event");
        let end = serde_json::to_string(&end).expect("its text");
        let later = end.replacen(
            r#""data":{"#,
            r#""data":{"why":"a word of a later version","#,
            1,
        );
        assert_ne!(end, later);
        let given = |text: &str| {
            let cursor = "store.6".parse().expect("a cursor");
            let text = serde_json::value::RawValue::from_string(text.to_owned()).expect("JSON");
            let item = EventItem::of(cursor, text, false).expect("an item").0;
            serde_json::to_string(&item).expect("it is JSON")
        };
        let (known, unread) = (given(&end), given(&later));
        assert!(unread.contains(r#""state":"unread""#), "{unread}");
        // A daemon of a later version reads it, and gives it as an event that it knows.
        let read_there = known.replacen(&end, &later, 1);
        assert_ne!(read_there, known, "{known}");
        for end in [known, unread, read_there] {
            let (status, logged) = page(&[&one], "null");
            let logged = logged.replacen(r#"],"next""#, &format!(r#",{end}],"next""#), 1);
            let answers = [(status, logged), (404, String::new())];
            let (yeses, asked) = read(std::slice::from_ref(&one), &answers);
            let yeses = yeses.expect("the daemon said it");
            assert!(!yeses.holds(&one), "{end}");
            let next = Yes::now(&one, &spent);
            let known = Yeses {
                unasked: BTreeSet::from([next]),
                ..yeses_to(&[&one], &[&one])
            };
            assert_eq!(yeses, known, "{end}");
            assert_eq!(asked[1..], [of_the_inbox(next.item())]);
            assert!(said(std::slice::from_ref(&one), Some(&yeses)).is_some());
        }
    }

    /// A yes to other words than those of the entry is none, as it is none for a door. The command then reads the next item
    /// of the entry.
    #[test]
    fn a_yes_to_other_words_is_none() {
        let one = entry(1, 5);
        let person = deciders().0;
        let other = |choice| asked(&one, "Did you allow it?", Some((person.clone(), choice)));
        let items: Vec<String> = first(&one).items().take(3).map(of_the_inbox).collect();
        let none = || (404, String::new());
        for (answers, holds, reads) in [
            (vec![other(0), none()], false, 2),
            (vec![other(0), item(&one, None), none()], false, 3),
            (
                vec![other(0), item(&one, Some((person.clone(), 0))), none()],
                true,
                3,
            ),
            (vec![other(1)], false, 1),
        ] {
            let answers = [&[page(&[], "null")][..], &answers].concat();
            let (yeses, asked) = read(std::slice::from_ref(&one), &answers);
            assert_eq!(yeses.expect("the daemon said it").holds(&one), holds);
            assert_eq!(asked[1..], items[..reads]);
        }
    }

    /// A daemon that refuses to say it did answer, and the command says so with the words of its problem: before the log,
    /// after a page of it and at an item of the inbox. What was read before the refusal gives no entry a yes.
    #[test]
    fn a_refusal_is_told_from_no_answer_and_gives_no_yes() {
        const WHY: &str = "Only the person reads the events.\u{1b}[2J Read them elsewhere.";
        let all = [entry(1, 5), entry(2, 11)];
        let refuses = |status, error| {
            let problem = Problem::new(error, WHY);
            (status, serde_json::to_string(&problem).expect("it is JSON"))
        };
        for (status, error, is_the_persons) in [
            (403, ErrorCode::OriginRefused, true),
            (403, ErrorCode::HostRefused, false),
            (503, ErrorCode::Busy, false),
        ] {
            for before in [
                vec![],
                vec![page(&[&all[0], &all[1]], r#""store.7""#)],
                vec![page(&[&all[0]], "null")],
            ] {
                let answers = [&before[..], &[refuses(status, error)]].concat();
                let (yeses, asked) = read(&all, &answers);
                assert_eq!(asked.len(), answers.len());
                let yeses = yeses.expect("the daemon answered");
                assert!(!all.iter().any(|one| yeses.holds(one)), "{yeses:?}");
                let words = said(&all, Some(&yeses)).expect("no entry has a yes");
                assert!(
                    words.starts_with(
                        "the daemon of the home refused to say whether what `sanitizer.toml` allows at lines 5, 11 has"
                    ),
                    "{words}"
                );
                assert_eq!(
                    words.contains("the person's to read, in a terminal of their own"),
                    is_the_persons,
                    "{words}"
                );
                let ends = format!("The daemon says: {}", printable(WHY));
                assert!(words.ends_with(&ends), "{words}");
                assert_eq!(said(&[], Some(&yeses)), None);
            }
        }
    }

    /// Without the key of the home nobody is asked, and the log alone says what holds.
    #[test]
    fn without_the_key_the_log_alone_is_read() {
        let all = [entry(1, 1), entry(2, 2)];
        let mut reads = 0;
        let yeses = said_to(&all, None, |_| {
            reads += 1;
            let (status, body) = page(&[&all[0]], "null");
            Ok(Answered {
                status,
                body: body.into_bytes(),
            })
        });
        assert_eq!((yeses, reads), (Some(yeses_to(&[&all[0]], &[])), 1));
    }

    /// Where the daemon does not say all of it, nobody can tell.
    #[test]
    fn nobody_can_tell_where_the_daemon_does_not_say_it() {
        let all = [entry(1, 1), entry(2, 2)];
        let (whole, none) = (page(&[], "null"), item(&all[0], None));
        for answers in [
            vec![],
            vec![(503, String::new())],
            vec![(200, "{}".to_owned())],
            vec![page(&[&all[0]], r#""store.7""#)],
            vec![whole.clone()],
            vec![whole.clone(), none.clone(), (503, String::new())],
            vec![whole, none, (200, "{}".to_owned())],
        ] {
            let (yeses, asked) = read(&all, &answers);
            assert_eq!(yeses, None, "{answers:?}");
            assert!(asked.len() <= answers.len() + 1, "{asked:?}");
        }
    }
}
