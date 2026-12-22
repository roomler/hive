//! A model of what the person had in sight, held against drawn sequences of what may happen to an open
//! panel: keys at every pace, held keys, pastes, other sizes of the window, and other answers of the
//! inbox. An answer goes only for the item, the words, the option and the answer in force that stood in
//! the last frame, after a rest, with every line of a yes in sight at that size, and with no key but
//! Enter and those that move the words after the choice.
//!
//! The sequences are drawn from a fixed seed. The usual run draws few of them, and `PROPTEST_CASES`,
//! which is 256 where nothing sets it, draws a quarter of its number.

use std::cell::RefCell;
use std::collections::BTreeSet;

use proptest::prelude::*;
use proptest::sample::select;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

use super::*;
use crate::load::{Asked, Inbox, Loaded};

/// The other item of the inbox.
const OTHER: &str = "019af463-8f9b-7962-8203-040506070809";

/// What the daemon answers with these items in its inbox.
fn answers(items: &[InboxItemView]) -> (Loaded, Inbox) {
    let mut table = Table::new();
    let given = &mut table.answers;
    given.get_mut("/v1/installation").expect("its answer")["serves"] = json!(["inbox"]);
    let page =
        json!({"cursor": "m1.ab.7", "at": AT, "narrowed": null, "items": items, "next": null});
    given.insert("/v1/inbox".to_owned(), page);
    let (narrowing, stale) = (ProjectSet::default(), Stale::all());
    let loaded = load::load(&mut table, &narrowing, &stale, None).expect("the sample loads");
    let inbox = load::inbox(&mut table, &narrowing, &stale, &loaded).expect("it is asked");
    (loaded, inbox)
}

/// A cockpit and its screen.
struct Desk {
    cockpit: Cockpit,
    screen: TextScreen,
}

impl Desk {
    /// Draws the frame that `effects` ask for, which stands at `drawn`. Gives the call that they ask
    /// for: its path and its body.
    fn did(&mut self, effects: Vec<Effect>, drawn: u64) -> Option<(String, Value)> {
        if effects.contains(&Effect::Draw) {
            let holds = self
                .screen
                .draw(&self.cockpit.shown(&STEER))
                .expect("a frame");
            self.cockpit.drawn(at(drawn), holds);
        }
        effects.into_iter().find_map(|effect| match effect {
            Effect::Ask(ask) => Some((
                ask.target,
                serde_json::from_slice(&ask.body).unwrap_or_default(),
            )),
            _ => None,
        })
    }

    /// Hands the cockpit what a load read.
    fn gets(&mut self, loaded: Loaded, inbox: Inbox, now: u64) {
        for input in [
            Input::Inbox(Box::new(inbox)),
            Input::Loaded(Box::new(Ok(loaded))),
        ] {
            let effects = self.cockpit.on(input, at(now));
            assert!(self.did(effects, now).is_none(), "a load sends nothing");
        }
    }
}

/// One thing that happens.
#[derive(Clone, Debug)]
enum Op {
    /// A key: the gap before it, how long ago it was read as it is taken, and how long its frame takes.
    Key(Key, u64, u64, u64),
    /// The same key so many times, so far apart, as one that is held down.
    Held(Key, u8, u64),
    /// A person who reads the item to its end, and then presses these keys, each after a rest.
    Reads(&'static str),
    /// A paste that comes as keys.
    Letters(&'static str),
    /// A paste with its marks, and what comes as keys behind it.
    Paste(&'static str, &'static str),
    /// Another size, and whether the terminal says so.
    Size(u16, u16, bool),
    /// Another answer of the inbox ([`listing`]), and from 9 on one that was not read.
    Items(u8),
    /// A rest of the keys.
    Rest,
}

/// The item that is asked about.
#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Permission,
    /// A question of two options.
    Two,
    /// A question of twelve options, whose numbers have up to two digits.
    Twelve,
}

/// The lines of the question.
const LINES: usize = 22;

/// The item in one of its forms: 1 with other words, 2 with a question that the API cut, 3 with an
/// option that says not what it does, 4 taken by a rule, and 5 with an option that Hive does not know.
/// Each line of its words names the form and its place.
fn worded(what: What, form: u8) -> InboxItemView {
    let lines: Vec<String> = (0..LINES).map(|n| format!("v{form}q{n:02}")).collect();
    let question = lines.join("\n");
    let (yes, no) = (Some("allow"), Some("deny"));
    let mut shown = match (what, form) {
        (What::Permission, 5) => permission(Some(&question), &[yes, Some("allow always"), no]),
        (What::Permission, _) => permission(Some(&question), &[yes, no]),
        (What::Two, _) => permission(Some(&question), &[Some("one"), Some("two")]),
        (What::Twelve, _) => permission(Some(&question), &[Some("some"); 12]),
    };
    if what != What::Permission {
        shown.kind = item(json!({})).kind;
    }
    if let Some(said) = &mut shown.said {
        for (at, option) in said.options.iter_mut().enumerate() {
            let text = format!("v{form}t{at:02}");
            option.then = Some(Words { text, cut: false });
        }
        if form == 2 {
            said.question.as_mut().expect("words").cut = true;
        }
        if form == 3 {
            said.options[0].then = None;
        }
    }
    if form == 4 {
        let by_rule = json!({"event": SEEN, "by": {"kind": "rule", "rule": "late-yes"},
            "at": "2030-01-04T09:58:00.000Z", "choice": 0});
        let taken = item(json!({"state": "taken", "answer": by_rule}));
        (shown.state, shown.answer) = (taken.state, taken.answer);
    }
    shown
}

/// The lines of an item in a form that the person has to have had in sight before a yes.
fn lines_of(shown: &InboxItemView, form: u8) -> BTreeSet<String> {
    let options = shown
        .said
        .iter()
        .flat_map(|said| said.options.iter().enumerate());
    let thens = options
        .filter(|(_, option)| option.then.is_some())
        .map(|(at, _)| format!("v{form}t{at:02}"));
    (0..LINES)
        .map(|n| format!("v{form}q{n:02}"))
        .chain(thens)
        .collect()
}

/// The items of an answer of the inbox, and the form that the item has there: `None` where it left.
fn listing(what: What, n: u8) -> (Vec<InboxItemView>, Option<u8>) {
    let mut other = worded(what, 9);
    other.item = OTHER.parse().expect("an id");
    other.number = 8;
    match n {
        0 | 1 => (vec![worded(what, 0), other], Some(0)),
        2 => (vec![other, worded(what, 0)], Some(0)),
        3..=7 => (vec![worded(what, n - 2), other], Some(n - 2)),
        _ => (vec![other], None),
    }
}

fn op() -> impl Strategy<Value = Op> {
    let key = || {
        let often = [Key::Enter, Key::Char('1'), Key::Char('2'), Key::Char('a')];
        let moves = [Key::Char('j'), Key::Char('k'), Key::Down, Key::Up];
        let rare = [Key::Esc, Key::Space, Key::Other]
            .into_iter()
            .chain("wxi03d".chars().map(Key::Char));
        let often = [&often[..], &often[..3], &often[..2], &often[..1]].concat();
        select(
            often
                .into_iter()
                .chain(moves)
                .chain(rare)
                .collect::<Vec<Key>>(),
        )
    };
    let gap = select(vec![0, 1, 30, 200, SETTLE_MS - 1, SETTLE_MS, 2 * SETTLE_MS]);
    let (back, lag) = (
        select(vec![0, 0, 0, 0, 100, 900]),
        select(vec![0, 0, 0, 20, 900]),
    );
    let letters = [
        "1\r",
        "\r",
        "a1\r",
        "2\r\r",
        "12\r",
        "w yes\r\r",
        "1 do it\rnow\r",
    ];
    let pasted = (
        select(vec!["1\r", "yes", "\r\r"]),
        select(vec!["", "\r", "1\r"]),
    );
    prop_oneof![
        14 => (key(), gap, back, lag).prop_map(|(key, gap, back, lag)| Op::Key(key, gap, back, lag)),
        5 => (1_u8..50).prop_map(|count| Op::Held(Key::Char('j'), count, 5)),
        1 => (key(), 1_u8..10, select(vec![33_u64, 250, 660]))
            .prop_map(|(key, count, apart)| Op::Held(key, count, apart)),
        3 => select(vec!["1\r", "2\r", "12\r\r", "w no\r\r", "1", "2", ""]).prop_map(Op::Reads),
        1 => select(letters.to_vec()).prop_map(Op::Letters),
        1 => pasted.prop_map(|(text, rest)| Op::Paste(text, rest)),
        1 => (80_u16..110, 18_u16..60, any::<bool>()).prop_map(|(w, h, told)| Op::Size(w, h, told)),
        2 => (0_u8..10).prop_map(Op::Items),
        8 => Just(Op::Rest),
    ]
}

/// A frame: when it stood, its size, its text, and how many keys came before it.
struct Frame {
    at: u64,
    size: (u16, u16),
    text: String,
    keys: usize,
}

impl Frame {
    /// The question that the frame asks: the line that names the item, and the one that says what Enter
    /// sends.
    fn asks(&self) -> Option<(&str, &str)> {
        let line = |part: &str| {
            let line = self.text.lines().find(|line| line.contains(part))?;
            Some(line.trim_matches(|edge| "| +-".contains(edge)))
        };
        let sends = [
            "enter answers with option",
            "enter lets the call run",
            "enter refuses the call",
            "enter sends these words",
            "enter puts it aside for",
        ];
        let enter = sends.into_iter().find_map(line)?;
        Some((line("answer #").or_else(|| line("put #"))?, enter))
    }
}

/// How often each was sent.
#[derive(Default, Debug)]
struct Sent {
    refusals: u32,
    options: u32,
    words: u32,
    aside: u32,
}

/// Everything that a sequence did so far.
struct Seen {
    desk: Desk,
    what: What,
    /// The form of the item now.
    form: Option<u8>,
    size: (u16, u16),
    frames: Vec<Frame>,
    /// Every key that was read.
    pressed: Vec<Key>,
}

impl Seen {
    /// Keeps the frame that stands since `now`.
    fn frame(&mut self, now: u64) {
        self.frames.push(Frame {
            at: now,
            size: self.size,
            text: self.desk.screen.last().to_owned(),
            keys: self.pressed.len(),
        });
    }

    /// Holds a call of the inbox that Enter made, which was read at `read`, against what stood in
    /// sight.
    fn holds(
        &self,
        path: &str,
        body: &Value,
        read: u64,
        counts: &mut Sent,
    ) -> Result<(), TestCaseError> {
        let mine = path.contains(ITEM);
        let number = if mine { "#7 " } else { "#8 " };
        // The frame that stood a rest before the key was read, and all that stood since, ask the same.
        let since = read.checked_sub(SETTLE_MS);
        prop_assert!(since.is_some(), "it is sent before a rest");
        let first = (self.frames.iter()).rposition(|frame| Some(frame.at) <= since);
        let first = first.unwrap_or(0);
        let question = self.frames[first].asks();
        for frame in &self.frames[first..] {
            prop_assert_eq!(frame.asks(), question, "another question within the rest");
        }
        let Some((head, enter)) = question else {
            return Err(TestCaseError::fail(format!(
                "no question stood: {}",
                self.frames[first].text
            )));
        };
        prop_assert!(head.contains(number), "{} for {}", head, number);
        // The keys after the one whose frame first asked this. A window that is too small asks nothing.
        let chose = (self.frames.iter().rev())
            .filter(|frame| !frame.text.contains("The cockpit needs"))
            .take_while(|frame| frame.asks().is_some_and(|(_, line)| line == enter))
            .last()
            .map_or(0, |frame| frame.keys);
        // The digits of the option itself may come once more.
        let choice = body["choice"].as_u64().map(|place| place + 1);
        let own = |key: Key| {
            let Key::Char(digit @ '0'..='9') = key else {
                return false;
            };
            choice == digit.to_digit(10).map(u64::from)
                || self.pressed.get(chose.wrapping_sub(1)) == Some(&key)
        };
        let moves = [
            Key::Char('j'),
            Key::Char('k'),
            Key::Up,
            Key::Down,
            Key::Enter,
        ];
        let after: Vec<&Key> = (self.pressed[chose..].iter())
            .filter(|key| !moves.contains(key) && !own(**key))
            .collect();
        prop_assert!(
            after.is_empty(),
            "{:?} came after the choice: {}",
            after,
            enter
        );
        let last = &self.frames.last().expect("a frame").text;
        if path.ends_with("/defer") {
            prop_assert!(enter.contains("aside"), "{}", enter);
            counts.aside += 1;
            return Ok(());
        }
        let (other, forms) = (
            worded(self.what, 9),
            self.form.map(|form| worded(self.what, form)),
        );
        let (shown, form) = match (&forms, self.form) {
            (Some(shown), Some(form)) if mine => (shown, form),
            _ if !mine => (&other, 9),
            _ => return Err(TestCaseError::fail("an answer to an item that left")),
        };
        let force = shown.answer.as_ref().map(|answer| answer.event);
        prop_assert_eq!(&body["seen"], &json!(force), "the answer in force");
        if let Some(text) = body["text"].as_str() {
            prop_assert!(self.what != What::Permission && enter.contains("these words"));
            let start = text.char_indices().rev().nth(29).map_or(0, |(at, _)| at);
            prop_assert!(last.contains(text[start..].trim()), "{}: {}", text, last);
            counts.words += 1;
        } else {
            let option = choice.expect("an option or words");
            let says = format!("option {option}  ");
            prop_assert!(enter.contains(&says), "{} is sent: {}", option, enter);
            let does = match (self.what, option) {
                (What::Permission, 1) => "lets the call run",
                (What::Permission, _) => "refuses the call",
                _ => "answers with",
            };
            prop_assert!(enter.contains(does), "{}", enter);
            prop_assert!(
                self.what != What::Permission || form != 5,
                "an option that Hive does not know"
            );
            if does == "refuses the call" {
                counts.refusals += 1;
                return Ok(());
            }
            let whole = self.what != What::Permission || !matches!(form, 2 | 3);
            prop_assert!(whole, "a yes to words that are not whole: {}", form);
            counts.options += 1;
        }
        // Every line stood in the frames of this item, in this form and at this size, a rest ago.
        let size = self.frames[first].size;
        prop_assert!(
            self.frames[first..].iter().all(|frame| frame.size == size),
            "another size"
        );
        let all = lines_of(shown, form);
        let mut seen = BTreeSet::new();
        for frame in self.frames[..=first].iter().rev() {
            let others = (0..10).any(|v| v != form && frame.text.contains(&format!("v{v}q")));
            if frame.size != size || others || !frame.text.contains(&format!("answer {number}")) {
                break;
            }
            seen.extend(
                all.iter()
                    .filter(|line| frame.text.contains(line.as_str()))
                    .cloned(),
            );
        }
        prop_assert_eq!(seen, all, "lines that were not in sight");
        Ok(())
    }
}

/// Holds the model against drawn sequences on an open item, and gives how often each was sent.
fn drawn(what: What) -> Sent {
    let lists: Vec<_> = (0..9)
        .map(|n| {
            let (items, form) = listing(what, n);
            (answers(&items), form)
        })
        .collect();
    let counts = RefCell::new(Sent::default());
    let given = Config::default();
    let config = Config {
        cases: given.cases.div_ceil(4),
        failure_persistence: None,
        ..given
    };
    let rng = TestRng::deterministic_rng(RngAlgorithm::ChaCha);
    let mut runner = TestRunner::new_with_rng(config, rng);
    let result = runner.run(&proptest::collection::vec(op(), 5..80), |ops| {
        SENT.set(None);
        let ((loaded, inbox), form) = &lists[0];
        let size = (90, 34);
        let mut desk = Desk {
            cockpit: Cockpit::new(ProjectSet::default()).0,
            screen: TextScreen::new(size.0, size.1),
        };
        desk.gets(loaded.clone(), inbox.clone(), 0);
        let mut seen = Seen {
            desk,
            what,
            form: *form,
            size,
            frames: Vec::new(),
            pressed: Vec::new(),
        };
        seen.frame(0);
        let (mut now, mut last_read) = (0, 0);
        let opens = [Key::Down, Key::Char('a')].map(|key| Op::Key(key, 0, 0, 0));
        for op in opens.into_iter().chain(ops) {
            let letters = |text: &str| -> Vec<(Key, u64, u64, u64)> {
                let key = |letter| match letter {
                    '\r' => Key::Enter,
                    ' ' => Key::Space,
                    letter => Key::Char(letter),
                };
                text.chars().map(|letter| (key(letter), 1, 0, 0)).collect()
            };
            let mut keys = Vec::new();
            match op {
                Op::Rest => now += SETTLE_MS + 50,
                Op::Key(key, gap, back, lag) => keys.push((key, gap, back, lag)),
                Op::Held(key, count, apart) => keys.extend((0..count).map(|_| (key, apart, 0, 0))),
                Op::Letters(text) => keys = letters(text),
                Op::Reads(text) => {
                    keys.extend([(Key::Down, 1, 0, 0); LINES + 40]);
                    keys.extend(
                        letters(text)
                            .into_iter()
                            .map(|(key, ..)| (key, SETTLE_MS, 0, 0)),
                    );
                }
                Op::Paste(text, rest) => {
                    let effects = seen.desk.cockpit.on(Input::Paste(text.to_owned()), at(now));
                    prop_assert!(seen.desk.did(effects, now).is_none(), "a paste sends");
                    // It is text where words are typed, and else another key.
                    seen.pressed.push(Key::Other);
                    keys = letters(rest);
                }
                Op::Size(width, height, told) => {
                    if (width, height) != seen.size {
                        seen.size = (width, height);
                        seen.desk.screen = TextScreen::new(width, height);
                    }
                    if told {
                        let effects = seen
                            .desk
                            .cockpit
                            .on(Input::Resize { width, height }, at(now));
                        seen.desk.did(effects, now);
                    }
                }
                Op::Items(n) => match lists.get(usize::from(n)) {
                    Some(((loaded, inbox), form)) => {
                        seen.form = *form;
                        seen.desk.gets(loaded.clone(), inbox.clone(), now);
                    }
                    None => {
                        let unread = Inbox::Unread(Asked::NoDaemon);
                        seen.desk.gets(lists[0].0.0.clone(), unread, now);
                    }
                },
            }
            let stands = seen.desk.screen.last();
            if !stands.is_empty() && seen.frames.last().is_some_and(|frame| frame.text != stands) {
                seen.frame(now);
            }
            for (key, gap, back, lag) in keys {
                now += gap;
                let read = now.saturating_sub(back).max(last_read);
                last_read = read;
                let effects = seen.desk.cockpit.on(Input::Key(key, at(read)), at(now));
                let draws = effects.contains(&Effect::Draw);
                // The question that stops a session is another panel's.
                if let Some((path, body)) = seen.desk.did(effects, now + lag)
                    && path.starts_with("/v1/inbox/")
                {
                    prop_assert_eq!(key, Key::Enter);
                    seen.holds(&path, &body, read, &mut counts.borrow_mut())?;
                }
                seen.pressed.push(key);
                if draws {
                    now += lag;
                    seen.frame(now);
                }
            }
        }
        Ok(())
    });
    if let Err(why) = result {
        panic!("{what:?}: {why}");
    }
    counts.into_inner()
}

#[test]
fn a_permission_is_answered_as_the_last_frame_asked_after_a_rest_and_a_yes_once_it_was_read_whole()
{
    let sent = drawn(What::Permission);
    assert!(sent.refusals > 0 && sent.options > 0, "{sent:?}");
    assert_eq!(sent.words, 0, "a permission takes no words");
}

#[test]
fn a_question_is_answered_as_the_last_frame_asked_after_a_rest_and_once_it_was_read_whole() {
    let sent = drawn(What::Two);
    assert!(sent.options > 0 && sent.words > 0, "{sent:?}");
}

#[test]
fn a_question_of_twelve_options_is_answered_with_the_number_that_the_last_frame_named() {
    assert!(drawn(What::Twelve).options > 0);
}
