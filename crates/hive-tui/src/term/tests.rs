//! The tests of the terminal. None of them touches the terminal of the process: the sequences are
//! written into text, and the restoring of a real terminal is held by the smoke in a
//! pseudo-terminal (`crates/hive/tests/tui/pty.rs`).

use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::crossterm::{Command, cursor, terminal};

use super::*;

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
        Some(Key::Char('@'))
    );
    assert_eq!(press(KeyCode::Char('x'), KeyModifiers::ALT), None);
    assert_eq!(
        press(KeyCode::PageDown, KeyModifiers::NONE),
        Some(Key::PageDown)
    );
    assert_eq!(press(KeyCode::F(5), KeyModifiers::NONE), None);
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
