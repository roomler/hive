//! The terminal at which `hive answer` asks: whether the person sees what it shows and can answer,
//! how wide and how high it is, and the dropping of what was typed before the question.
//!
//! The terminal is that of the standard streams: the item stands on the standard error, and the
//! answer is read from the standard input. On Windows it is a console. The pipe that stands for a
//! terminal of msys without ConPTY is none: it has no size and drops nothing, so nothing is granted
//! there.

use std::io::{self, IsTerminal as _};

/// How large a terminal is, in characters.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Size {
    /// Its columns: a longer line goes on in its next row.
    pub columns: usize,
    /// Its rows that are in sight at once.
    pub rows: usize,
}

/// The terminal of the person who runs the command.
pub trait Terminal {
    /// Whether a line that the person types is what the command reads: the standard input is a
    /// terminal.
    fn answers(&self) -> bool;

    /// Whether the person sees what the command shows: the standard error is a terminal.
    fn shows(&self) -> bool;

    /// How large it is now, or `None` where it does not say.
    fn size(&self) -> Option<Size>;

    /// Drops what was typed and not read yet.
    ///
    /// # Errors
    ///
    /// The system's, where the input is no terminal that drops anything.
    fn drop_typed(&self) -> io::Result<()>;
}

/// The terminal of this process.
pub struct Own;

impl Terminal for Own {
    fn answers(&self) -> bool {
        io::stdin().is_terminal()
    }

    fn shows(&self) -> bool {
        io::stderr().is_terminal()
    }

    fn size(&self) -> Option<Size> {
        system::size()
    }

    fn drop_typed(&self) -> io::Result<()> {
        system::drop_typed()
    }
}

/// Whether a whole line was typed that nothing read yet, for the test of the drop.
#[cfg(test)]
pub fn typed_line_waits() -> bool {
    system::typed_line_waits()
}

#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "the calls that ask a terminal for its size and drop its input, which the standard library does not give"
)]
mod system {
    use std::io;
    use std::mem::MaybeUninit;

    use super::Size;

    pub(super) fn size() -> Option<Size> {
        [libc::STDERR_FILENO, libc::STDOUT_FILENO]
            .into_iter()
            .find_map(|stream| {
                let mut size = MaybeUninit::<libc::winsize>::zeroed();
                // SAFETY: the call writes one `winsize`, which `size` has the room for, and a
                // stream that is no terminal fails it.
                if unsafe { libc::ioctl(stream, libc::TIOCGWINSZ, size.as_mut_ptr()) } != 0 {
                    return None;
                }
                // SAFETY: every bit pattern is a `winsize`, and it was zeroed before the call.
                let size = unsafe { size.assume_init() };
                (size.ws_col > 0 && size.ws_row > 0).then(|| Size {
                    columns: usize::from(size.ws_col),
                    rows: usize::from(size.ws_row),
                })
            })
    }

    pub(super) fn drop_typed() -> io::Result<()> {
        // SAFETY: the call takes a descriptor and a plain value.
        if unsafe { libc::tcflush(libc::STDIN_FILENO, libc::TCIFLUSH) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn typed_line_waits() -> bool {
        let mut bytes: libc::c_int = 0;
        // SAFETY: the call writes one number. A terminal that reads by lines counts whole ones.
        let asked = unsafe { libc::ioctl(libc::STDIN_FILENO, libc::FIONREAD, &raw mut bytes) };
        asked == 0 && bytes > 0
    }
}

#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls that ask a console for its size and drop its input, which the standard library does not give"
)]
mod system {
    use std::io;
    use std::mem::MaybeUninit;

    use windows_sys::Win32::System::Console::{
        CONSOLE_SCREEN_BUFFER_INFO, FlushConsoleInputBuffer, GetConsoleScreenBufferInfo,
        GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };

    use super::Size;

    pub(super) fn size() -> Option<Size> {
        [STD_ERROR_HANDLE, STD_OUTPUT_HANDLE]
            .into_iter()
            .find_map(|stream| {
                let mut info = MaybeUninit::<CONSOLE_SCREEN_BUFFER_INFO>::zeroed();
                // SAFETY: the call writes one structure, which `info` has the room for, and a
                // handle that is no console fails it.
                if unsafe { GetConsoleScreenBufferInfo(GetStdHandle(stream), info.as_mut_ptr()) }
                    == 0
                {
                    return None;
                }
                // SAFETY: every bit pattern is one of the structure, and it was zeroed before.
                let info = unsafe { info.assume_init() };
                let window = info.srWindow;
                let across = |from: i16, to: i16| {
                    usize::try_from(i32::from(to) - i32::from(from) + 1).unwrap_or(0)
                };
                // A line goes on at the width of the buffer, and what is past the window is not in
                // sight.
                let columns = across(window.Left, window.Right)
                    .min(usize::try_from(info.dwSize.X).unwrap_or(0));
                let rows = across(window.Top, window.Bottom);
                (columns > 0 && rows > 0).then_some(Size { columns, rows })
            })
    }

    pub(super) fn drop_typed() -> io::Result<()> {
        // SAFETY: the call takes a handle, and one that is no input of a console fails it.
        if unsafe { FlushConsoleInputBuffer(GetStdHandle(STD_INPUT_HANDLE)) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn typed_line_waits() -> bool {
        use windows_sys::Win32::System::Console::{INPUT_RECORD, KEY_EVENT, PeekConsoleInputW};
        let mut records = [const { MaybeUninit::<INPUT_RECORD>::zeroed() }; 128];
        let mut count = 0;
        // SAFETY: the call writes at most the 128 records that there is room for, and their number.
        let peeked = unsafe {
            PeekConsoleInputW(
                GetStdHandle(STD_INPUT_HANDLE),
                records.as_mut_ptr().cast(),
                128,
                &raw mut count,
            )
        };
        let count = usize::try_from(count).unwrap_or(0);
        peeked != 0
            && records.iter().take(count).any(|record| {
                // SAFETY: the call wrote this record, and the kind says which event it holds.
                unsafe {
                    let record = record.assume_init_ref();
                    u32::from(record.EventType) == KEY_EVENT
                        && record.Event.KeyEvent.bKeyDown != 0
                        && record.Event.KeyEvent.uChar.UnicodeChar == u16::from(b'\r')
                }
            })
    }
}

#[cfg(not(any(unix, windows)))]
mod system {
    use std::io;

    use super::Size;

    pub(super) fn size() -> Option<Size> {
        None
    }

    pub(super) fn drop_typed() -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    #[cfg(test)]
    pub(super) fn typed_line_waits() -> bool {
        false
    }
}
