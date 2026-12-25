//! The tests of the terminal. None of them touches the terminal of the process: the sequences are
//! written into text, and the restoring of a real terminal is held by the smoke in a
//! pseudo-terminal (`crates/hive/tests/tui/pty.rs`).

use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MediaKeyCode, ModifierKeyCode,
    MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::crossterm::{Command, cursor, terminal};

use hive_api::contract::query::ProjectSet;
use hive_core::time::Duration;

use super::*;
use crate::cockpit::{Cockpit, Effect, SETTLE_MS};
use crate::draw::TextScreen;
use crate::load::{self, Stale};
use crate::page::sample::{AT, Table};

/// The sequence of a command of crossterm, as it writes it where the terminal reads sequences.
fn ansi(command: impl Command) -> Vec<u8> {
    let mut text = String::new();
    command.write_ansi(&mut text).unwrap();
    text.into_bytes()
}

/// What the cockpit writes as it enters: the alternate screen, then the cursor hidden.
fn entering() -> Vec<u8> {
    [
        ansi(terminal::EnterAlternateScreen),
        ansi(cursor::Hide),
        ansi(event::EnableBracketedPaste),
    ]
    .concat()
}

/// What it writes as it restores: bracketed paste off, the cursor shown, then the alternate screen
/// left.
fn leaving() -> Vec<u8> {
    [
        ansi(event::DisableBracketedPaste),
        ansi(cursor::Show),
        ansi(terminal::LeaveAlternateScreen),
    ]
    .concat()
}

#[test]
fn the_last_sequences_of_a_restored_terminal_leave_and_show() {
    // The prefixes that the smoke looks for are those that crossterm writes.
    assert_eq!(
        ansi(terminal::EnterAlternateScreen),
        [ALTERNATE, b"h"].concat()
    );
    assert_eq!(
        ansi(terminal::LeaveAlternateScreen),
        [ALTERNATE, b"l"].concat()
    );
    assert_eq!(ansi(cursor::Hide), [CURSOR, b"l"].concat());
    assert_eq!(ansi(cursor::Show), [CURSOR, b"h"].concat());
    assert_eq!(ansi(event::EnableBracketedPaste), [PASTE, b"h"].concat());
    assert_eq!(ansi(event::DisableBracketedPaste), [PASTE, b"l"].concat());

    let frame = b"\x1b[1;1H HIVE  laptop \x1b[?25l\x1b[2;1H| NEEDS YOU |".to_vec();
    // A run that entered, drew and restored leaves the terminal as it found it.
    assert!(restored(&[entering(), frame.clone(), leaving()].concat()));
    // Output that never entered is restored too, as is a terminal entered twice and restored.
    assert!(restored(b"plain text"));
    assert!(restored(
        &[entering(), leaving(), entering(), leaving()].concat()
    ));

    // A run that stopped inside the alternate screen, or with the cursor hidden, did not.
    assert!(!restored(&[entering(), frame.clone()].concat()));
    assert!(!restored(
        &[entering(), frame.clone(), ansi(cursor::Show)].concat()
    ));
    assert!(!restored(
        &[
            entering(),
            frame.clone(),
            ansi(terminal::LeaveAlternateScreen)
        ]
        .concat()
    ));
    // One that left bracketed paste on did not either: the shell would read marks as text.
    assert!(!restored(
        &[
            entering(),
            ansi(cursor::Show),
            ansi(terminal::LeaveAlternateScreen)
        ]
        .concat()
    ));
    // A frame that hides the cursor after the restoring leaves it hidden.
    assert!(!restored(
        &[entering(), leaving(), ansi(cursor::Hide)].concat()
    ));
}

/// A key event of this kind.
fn event(code: KeyCode, modifiers: KeyModifiers, kind: KeyEventKind) -> KeyEvent {
    KeyEvent::new_with_kind(code, modifiers, kind)
}

#[test]
fn a_release_of_a_key_does_nothing() {
    for code in [
        KeyCode::Char('j'),
        KeyCode::Char('q'),
        KeyCode::Enter,
        KeyCode::Esc,
        KeyCode::Down,
    ] {
        let released = event(code, KeyModifiers::NONE, KeyEventKind::Release);
        assert_eq!(key(&released), None, "{code:?}");
        assert!(input(Event::Key(released), Timestamp::MIN).is_none());
        let pressed = event(code, KeyModifiers::NONE, KeyEventKind::Press);
        let repeated = event(code, KeyModifiers::NONE, KeyEventKind::Repeat);
        assert!(key(&pressed).is_some(), "{code:?}");
        assert_eq!(key(&pressed), key(&repeated));
    }
}

#[test]
fn a_key_reads_as_the_cockpit_names_it() {
    let press = |code, modifiers| key(&event(code, modifiers, KeyEventKind::Press));
    assert_eq!(
        press(KeyCode::Char('j'), KeyModifiers::NONE),
        Some(Key::Char('j'))
    );
    assert_eq!(
        press(KeyCode::Char('G'), KeyModifiers::SHIFT),
        Some(Key::Char('G'))
    );
    assert_eq!(
        press(KeyCode::Char(' '), KeyModifiers::NONE),
        Some(Key::Space)
    );
    // In raw mode Ctrl+C is a key, and quits as q does.
    assert_eq!(
        press(KeyCode::Char('c'), KeyModifiers::CONTROL),
        Some(Key::Ctrl('c'))
    );
    assert_eq!(
        press(KeyCode::Char('D'), KeyModifiers::CONTROL),
        Some(Key::Ctrl('d'))
    );
    // AltGr, which Windows reports as Control with Alt, types a character.
    assert_eq!(
        press(
            KeyCode::Char('@'),
            KeyModifiers::CONTROL | KeyModifiers::ALT
        ),
        // Elsewhere it is an Esc and a key with Control in one read.
        Some(if cfg!(windows) {
            Key::Char('@')
        } else {
            Key::Ctrl('@')
        })
    );
    assert_eq!(
        press(KeyCode::Char('x'), KeyModifiers::ALT),
        Some(Key::Other)
    );
    assert_eq!(
        press(KeyCode::PageDown, KeyModifiers::NONE),
        Some(Key::PageDown)
    );
    assert_eq!(press(KeyCode::F(5), KeyModifiers::NONE), Some(Key::Other));
}

/// Every code of crossterm that has no letter, with whether it is a key of its own to the cockpit, where
/// nothing is held with it.
/// [`key`] names the codes one by one, so a new one does not compile before it has a place there.
const CODES: [(KeyCode, bool); 28] = [
    (KeyCode::Up, true),
    (KeyCode::Down, true),
    (KeyCode::Left, true),
    (KeyCode::Right, true),
    (KeyCode::Enter, true),
    (KeyCode::Esc, true),
    (KeyCode::Tab, true),
    (KeyCode::BackTab, true),
    (KeyCode::PageUp, true),
    (KeyCode::PageDown, true),
    (KeyCode::Home, true),
    (KeyCode::End, true),
    (KeyCode::Backspace, true),
    (KeyCode::Delete, true),
    (KeyCode::Insert, false),
    (KeyCode::F(1), false),
    (KeyCode::F(12), false),
    (KeyCode::Null, false),
    (KeyCode::CapsLock, false),
    (KeyCode::ScrollLock, false),
    (KeyCode::NumLock, false),
    (KeyCode::PrintScreen, false),
    (KeyCode::Pause, false),
    (KeyCode::Menu, false),
    (KeyCode::KeypadBegin, false),
    (KeyCode::Media(MediaKeyCode::PlayPause), false),
    (KeyCode::Media(MediaKeyCode::LowerVolume), false),
    (KeyCode::Media(MediaKeyCode::MuteVolume), false),
];

#[test]
fn no_press_of_a_key_is_dropped_without_a_word() {
    let letters = ['j', '2', 'Z', ' ', '@', 'é', '字'].map(|letter| (KeyCode::Char(letter), true));
    for modifiers in
        KeyModifiers::all()
            .iter()
            .fold(vec![KeyModifiers::NONE], |sets: Vec<KeyModifiers>, one| {
                let with = sets.iter().map(|set| *set | one).collect::<Vec<_>>();
                [sets, with].concat()
            })
    {
        for (code, named) in CODES.into_iter().chain(letters) {
            let (alt, control) = (
                modifiers.contains(KeyModifiers::ALT),
                modifiers.contains(KeyModifiers::CONTROL),
            );
            let beside = KeyModifiers::SUPER | KeyModifiers::HYPER | KeyModifiers::META;
            let named = named
                && match code {
                    KeyCode::Char(_) => !modifiers.intersects(beside) && (!alt || control),
                    _ => true,
                };
            for kind in [KeyEventKind::Press, KeyEventKind::Repeat] {
                let read = key(&event(code, modifiers, kind))
                    .unwrap_or_else(|| panic!("{code:?} with {modifiers:?} is dropped"));
                assert_eq!(read != Key::Other, named, "{code:?} {modifiers:?}");
                if code == KeyCode::Enter {
                    // It confirms only where nothing is held with it.
                    let bare = modifiers.is_empty();
                    assert_eq!(read, if bare { Key::Enter } else { Key::Line });
                }
            }
            assert_eq!(key(&event(code, modifiers, KeyEventKind::Release)), None);
        }
        // Shift, Control and their like alone are no key.
        for code in [ModifierKeyCode::LeftShift, ModifierKeyCode::RightAlt] {
            let code = KeyCode::Modifier(code);
            assert_eq!(key(&event(code, modifiers, KeyEventKind::Press)), None);
        }
    }
}

/// Whether the cockpit over the sample calls the API where these events of the terminal come on its
/// first row, each after a rest of the keys.
fn calls(events: &[Event]) -> bool {
    let mut table = Table::new();
    let (narrowing, stale) = (ProjectSet::default(), Stale::all());
    let loaded = load::load(&mut table, &narrowing, &stale, None).expect("the sample loads");
    let (mut cockpit, _) = Cockpit::new(narrowing);
    let mut now: Timestamp = AT.parse().expect("a time");
    cockpit.on(Input::Loaded(Box::new(Ok(loaded))), now);
    let mut screen = TextScreen::new(80, 40);
    let down = Event::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    let mut called = false;
    for event in [&down].into_iter().chain(events) {
        let rest = Duration::from_millis(SETTLE_MS).expect("a span");
        now = now.checked_add(rest).expect("a time");
        let Some(input) = input(event.clone(), now) else {
            continue;
        };
        let effects = cockpit.on(input, now);
        if effects.contains(&Effect::Draw) {
            let drawn = screen.draw(&cockpit.shown(crate::EXTENSIONS));
            cockpit.drawn(now, drawn.expect("a frame"));
        }
        called |= effects.iter().any(|one| matches!(one, Effect::Ask(_)));
    }
    called
}

#[test]
fn a_key_with_no_name_leaves_the_question_before_a_stop_and_a_pause() {
    let pressed = |code, modifiers| Event::Key(KeyEvent::new(code, modifiers));
    let enter = pressed(KeyCode::Enter, KeyModifiers::NONE);
    for asks in ['s', 'z'] {
        let asks = pressed(KeyCode::Char(asks), KeyModifiers::NONE);
        assert!(calls(&[asks.clone(), enter.clone()]));
        for other in [
            pressed(KeyCode::Backspace, KeyModifiers::NONE),
            pressed(KeyCode::Delete, KeyModifiers::NONE),
            pressed(KeyCode::Insert, KeyModifiers::NONE),
            pressed(KeyCode::F(5), KeyModifiers::NONE),
            pressed(KeyCode::Char('n'), KeyModifiers::ALT),
            // An Esc and the key after it, in one read.
            pressed(KeyCode::Enter, KeyModifiers::ALT),
            pressed(KeyCode::Enter, KeyModifiers::CONTROL),
            pressed(KeyCode::Enter, KeyModifiers::META),
        ] {
            let events = [asks.clone(), other.clone(), enter.clone(), enter.clone()];
            assert!(!calls(&events), "{other:?}");
        }
        // The release of a key and a modifier alone are no key, so the question stands.
        let released = KeyEvent::new_with_kind(
            KeyCode::Backspace,
            KeyModifiers::NONE,
            KeyEventKind::Release,
        );
        let shift = KeyCode::Modifier(ModifierKeyCode::LeftShift);
        for nothing in [Event::Key(released), pressed(shift, KeyModifiers::SHIFT)] {
            assert!(calls(&[asks.clone(), nothing, enter.clone()]));
        }
    }
}

#[test]
fn the_mouse_and_focus_are_passed_over_a_paste_is_no_key_and_a_resize_is_taken() {
    let read: Timestamp = "2030-01-04T10:00:00.000Z".parse().expect("a time");
    let mouse = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 3,
        row: 4,
        modifiers: KeyModifiers::NONE,
    };
    assert!(input(Event::Mouse(mouse), read).is_none());
    assert!(input(Event::FocusGained, read).is_none());
    assert!(input(Event::FocusLost, read).is_none());
    assert!(matches!(
        input(Event::Paste("q".to_owned()), read),
        Some(Input::Paste(text)) if text == "q"
    ));
    assert!(matches!(
        input(Event::Resize(132, 43), read),
        Some(Input::Resize {
            width: 132,
            height: 43
        })
    ));
    assert!(matches!(
        input(
            Event::Key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE)),
            read
        ),
        Some(Input::Key(Key::Char('q'), at)) if at == read
    ));
}
