//! The terminal, which the cockpit leaves as it found it, also after a crash.
//!
//! B16 drives the terminal with `crossterm`, as `ratatui::crossterm` gives it, so that one version
//! is linked: raw mode, the alternate screen, the cursor, the keys and the size, on Windows
//! Terminal and the old console (through the console's own calls where it has no sequences), the
//! terminal of an editor, a multiplexer and a remote shell alike. Its parts are the [`Terminal`]
//! that a frame is drawn on, [`key`], which takes a press or a repeat only, since Windows reports
//! the release of a key as well, which would act a second time, and [`input`], which takes keys and
//! sizes and a pasted text as itself, and passes over the mouse and focus. The mouse is never
//! captured.
//!
//! The terminal is put into bracketed paste, so that it marks a pasted text as one, and its letters
//! are no keys. A console of Windows gives a paste as keys all the same, since crossterm reads its
//! records and not its sequences, and so does a terminal that does not know the mode: there the
//! cockpit holds that no paste confirms a question ([`crate::cockpit::SETTLE_MS`]).
//!
//! The order of entering is raw mode, the alternate screen, the cursor hidden, then bracketed
//! paste; restoring undoes all four in the opposite order, each tried where another failed. The [`Guard`] restores
//! when it is dropped, at every return. A panic of any thread ends the cockpit: the panic [`hook`]
//! restores before the message of the panic is printed, so the message stands on the terminal as
//! it was found, and then ends the process with the code of a failure, so that no thread draws or
//! reads a key on the terminal given back. In raw mode Ctrl+C arrives as a key, and quits as `q`
//! does. A signal to end from outside is not caught in phase 1.
//!
//! The [`Terminal`] draws at the depth of colour that the environment asks for
//! ([`crate::draw::colour::depth`]): plain text under `NO_COLOR` and `TERM=dumb`.

use std::io::{self, Stdout};
use std::sync::atomic::{AtomicBool, Ordering};

use hive_core::clock::Clock;
use hive_core::time::Timestamp;
use ratatui::backend::{Backend, CrosstermBackend};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::crossterm::{cursor, execute, terminal};

use crate::cockpit::Input;
use crate::draw::colour::Depth;
use crate::draw::{Drawn, Screen, Shown};
use crate::view::keys::Key;

pub mod whole;

/// The start of the sequences that enter and leave the alternate screen: `h` enters, `l` leaves.
pub const ALTERNATE: &[u8] = b"\x1b[?1049";

/// The start of the sequences that show and hide the cursor: `h` shows, `l` hides.
pub const CURSOR: &[u8] = b"\x1b[?25";

/// The start of the sequences of bracketed paste: `h` turns it on, `l` off.
pub const PASTE: &[u8] = b"\x1b[?2004";

/// Whether a [`Guard`] holds the terminal now, which the panic [`hook`] reads.
static ENTERED: AtomicBool = AtomicBool::new(false);

/// The terminal as the cockpit set it. Dropping it restores the terminal.
pub struct Guard {
    entered: bool,
}

impl Guard {
    /// Raw mode, the alternate screen, the cursor hidden, and bracketed paste where the terminal has
    /// it. Where another step fails, what was done before it is restored.
    pub fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        // From here the guard restores whatever fails, as it is dropped on the way out.
        let guard = Self { entered: true };
        ENTERED.store(true, Ordering::SeqCst);
        execute!(io::stdout(), terminal::EnterAlternateScreen, cursor::Hide)?;
        // An old console has no such mode, and the cockpit runs without it.
        let _ = execute!(io::stdout(), event::EnableBracketedPaste);
        Ok(guard)
    }
}

impl Drop for Guard {
    /// Restores the terminal, unless the panic [`hook`] already did: a panic drops the guard as it
    /// unwinds, after the hook printed its message, which a second restoring would follow.
    fn drop(&mut self) {
        if self.entered {
            self.entered = false;
            if ENTERED.swap(false, Ordering::SeqCst) {
                let _ = restore();
            }
        }
    }
}

/// Restores the terminal: bracketed paste off, the cursor shown, the alternate screen left, raw mode
/// off. Each step is tried where another failed, and a second call does no harm.
pub fn restore() -> io::Result<()> {
    let mut out = io::stdout();
    let _ = execute!(out, event::DisableBracketedPaste);
    let shown = execute!(out, cursor::Show);
    let left = execute!(out, terminal::LeaveAlternateScreen);
    let raw = terminal::disable_raw_mode();
    shown.and(left).and(raw)
}

/// The code with which a panic ends the process: that of a panic that ends the main thread.
pub const PANICKED: i32 = 101;

/// Sets the panic hook of the cockpit, which ends the process at a panic of any thread. It holds
/// the standard output, so that no other thread draws, restores the terminal where a [`Guard`]
/// holds it, runs the hook that was set before, which prints the message of the panic, and ends
/// the process with [`PANICKED`]. A panic before the guard is taken, as in a load at the start,
/// prints as it would without the cockpit, and ends the process all the same: the cockpit does
/// not go on without the thread that panicked.
pub fn hook() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // Another thread may hold the output in the middle of a frame: the hook waits for the end
        // of its write, and from then holds the output to the end of the process. The lock is
        // the thread's own a second time, so that `restore` writes through it.
        let out = io::stdout();
        let held = out.lock();
        if ENTERED.swap(false, Ordering::SeqCst) {
            let _ = restore();
        }
        before(info);
        // The exit flushes the output and ends every thread with the process; the lock is held
        // until then.
        let _held = held;
        std::process::exit(PANICKED);
    }));
}

/// Whether the output of a program leaves the terminal as it was found: the last sequence of the
/// alternate screen in it leaves it, the last of the cursor shows it, and the last of bracketed
/// paste turns it off, or there is none. The smoke in a pseudo-terminal holds every exit of the
/// cockpit to this.
pub fn restored(output: &[u8]) -> bool {
    last_mode(output, ALTERNATE) != Some(b'h')
        && last_mode(output, CURSOR) != Some(b'l')
        && last_mode(output, PASTE) != Some(b'h')
}

/// The last `h` or `l` that follows `start` in `output`.
fn last_mode(output: &[u8], start: &[u8]) -> Option<u8> {
    output
        .windows(start.len() + 1)
        .rev()
        .filter(|window| window.starts_with(start))
        .filter_map(|window| window.last().copied())
        .find(|mode| *mode == b'h' || *mode == b'l')
}

/// The key of a terminal's event: a press or a repeat, never a release, which Windows reports as
/// well and which would act a second time. Control with a letter is [`Key::Ctrl`]; Control with
/// Alt is AltGr on Windows, which types a character; Alt alone binds nothing.
///
/// Enter confirms, so it is Enter only where nothing is held with it, and [`Key::Line`] else. Off Windows an Esc and the key
/// after it that arrive in one read, as over a slow remote shell, are one key with Alt: a person who
/// left a question and pressed Enter would else confirm it. For the same reason Control with Alt types
/// a character on Windows alone, and is Control elsewhere, so that Ctrl+C leaves after an Esc too.
///
/// A press that the cockpit has no name for is [`Key::Other`] and is not dropped: a person who chose an
/// answer and pressed another key believes to have taken it back, so the panel has to hear of the key. Only
/// Shift, Control and their like alone are no key. The codes stand here one by one, so that a new one of
/// crossterm does not compile before it has its place.
pub fn key(event: &KeyEvent) -> Option<Key> {
    if event.kind == KeyEventKind::Release {
        return None;
    }
    let control = event.modifiers.contains(KeyModifiers::CONTROL);
    let alt = event.modifiers.contains(KeyModifiers::ALT);
    let types = cfg!(windows) && control && alt;
    let beside = KeyModifiers::SUPER | KeyModifiers::HYPER | KeyModifiers::META;
    let key = match event.code {
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        KeyCode::Enter if event.modifiers.is_empty() => Key::Enter,
        KeyCode::Enter => Key::Line,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Delete => Key::Delete,
        KeyCode::Esc => Key::Esc,
        KeyCode::Tab => Key::Tab,
        KeyCode::BackTab => Key::BackTab,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::Char(_) if alt && !control || event.modifiers.intersects(beside) => Key::Other,
        KeyCode::Char(letter) if control && !types => Key::Ctrl(letter.to_ascii_lowercase()),
        KeyCode::Char(' ') => Key::Space,
        KeyCode::Char(letter) => Key::Char(letter),
        KeyCode::Insert
        | KeyCode::F(_)
        | KeyCode::Null
        | KeyCode::CapsLock
        | KeyCode::ScrollLock
        | KeyCode::NumLock
        | KeyCode::PrintScreen
        | KeyCode::Pause
        | KeyCode::Menu
        | KeyCode::KeypadBegin
        | KeyCode::Media(_) => Key::Other,
        KeyCode::Modifier(_) => return None,
    };
    Some(key)
}

/// What a terminal's event, read at `read`, brings to the cockpit: a key ([`key`]) with that time, a
/// pasted text or a new size. The mouse and focus are passed over.
pub fn input(event: Event, read: Timestamp) -> Option<Input> {
    match event {
        Event::Key(event) => key(&event).map(|key| Input::Key(key, read)),
        Event::Paste(text) => Some(Input::Paste(text)),
        Event::Resize(width, height) => Some(Input::Resize { width, height }),
        _ => None,
    }
}

/// Waits for the next event of the terminal, and gives what it brings to the cockpit ([`input`]),
/// or nothing. The keys' thread of the binary calls it in turn. `clock` says when the event was read,
/// which no frame that takes long to draw moves.
pub fn read(clock: &dyn Clock) -> io::Result<Option<Input>> {
    let event = event::read()?;
    Ok(input(event, clock.now()))
}

/// The terminal of the process, drawn through ratatui on crossterm: each frame writes only the
/// cells that changed since the last. A new size is taken at the next frame, which is then drawn
/// whole. A row with letters that terminals draw in different widths is written whole wherever it
/// changed ([`whole`]).
pub struct Terminal<B: Backend = CrosstermBackend<Stdout>> {
    inner: ratatui::Terminal<B>,
    depth: Depth,
    whole: whole::Whole,
}

impl Terminal {
    /// The terminal on standard output, with this much colour. A [`Guard`] holds it first.
    pub fn new(depth: Depth) -> io::Result<Self> {
        Ok(Self {
            inner: ratatui::Terminal::new(CrosstermBackend::new(io::stdout()))?,
            depth,
            whole: whole::Whole::default(),
        })
    }
}

impl<B: Backend<Error = io::Error>> Screen for Terminal<B> {
    fn size(&mut self) -> io::Result<(u16, u16)> {
        let size = self.inner.size()?;
        Ok((size.width, size.height))
    }

    fn draw(&mut self, shown: &Shown<'_>) -> io::Result<Drawn> {
        let (mut drawn, mut rows) = (Drawn::default(), Vec::new());
        self.inner.draw(|frame| {
            drawn = crate::draw::frame_in(frame, shown, self.depth);
            rows = self.whole.take(frame.buffer_mut());
        })?;
        if !rows.is_empty() {
            let backend = self.inner.backend_mut();
            for (y, cells) in &rows {
                whole::write(backend, *y, cells)?;
            }
            backend.flush()?;
        }
        Ok(drawn)
    }
}

#[cfg(test)]
mod tests;
