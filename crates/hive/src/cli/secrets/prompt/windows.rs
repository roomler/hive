//! The console of Windows for the prompt: `CONIN$` with its echo and its reading by lines off, its
//! mode given back at the end, and the events of the console that end the process while the prompt
//! reads (the module doc of the prompt, A prompt that is ended).
//!
//! The console gives events of keys, each with a character of UTF-16, and the prompt takes the
//! characters. Where the console can give its input as a terminal does
//! (`ENABLE_VIRTUAL_TERMINAL_INPUT`), it is asked to, since the marks of a paste come so alone.
//! Such a console takes half of a character away itself, with the character after it.

use std::io;
use std::os::windows::io::AsRawHandle as _;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU8, AtomicU32, Ordering};
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    CloseHandle, FALSE, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, TRUE,
    WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{
    CONSOLE_MODE, ENABLE_ECHO_INPUT, ENABLE_LINE_INPUT, ENABLE_MOUSE_INPUT, ENABLE_PROCESSED_INPUT,
    ENABLE_PROCESSED_OUTPUT, ENABLE_VIRTUAL_TERMINAL_INPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING,
    ENABLE_WINDOW_INPUT, ENHANCED_KEY, FlushConsoleInputBuffer, GetConsoleMode, INPUT_RECORD,
    KEY_EVENT, KEY_EVENT_RECORD, LEFT_ALT_PRESSED, LEFT_CTRL_PRESSED, RIGHT_ALT_PRESSED,
    RIGHT_CTRL_PRESSED, ReadConsoleInputW, SetConsoleCtrlHandler, SetConsoleMode, WriteConsoleW,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, INFINITE, SetEvent, WaitForMultipleObjects,
    WaitForSingleObject,
};
use windows_sys::core::BOOL;
use zeroize::Zeroize as _;

use super::keys::{Edits, Given, Line, Terminal, read_line};
use super::{Came, PASTE, wipe};

/// The keys Backspace and Alt, and the keys that type no character: those of the block of the
/// arrows, and those of a function. The release of Alt gives a character that the layout of the
/// keyboard does not have.
const BACKSPACE: u16 = 0x08;
const ALT: u16 = 0x12;
const ARROWS: core::ops::RangeInclusive<u16> = 0x21..=0x28;
const INSERT_AND_DELETE: core::ops::RangeInclusive<u16> = 0x2d..=0x2e;
const FUNCTIONS: core::ops::RangeInclusive<u16> = 0x70..=0x87;

/// The keys that change what another key types, or choose the keyboard, and are no key of the line
/// themselves: Shift, Ctrl and Alt, Caps Lock, those of a method of input, the two of Windows, Num
/// Lock and Scroll Lock, the left and the right one of the first three, and what a method of input
/// took.
const CHANGE_ANOTHER: [core::ops::RangeInclusive<u16>; 7] = [
    0x10..=0x12,
    0x14..=0x1a,
    0x1c..=0x1f,
    0x5b..=0x5c,
    0x90..=0x91,
    0xa0..=0xa5,
    0xe5..=0xe5,
];

/// What the system names, with Shift, Ctrl and Alt, for a character that no key of the layout types.
const NO_KEY: u16 = 0xff;

/// The states of a key that is typed with Ctrl or with Alt held.
const CTRL: u32 = LEFT_CTRL_PRESSED | RIGHT_CTRL_PRESSED;
const ALT_HELD: u32 = LEFT_ALT_PRESSED | RIGHT_ALT_PRESSED;

/// What Backspace gives, as in a terminal, and with Ctrl, and Ctrl-U, which takes the line away.
const ERASE: u8 = 0x7f;
const ERASE_WORD: u8 = 0x17;
const KILL: u8 = 0x15;

/// The key Escape, and the first byte of what a key that types no character gives a terminal, as an
/// arrow.
const ESCAPE: u8 = 0x1b;

/// What Ctrl-H types, which is Backspace where the console does not give its input as a terminal
/// does, and Backspace with Ctrl where it does.
const CTRL_H: u8 = 0x08;

/// The keys that edit the line, which a console has no setting for.
fn edits(as_terminal: bool) -> Edits {
    Edits {
        erase: Some(ERASE),
        erase_word: [Some(ERASE_WORD), as_terminal.then_some(CTRL_H)],
        kill: Some(KILL),
        utf8: true,
        ..Edits::default()
    }
}

/// The most events of the console that the prompt reads at once.
pub(super) const PIECE: usize = 128;

/// The size of an event of the console, in the numbers of four bytes that it is laid out by.
const EVENT: usize = size_of::<INPUT_RECORD>() / size_of::<u32>();

/// Asks the terminal to mark where a paste begins and ends.
const MARK_PASTES: &str = "\x1b[?2004h";

/// Asks it to mark them no more, which is how a program finds a terminal.
const MARK_NO_PASTES: &str = "\x1b[?2004l";

/// No prompt reads, one reads, and an event ends the process while one reads, which then gives no
/// line. It stays at the last.
const IDLE: u8 = 0;
const READING: u8 = 1;
const ENDING: u8 = 2;

/// Which of them it is, for [`ended`].
static STATE: AtomicU8 = AtomicU8::new(IDLE);

/// How often the console gave something, for [`ended`].
static PIECES: AtomicU32 = AtomicU32::new(0);

/// The input and the output of the console while the prompt reads, the event by which [`ended`]
/// tells the prompt to end, and the one by which the prompt says that the console is as it was.
static INPUT: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());
static OUTPUT: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());
static END: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());
static GIVEN_BACK: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

/// The modes that the input and the output of the console had before the prompt, for [`ended`].
static MODE: AtomicU32 = AtomicU32::new(0);
static OUTPUT_MODE: AtomicU32 = AtomicU32::new(0);

/// Whether the terminal was asked to mark a paste, for [`give_back`].
static MARKS: AtomicBool = AtomicBool::new(false);

/// Gives the console the modes back that it had before the prompt, and first drops what waits in
/// it: it came while the echo was off, and may be of a value.
///
/// # Safety
///
/// The prompt holds the input and the output of the console open.
unsafe fn give_back() {
    let (input, output) = (
        INPUT.load(Ordering::Acquire),
        OUTPUT.load(Ordering::Acquire),
    );
    // SAFETY: the caller holds the handles open, and a mode is a set of flags.
    unsafe {
        FlushConsoleInputBuffer(input);
        SetConsoleMode(input, MODE.load(Ordering::Acquire));
        if MARKS.swap(false, Ordering::AcqRel) {
            let _ = write_to(output, MARK_NO_PASTES);
        }
        SetConsoleMode(output, OUTPUT_MODE.load(Ordering::Acquire));
    }
}

/// The handler of the events of the console while the prompt reads, as Ctrl-C and the close of the
/// window, on a thread of its own: it tells the prompt to end, waits until the prompt gave the
/// console its modes back, and leaves the event to the next handler, the system's, which ends the
/// process as it would have. The prompt first takes a paste that is open away. Where it does not
/// answer for as long as a piece of a paste takes at most, as while the person holds the output of
/// the window, this handler gives the modes back.
unsafe extern "system" fn ended(_event: u32) -> BOOL {
    let was = STATE.compare_exchange(READING, ENDING, Ordering::AcqRel, Ordering::Acquire);
    // A second event waits as the first does, since the system's handler ends the process.
    if was != Err(IDLE) {
        // SAFETY: the handles are those of the prompt, which holds them open from here on.
        unsafe {
            SetEvent(END.load(Ordering::Acquire));
            loop {
                let pieces = PIECES.load(Ordering::Acquire);
                let waited = WaitForSingleObject(GIVEN_BACK.load(Ordering::Acquire), millis(PASTE));
                if waited != WAIT_TIMEOUT {
                    break;
                }
                if PIECES.load(Ordering::Acquire) == pieces {
                    give_back();
                    break;
                }
            }
        }
    }
    FALSE
}

/// Whether the standard input is a console, whose echo the prompt can turn off: the pipe of
/// a pseudo-terminal of msys or cygwin is none.
pub(super) fn quiets_input() -> bool {
    let mut mode: CONSOLE_MODE = 0;
    // SAFETY: the handle is the standard input of the process, and the call writes its mode
    // into `mode` where it is a console and fails elsewhere.
    unsafe { GetConsoleMode(std::io::stdin().as_raw_handle(), &mut mode) != 0 }
}

/// Writes `text` to the output `output` of the console.
///
/// # Safety
///
/// The caller holds the handle open.
unsafe fn write_to(output: HANDLE, text: &str) -> io::Result<()> {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut written = 0_u32;
    let count = u32::try_from(wide.len()).map_err(io::Error::other)?;
    // SAFETY: the buffer holds `count` characters, and `written` takes how many went.
    let wrote =
        unsafe { WriteConsoleW(output, wide.as_ptr(), count, &mut written, std::ptr::null()) };
    if wrote == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// A handle of the console or of an event, closed at its drop.
struct Held(HANDLE);

impl Held {
    /// Opens `name`, `CONIN$` or `CONOUT$`.
    fn open(name: &str) -> io::Result<Self> {
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        // SAFETY: the name ends with a NUL, and the other arguments are plain values.
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(handle))
    }

    /// An event that is not set yet, and stays set once it is.
    fn event() -> io::Result<Self> {
        // SAFETY: the arguments are plain values: no rights and no name of its own.
        let handle = unsafe { CreateEventW(std::ptr::null(), TRUE, FALSE, std::ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(handle))
    }

    /// The mode of the console.
    fn mode(&self) -> io::Result<CONSOLE_MODE> {
        let mut mode: CONSOLE_MODE = 0;
        // SAFETY: the handle is open, and `mode` takes its mode.
        if unsafe { GetConsoleMode(self.0, &mut mode) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(mode)
    }

    /// Gives the console the mode `mode`.
    fn set(&self, mode: CONSOLE_MODE) -> io::Result<()> {
        // SAFETY: the handle is open, and the mode is a set of flags.
        if unsafe { SetConsoleMode(self.0, mode) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // While an event ends the process, its handler still uses the handles of the prompt, and
        // the end of the process closes them.
        if STATE.load(Ordering::Acquire) != ENDING {
            // SAFETY: the handle is open, and nothing uses it after this.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

/// The console with its echo off, which it turns on again as it was at its drop.
struct Quiet {
    input: Held,
    output: Held,
    /// Set once the prompt is to end, and once the console is as it was.
    end: Held,
    given_back: Held,
    handled: bool,
    characters: Characters,
}

impl Quiet {
    fn open() -> io::Result<Self> {
        let input = Held::open("CONIN$")?;
        let output = Held::open("CONOUT$")?;
        let (end, given_back) = (Held::event()?, Held::event()?);
        let before = input.mode()?;
        let shows = output.mode()?;
        // The mouse and the size of the window give no event, which the look after the line would
        // wake for.
        let off = ENABLE_ECHO_INPUT | ENABLE_LINE_INPUT | ENABLE_MOUSE_INPUT | ENABLE_WINDOW_INPUT;
        let quiet = (before & !off) | ENABLE_PROCESSED_INPUT;
        INPUT.store(input.0, Ordering::Release);
        OUTPUT.store(output.0, Ordering::Release);
        END.store(end.0, Ordering::Release);
        GIVEN_BACK.store(given_back.0, Ordering::Release);
        MODE.store(before, Ordering::Release);
        OUTPUT_MODE.store(shows, Ordering::Release);
        MARKS.store(false, Ordering::Release);
        STATE.store(READING, Ordering::Release);
        // SAFETY: the handler is a function of the right kind that lives as long as the process.
        let handled = unsafe { SetConsoleCtrlHandler(Some(ended), TRUE) } != 0;
        let mut opened = Self {
            input,
            output,
            end,
            given_back,
            handled,
            characters: Characters::default(),
        };
        // A console before Windows 10 knows no terminal, and refuses the mode whole.
        opened.characters.as_terminal = opened
            .input
            .set(quiet | ENABLE_VIRTUAL_TERMINAL_INPUT)
            .is_ok();
        if !opened.characters.as_terminal {
            opened.input.set(quiet)?;
        }
        // What was typed before the prompt was meant for something else.
        // SAFETY: the input is open.
        if unsafe { FlushConsoleInputBuffer(opened.input.0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(opened)
    }

    /// Writes `words`, and asks the terminal to mark a paste where the console passes that on.
    fn ask(&self, words: &str) -> io::Result<()> {
        let shows = OUTPUT_MODE.load(Ordering::Acquire)
            | ENABLE_PROCESSED_OUTPUT
            | ENABLE_VIRTUAL_TERMINAL_PROCESSING;
        if self.characters.as_terminal && self.output.set(shows).is_ok() {
            MARKS.store(true, Ordering::Release);
            self.write(MARK_PASTES)?;
        }
        // The words come once the echo is off, so that nothing typed after them is shown.
        self.write(words)
    }

    fn write(&self, text: &str) -> io::Result<()> {
        // SAFETY: the output is open.
        unsafe { write_to(self.output.0, text) }
    }
}

/// The characters of the events of a console.
#[derive(Default)]
struct Characters {
    /// Whether the console gives its input as a terminal does.
    as_terminal: bool,
    /// The first half of a character past the first plane, whose second half comes next.
    half: Option<u16>,
    /// A half of a character came without its other half, so what came is no text.
    broken: bool,
}

impl Characters {
    /// Fails where what came is no text.
    fn are_whole(&self) -> io::Result<()> {
        if self.broken {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }

    /// Hands the character of `key` to `keys` as UTF-8, as often as the key was repeated.
    fn hand_on(&mut self, key: &KEY_EVENT_RECORD, keys: &mut dyn FnMut(&[u8])) {
        // SAFETY: the calls of the console for wide characters write the wide one.
        let unit = unsafe { key.uChar.UnicodeChar };
        let code = key.wVirtualKeyCode;
        if key.bKeyDown == 0 && code != ALT {
            return;
        }
        let types_none = [ARROWS, INSERT_AND_DELETE, FUNCTIONS]
            .iter()
            .any(|block| block.contains(&code));
        // With Alt held, the keys of the block of numbers give a character by its number once Alt
        // is let go, and they are the arrows where the block is no block of numbers.
        let has = |held: u32| key.dwControlKeyState & held != 0;
        let by_number = has(ALT_HELD) && !has(ENHANCED_KEY);
        let unit = match (unit, code) {
            (0, _) if types_none && !by_number => u16::from(ESCAPE),
            // Any other key with Ctrl that types nothing gives the character zero, which edits
            // nothing. Where the console is a terminal it is the one of Ctrl with the blank: the
            // console names the key of that character on the layout in use, which is 2 on many and the
            // backslash on another, and [`NO_KEY`] with Ctrl and Alt where a layout has none. With
            // Alt every other key can be one that waits for its letter.
            (0, _)
                if has(CTRL)
                    && (!has(ALT_HELD) || code == NO_KEY)
                    && !CHANGE_ANOTHER.iter().any(|keys| keys.contains(&code)) =>
            {
                0
            }
            (0, _) => return,
            // The console gives Backspace as the first byte and with Ctrl as the second, and a
            // terminal gives them the other way round.
            (0x08, BACKSPACE) => u16::from(ERASE),
            (0x7f, BACKSPACE) => u16::from(ERASE_WORD),
            (0x08, _) if !self.as_terminal => u16::from(ERASE),
            (unit, _) => unit,
        };
        for _ in 0..key.wRepeatCount.max(1) {
            self.take(unit, keys);
        }
    }

    /// Takes one unit of UTF-16, and hands the character on that it completes.
    fn take(&mut self, unit: u16, keys: &mut dyn FnMut(&[u8])) {
        let mut hand_on = |character: char| {
            let mut bytes = [0_u8; 4];
            keys(character.encode_utf8(&mut bytes).as_bytes());
            bytes.zeroize();
        };
        if let Some(first) = self.half.take() {
            if let Some(Ok(character)) = char::decode_utf16([first, unit]).next() {
                return hand_on(character);
            }
            self.broken = true;
        }
        match char::from_u32(u32::from(unit)) {
            Some(character) => hand_on(character),
            None if (0xd800..0xdc00).contains(&unit) => self.half = Some(unit),
            None => self.broken = true,
        }
    }
}

impl Terminal for Quiet {
    fn give(&mut self, most: Option<Duration>, keys: &mut dyn FnMut(&[u8])) -> io::Result<Given> {
        // The word to end comes before a key, and what an open paste still holds is taken away after
        // it, for which the prompt waits with a bound.
        let both = [self.end.0, self.input.0];
        // SAFETY: the handles are open, and that of the input is signalled while an event waits.
        let waited = unsafe {
            match most {
                None => WaitForMultipleObjects(2, both.as_ptr(), FALSE, INFINITE),
                Some(most) => match WaitForSingleObject(self.input.0, millis(most)) {
                    WAIT_OBJECT_0 => WAIT_OBJECT_0 + 1,
                    other => other,
                },
            }
        };
        match waited {
            WAIT_OBJECT_0 => return Ok(Given::Stop),
            WAIT_TIMEOUT => return Ok(Given::Nothing),
            WAIT_FAILED => return Err(io::Error::last_os_error()),
            _ => {}
        }
        // The events are laid out as numbers, which can be wiped.
        let mut room = [0_u32; PIECE * EVENT];
        let mut came = 0_u32;
        let events = room.as_mut_ptr().cast::<INPUT_RECORD>();
        // SAFETY: `room` has the size of the events and their alignment, that of the number of four
        // bytes, and `came` takes how many came.
        if unsafe { ReadConsoleInputW(self.input.0, events, PIECE as u32, &mut came) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if came == 0 {
            return Ok(Given::End);
        }
        PIECES.fetch_add(1, Ordering::AcqRel);
        // SAFETY: the call wrote `came` events, and every bit pattern is one.
        for event in unsafe { std::slice::from_raw_parts(events, came as usize) } {
            if u32::from(event.EventType) == KEY_EVENT {
                // SAFETY: the event is one of a key, as its kind says.
                let key = unsafe { &event.Event.KeyEvent };
                self.characters.hand_on(key, keys);
            }
        }
        room.zeroize();
        Ok(Given::Keys)
    }

    fn line_ended(&mut self) {
        let _ = self.write("\r\n");
    }
}

/// `wait` in the milliseconds of the system.
fn millis(wait: Duration) -> u32 {
    u32::try_from(wait.as_millis()).unwrap_or(INFINITE - 1)
}

impl Drop for Quiet {
    fn drop(&mut self) {
        // The modes go back first, and the handler after: an event between the two finds them
        // given back already.
        // SAFETY: the input, the output and the event are open.
        unsafe {
            give_back();
            SetEvent(self.given_back.0);
        }
        if self.handled {
            // SAFETY: the handler is the one that `open` added.
            unsafe {
                SetConsoleCtrlHandler(Some(ended), FALSE);
            }
        }
        // The handles close after this, but where an event ends the process: then this thread waits
        // for that end, so that nothing more is said and the process ends as by that event alone.
        // Another handler of the process may keep it going, so the wait has a bound.
        if STATE
            .compare_exchange(READING, IDLE, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            // SAFETY: the handle is one of the process itself, which needs no close.
            unsafe {
                WaitForSingleObject(GetCurrentProcess(), millis(PASTE));
            }
        }
    }
}

/// Writes `words`, and reads one line into `buffer` with the echo off, as UTF-8, and all that comes
/// after it, which is kept nowhere.
pub(super) fn line(words: &str, buffer: &mut Vec<u8>) -> io::Result<Came> {
    let mut quiet = Quiet::open()?;
    quiet.ask(words)?;
    let mut line = Line::new(buffer, edits(quiet.characters.as_terminal));
    let read = read_line(&mut quiet, &mut line);
    let came = line.came();
    if read.is_err() {
        // The process may end as `quiet` drops.
        wipe(buffer);
    }
    read?;
    quiet.characters.are_whole()?;
    drop(quiet);
    if STATE.load(Ordering::Acquire) == ENDING {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(came)
}

/// Lets Ctrl-C pass this process by, as the host of a console of its own in the tests does.
#[cfg(test)]
pub(super) fn let_ctrl_c_pass() -> io::Result<()> {
    // SAFETY: the call takes plain values: no handler, and TRUE, to let Ctrl-C pass.
    if unsafe { SetConsoleCtrlHandler(None, TRUE) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Raises the Ctrl-C of the console of this process, for the tests, as a console window does when
/// the person presses Ctrl-C.
#[cfg(test)]
pub(super) fn raise_ctrl_c() -> io::Result<()> {
    use windows_sys::Win32::System::Console::{CTRL_C_EVENT, GenerateConsoleCtrlEvent};
    // SAFETY: the call takes plain values: the event, and all processes of the console.
    if unsafe { GenerateConsoleCtrlEvent(CTRL_C_EVENT, 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Lets Ctrl-C reach the handlers of this process, where its parent let it pass by, for the tests.
#[cfg(test)]
pub(super) fn let_ctrl_c_in() {
    // SAFETY: the call takes plain values: no handler, and FALSE, to let Ctrl-C in.
    unsafe {
        SetConsoleCtrlHandler(None, FALSE);
    }
}

/// Turns the echo off as the prompt does, writes `words`, and waits until Ctrl-C ends the process,
/// for the tests. A pseudo-console raises no Ctrl-C for a process that does not read, so where
/// `raise` says so the process raises it itself. Unless it `answers`, it is a prompt that never
/// hears that it is to end, as one whose output the person holds.
#[cfg(test)]
pub(super) fn quiet_until_ended(words: &str, raise: bool, answers: bool) -> io::Result<()> {
    let_ctrl_c_in();
    let quiet = Quiet::open()?;
    quiet.ask(words)?;
    if raise {
        raise_ctrl_c()?;
    }
    // Nothing sets the second of them before the drop of this prompt, so it waits for the end of
    // the process there.
    let heard = if answers {
        &quiet.end
    } else {
        &quiet.given_back
    };
    // SAFETY: the event is open.
    unsafe {
        WaitForSingleObject(heard.0, INFINITE);
    }
    Ok(())
}

/// An event of a key that goes down and types `unit`, for the tests.
#[cfg(test)]
pub(super) fn typed_event(code: u16, unit: u16) -> INPUT_RECORD {
    // SAFETY: every bit pattern is an event, and the fields of one of a key are plain.
    unsafe {
        let mut event: INPUT_RECORD = std::mem::zeroed();
        event.EventType = KEY_EVENT as u16;
        event.Event.KeyEvent.bKeyDown = TRUE;
        event.Event.KeyEvent.wRepeatCount = 1;
        event.Event.KeyEvent.wVirtualKeyCode = code;
        event.Event.KeyEvent.uChar.UnicodeChar = unit;
        event
    }
}

/// Types `text`, in units of UTF-16, into the console of the process, for the tests.
#[cfg(test)]
pub(super) fn type_in(text: &[u16]) -> io::Result<()> {
    use windows_sys::Win32::System::Console::WriteConsoleInputW;
    let input = Held::open("CONIN$")?;
    let events: Vec<INPUT_RECORD> = text.iter().map(|&unit| typed_event(0, unit)).collect();
    let count = u32::try_from(events.len()).map_err(io::Error::other)?;
    let mut written = 0_u32;
    // SAFETY: the handle is open, and the call reads `count` events.
    if unsafe { WriteConsoleInputW(input.0, events.as_ptr(), count, &mut written) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// How many events wait in the console of the process, for the tests.
#[cfg(test)]
pub(super) fn waits() -> io::Result<u32> {
    use windows_sys::Win32::System::Console::GetNumberOfConsoleInputEvents;
    let input = Held::open("CONIN$")?;
    let mut events = 0_u32;
    // SAFETY: the handle is open, and `events` takes the number.
    if unsafe { GetNumberOfConsoleInputEvents(input.0, &mut events) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(events)
}

/// What the console of the process shows on the row of its cursor, less the blanks at its end, for
/// the tests.
#[cfg(test)]
pub(super) fn row_of_the_cursor() -> io::Result<String> {
    use windows_sys::Win32::System::Console::{
        CONSOLE_SCREEN_BUFFER_INFO, COORD, GetConsoleScreenBufferInfo, ReadConsoleOutputCharacterW,
    };
    let output = Held::open("CONOUT$")?;
    // SAFETY: the handle is open, zero is a value of each field, and the calls write into memory of
    // the size that they are told.
    unsafe {
        let mut shows: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
        if GetConsoleScreenBufferInfo(output.0, &mut shows) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut row = vec![0_u16; usize::try_from(shows.dwSize.X).map_err(io::Error::other)?];
        let mut read = 0_u32;
        let from = COORD {
            X: 0,
            Y: shows.dwCursorPosition.Y,
        };
        let count = u32::try_from(row.len()).map_err(io::Error::other)?;
        if ReadConsoleOutputCharacterW(output.0, row.as_mut_ptr(), count, from, &mut read) == 0 {
            return Err(io::Error::last_os_error());
        }
        row.truncate(read as usize);
        Ok(String::from_utf16_lossy(&row).trim_end().to_owned())
    }
}

/// The modes of the input and the output of the console of the process, for the tests.
#[cfg(test)]
pub(super) fn modes() -> io::Result<[CONSOLE_MODE; 2]> {
    Ok([
        Held::open("CONIN$")?.mode()?,
        Held::open("CONOUT$")?.mode()?,
    ])
}

/// Whether the input of the console of the process echoes what is typed, for the tests.
#[cfg(test)]
pub(super) fn echoes() -> io::Result<bool> {
    Ok(modes()?[0] & ENABLE_ECHO_INPUT != 0)
}

/// Whether it gives its input as a terminal does, the marks of a paste with it, for the tests.
#[cfg(test)]
pub(super) fn gives_marks() -> io::Result<bool> {
    Ok(modes()?[0] & ENABLE_VIRTUAL_TERMINAL_INPUT != 0)
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::System::Console::SHIFT_PRESSED;

    use super::*;

    /// What the events of `typed`, each a key and its character, give of a console that gives its
    /// input as a terminal does where `as_terminal` says so, and whether it is a text.
    fn given(as_terminal: bool, typed: &[(u16, u16)]) -> (Vec<u8>, bool) {
        let mut characters = Characters {
            as_terminal,
            ..Characters::default()
        };
        let mut bytes = Vec::new();
        for (code, unit) in typed {
            let event = typed_event(*code, *unit);
            // SAFETY: the event is one of a key.
            characters.hand_on(unsafe { &event.Event.KeyEvent }, &mut |keys| {
                bytes.extend_from_slice(keys);
            });
        }
        let whole = characters.are_whole().map_err(|error| error.kind());
        assert!(matches!(whole, Ok(()) | Err(io::ErrorKind::InvalidData)));
        (bytes, whole.is_ok())
    }

    #[test]
    fn a_character_past_the_first_plane_is_whole_and_half_of_one_is_no_text() {
        let text = "a\u{e9}\u{4e2d}\u{1f351}z\r\n";
        let units: Vec<(u16, u16)> = text.encode_utf16().map(|unit| (0, unit)).collect();
        for as_terminal in [false, true] {
            assert_eq!(given(as_terminal, &units), (text.as_bytes().to_vec(), true));
            // What comes after a half is still read, as the line end that is to be found.
            assert_eq!(
                given(as_terminal, &[(0, 0xd83c), (0, 0x0d)]),
                (b"\r".to_vec(), false)
            );
            assert_eq!(given(as_terminal, &[(0, 0xdf51)]), (Vec::new(), false));
        }
    }

    #[test]
    fn the_keys_of_a_console_are_those_of_a_terminal() {
        let console = |code, unit| given(false, &[(code, unit)]).0;
        assert_eq!(console(BACKSPACE, 0x08), [ERASE]);
        assert_eq!(console(BACKSPACE, 0x7f), [ERASE_WORD]);
        assert_eq!(console(0x48, 0x08), [ERASE]);
        // The arrows, Insert, Delete and the keys of a function are keys that the line does not
        // know.
        for code in [0x21, 0x25, 0x28, 0x2d, 0x2e, 0x70, 0x87] {
            assert_eq!(console(code, 0), [ESCAPE], "{code:#x}");
        }
        // A key that changes what another types gives nothing: Shift, Ctrl, Alt, Caps Lock.
        for code in [0x10, 0x11, ALT, 0x14] {
            assert_eq!(console(code, 0), [0_u8; 0], "{code:#x}");
        }
        // A key with Ctrl that types nothing gives the character zero, but with Alt as well, which
        // some keyboards give for a key that waits for its letter, nothing.
        for (held, gives) in [
            (LEFT_CTRL_PRESSED, &[0_u8][..]),
            (RIGHT_CTRL_PRESSED, &[0]),
            (LEFT_CTRL_PRESSED | RIGHT_ALT_PRESSED, &[]),
            (0, &[]),
        ] {
            for code in [0x32, 0x35, 0x40, 0xdc] {
                assert_eq!(held_with(code, held), gives, "{code:#x} {held:#x}");
            }
        }
        // Nor does one that only changes what another types, whatever is held with it.
        for code in [0x10, 0x11, ALT, 0x14, 0x19, 0x5b, 0x90, 0xa2, 0xe5] {
            for held in [LEFT_CTRL_PRESSED, LEFT_CTRL_PRESSED | LEFT_ALT_PRESSED] {
                assert_eq!(held_with(code, held), [0_u8; 0], "{code:#x} {held:#x}");
            }
        }
        let terminal = |unit| given(true, &[(0, unit)]).0;
        assert_eq!((terminal(0x7f), terminal(0x08)), (vec![0x7f], vec![0x08]));
    }

    /// What the key `code`, which types nothing, gives with `held`.
    fn held_with(code: u16, held: u32) -> Vec<u8> {
        let mut event = typed_event(code, 0);
        event.Event.KeyEvent.dwControlKeyState = held;
        let mut bytes = Vec::new();
        // SAFETY: the event is one of a key.
        Characters::default().hand_on(unsafe { &event.Event.KeyEvent }, &mut |keys| {
            bytes.extend_from_slice(keys);
        });
        bytes
    }

    /// Ctrl with the blank makes the line no value on every layout of the keyboard. The events are
    /// those that a pseudo-console gave for it on an English, a Bulgarian and a Macedonian layout,
    /// and those that it makes where a layout has no key for the character. Ctrl that is pressed
    /// and let go alone changes nothing.
    #[test]
    fn ctrl_with_the_blank_is_no_value_on_every_layout() {
        const CTRL_KEY: u16 = 0x11;
        const ENTER: (u16, u16, u32) = (0, 0x0d, 0);
        let shift_and_ctrl = SHIFT_PRESSED | LEFT_CTRL_PRESSED;
        for (zero, is_value) in [
            (Some((0x32, shift_and_ctrl)), false),
            (Some((0xdc, LEFT_CTRL_PRESSED)), false),
            (Some((0x40, LEFT_CTRL_PRESSED)), false),
            (Some((NO_KEY, shift_and_ctrl | LEFT_ALT_PRESSED)), false),
            (None, true),
        ] {
            let typed = b"a value".iter().map(|&byte| (0, u16::from(byte), 0));
            let typed = typed
                .chain([(CTRL_KEY, 0, LEFT_CTRL_PRESSED)])
                .chain(zero.map(|(code, held)| (code, 0, held)))
                .chain([ENTER]);
            let mut characters = Characters {
                as_terminal: true,
                ..Characters::default()
            };
            let mut buffer = [0; 32];
            let mut line = Line::new(&mut buffer, edits(true));
            for (code, unit, held) in typed {
                let mut event = typed_event(code, unit);
                event.Event.KeyEvent.dwControlKeyState = held;
                // SAFETY: the event is one of a key.
                characters.hand_on(unsafe { &event.Event.KeyEvent }, &mut |keys| {
                    line.take(keys);
                });
            }
            let came = line.came();
            assert_eq!((came.ended, came.unknown), (true, !is_value), "{zero:x?}");
            assert_eq!(&buffer[..came.filled], b"a value");
        }
    }

    /// The release of a key types nothing, but that of Alt, which gives the character whose number
    /// was typed with Alt held.
    #[test]
    fn a_character_typed_by_its_number_comes_as_alt_is_let_go() {
        let mut home = typed_event(0x24, 0);
        home.Event.KeyEvent.dwControlKeyState = LEFT_ALT_PRESSED;
        let mut let_go = typed_event(0x41, 0x61);
        let_go.Event.KeyEvent.bKeyDown = FALSE;
        let mut alt = typed_event(ALT, 0xe9);
        alt.Event.KeyEvent.bKeyDown = FALSE;
        let mut bytes = Vec::new();
        for event in [home, let_go, alt] {
            // SAFETY: the event is one of a key.
            Characters::default().hand_on(unsafe { &event.Event.KeyEvent }, &mut |keys| {
                bytes.extend_from_slice(keys);
            });
        }
        assert_eq!(bytes, "\u{e9}".as_bytes());
    }

    /// A key that is held down types its character as often as the console says.
    #[test]
    fn a_key_that_is_held_down_types_as_often_as_it_was_repeated() {
        let mut event = typed_event(0x41, 0x61);
        event.Event.KeyEvent.wRepeatCount = 3;
        let mut bytes = Vec::new();
        // SAFETY: the event is one of a key.
        Characters::default().hand_on(unsafe { &event.Event.KeyEvent }, &mut |keys| {
            bytes.extend_from_slice(keys);
        });
        assert_eq!(bytes, b"aaa");
    }

    /// Backspace takes a character away and with Ctrl a word, however the console gives them, and
    /// in a paste both are text. Ctrl-V that does not paste makes the line unknown, and so do
    /// Ctrl-Z, which ends the input of other programs, and every other key with Ctrl.
    #[test]
    fn the_keys_of_a_console_edit_the_line() {
        for (as_terminal, erase, erase_word) in [
            (false, (BACKSPACE, 0x08), (BACKSPACE, 0x7f)),
            (true, (0, 0x7f), (0, 0x08)),
        ] {
            let typed = [&b"plum jams"[..], b"!"]
                .concat()
                .iter()
                .map(|&byte| (0, u16::from(byte)))
                .chain([erase, erase_word, (0, 0x61), (0, 0x0d)])
                .collect::<Vec<_>>();
            let mut buffer = [0; 32];
            let mut line = Line::new(&mut buffer, edits(as_terminal));
            assert!(line.take(&given(as_terminal, &typed).0));
            let came = line.came();
            assert!(came.ended && !came.unknown, "{came:?}");
            assert_eq!(&buffer[..came.filled], b"plum a");
        }
        let mut buffer = [0; 32];
        let mut line = Line::new(&mut buffer, edits(true));
        line.take(b"\x1b[200~a\x08\x7f\x16b\x1b[201~\r");
        let came = line.came();
        assert!(came.ended && !came.unknown, "{came:?}");
        assert_eq!(&buffer[..came.filled], b"a\x08\x7f\x16b");
        for (as_terminal, keys) in [
            (false, b"a\x16\r"),
            (true, b"a\x16\r"),
            (true, b"a\x1a\r"),
            (true, b"a\x01\r"),
        ] {
            let mut line = Line::new(&mut buffer, edits(as_terminal));
            line.take(keys);
            assert!(line.came().unknown, "{keys:?}");
        }
    }
}
