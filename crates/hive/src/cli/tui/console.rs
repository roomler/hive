//! A console of the cockpit's own on Windows, for a start without one: from a shortcut, from the
//! Run box, or by `start hive tui`.
//!
//! The manifest of the program (`build.rs`) keeps Windows from making a console for a start without
//! one, so that the daemon opens no window at logon. The cockpit is what a person starts so to look
//! at, so it makes the console itself ([`open`]). It is the one command that does: the daemon and
//! the shim of the hooks never have a console that they were not started in.
//!
//! It makes one only where a person is there to see it and nobody asked for the output elsewhere:
//! the process has no console, its standard output is not handed to it as a pipe, a file or the null
//! device, its window station is the visible one of the person, and its start did not ask for a
//! hidden window. A start by a service, or over a connection of the network, is in a station that
//! shows nothing, and in a hidden window the cockpit would wait for a key that nobody presses. Each
//! is refused as before (`NotATerminal`).
//!
//! The window goes with the process, so a failure waits in it until the person has read it
//! ([`hold`]). A console that was made and whose standard streams do not open is such a failure too:
//! the window stands, so it says why there.

use std::io::{self, BufRead as _, Write};

/// What stands below a failure in the window.
const CLOSES: &str = "Press Enter to close this window.";

/// Makes a console for this process where the module doc says so, and puts the standard streams on
/// it: `None` where it made none, else whether every stream is on it.
#[cfg(windows)]
pub(super) fn open() -> Option<io::Result<()>> {
    let made = windows::without_a_console()
        && !windows::handed_an_output()
        && windows::on_the_visible_station()
        && !windows::started_hidden()
        && windows::made();
    made.then(|| windows::streams(windows::put))
}

/// On the other systems no program makes itself a terminal.
#[cfg(not(windows))]
pub(super) fn open() -> Option<io::Result<()>> {
    None
}

/// Puts an event into the input of the console that says its size again, which wakes the thread that
/// reads the keys and stands for nothing that the person did.
#[cfg(windows)]
pub(super) fn wake() -> io::Result<()> {
    windows::size_again()
}

/// On the other systems the cockpit has no console of its own to wait in.
#[cfg(not(windows))]
pub(super) fn wake() -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Keeps the window of a console that [`open`] made until the person presses Enter.
pub(super) fn hold(errors: &mut dyn Write) {
    let _ = writeln!(errors, "{CLOSES}");
    let _ = io::stdin().lock().read_line(&mut String::new());
}

/// The calls of Windows.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that make a console and say what the process has of one, which the standard library does not give"
)]
mod windows {
    use std::fs::OpenOptions;
    use std::io;
    use std::os::windows::io::IntoRawHandle as _;

    use windows_sys::Win32::Storage::FileSystem::{FILE_TYPE_UNKNOWN, GetFileType};
    use windows_sys::Win32::System::Console::{
        AllocConsole, COORD, GetConsoleProcessList, GetStdHandle, INPUT_RECORD, INPUT_RECORD_0,
        STD_ERROR_HANDLE, STD_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
        WINDOW_BUFFER_SIZE_EVENT, WINDOW_BUFFER_SIZE_RECORD, WriteConsoleInputW,
    };
    use windows_sys::Win32::System::StationsAndDesktops::{
        GetProcessWindowStation, GetUserObjectInformationW, UOI_FLAGS, USEROBJECTFLAGS,
    };
    use windows_sys::Win32::System::Threading::{
        GetStartupInfoW, STARTF_USESHOWWINDOW, STARTUPINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    /// `WSF_VISIBLE`: the window station has a screen.
    const VISIBLE: u32 = 1;

    /// Whether the process has no console, not even a hidden one.
    pub(super) fn without_a_console() -> bool {
        let mut process = 0_u32;
        // SAFETY: the list holds one id, as the call is told; it gives 0 without a console.
        unsafe { GetConsoleProcessList(&raw mut process, 1) == 0 }
    }

    /// Whether the process was given a standard output: a handle that names something.
    pub(super) fn handed_an_output() -> bool {
        // SAFETY: the calls take a number and a handle, which may be none: its type is then unknown.
        unsafe { GetFileType(GetStdHandle(STD_OUTPUT_HANDLE)) != FILE_TYPE_UNKNOWN }
    }

    /// Whether the window station of the process is the visible one.
    pub(super) fn on_the_visible_station() -> bool {
        let mut flags = USEROBJECTFLAGS::default();
        let size = u32::try_from(size_of::<USEROBJECTFLAGS>()).unwrap_or(0);
        // SAFETY: the station is the process's own and is not closed; `flags` holds `size` bytes, and
        // the call takes no place for the size that it would need.
        let read = unsafe {
            GetUserObjectInformationW(
                GetProcessWindowStation(),
                UOI_FLAGS,
                (&raw mut flags).cast(),
                size,
                std::ptr::null_mut(),
            )
        };
        read != 0 && flags.dwFlags & VISIBLE != 0
    }

    /// Whether the start asked for a hidden window (`SW_HIDE`), which a console would then have.
    pub(super) fn started_hidden() -> bool {
        let mut startup = STARTUPINFOW::default();
        // SAFETY: the call writes what the process was started with into `startup`.
        unsafe { GetStartupInfoW(&raw mut startup) };
        startup.dwFlags & STARTF_USESHOWWINDOW != 0 && i32::from(startup.wShowWindow) == SW_HIDE
    }

    /// Puts one record of a size into the input of the console.
    pub(super) fn size_again() -> io::Result<()> {
        let record = INPUT_RECORD {
            EventType: WINDOW_BUFFER_SIZE_EVENT as u16,
            Event: INPUT_RECORD_0 {
                WindowBufferSizeEvent: WINDOW_BUFFER_SIZE_RECORD {
                    dwSize: COORD { X: 80, Y: 25 },
                },
            },
        };
        let mut put = 0_u32;
        // SAFETY: the list holds one record, as the call is told, and the handle is that of the
        // standard input of the process, which is not closed.
        let done = unsafe {
            WriteConsoleInputW(
                GetStdHandle(STD_INPUT_HANDLE),
                &raw const record,
                1,
                &raw mut put,
            )
        };
        if done == 0 || put != 1 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Makes the console, and says whether it did.
    pub(super) fn made() -> bool {
        // SAFETY: the call takes nothing, and fails where the process has a console.
        unsafe { AllocConsole() != 0 }
    }

    /// Puts each standard stream on the console with `put`, and gives the first failure. A stream
    /// that fails keeps none of the others off the console, which has the failure to show.
    pub(super) fn streams(
        mut put: impl FnMut(STD_HANDLE, &str) -> io::Result<()>,
    ) -> io::Result<()> {
        let input = put(STD_INPUT_HANDLE, "CONIN$");
        let output = put(STD_OUTPUT_HANDLE, "CONOUT$");
        let errors = put(STD_ERROR_HANDLE, "CONOUT$");
        input.and(output).and(errors)
    }

    /// Makes the end `name` of the console the standard stream `stream`.
    pub(super) fn put(stream: STD_HANDLE, name: &str) -> io::Result<()> {
        let opened = OpenOptions::new().read(true).write(true).open(name)?;
        // SAFETY: the handle is open, and stays so for as long as the process runs.
        if unsafe { SetStdHandle(stream, opened.into_raw_handle()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::io;

    use windows_sys::Win32::System::Console::{
        STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };

    /// A stream that does not open is the failure, and the others are on the console all the same,
    /// where the failure is written.
    #[test]
    fn a_stream_that_does_not_open_keeps_no_other_off_the_console() {
        let mut asked = Vec::new();
        let put = super::windows::streams(|stream, name| {
            asked.push((stream, name.to_owned()));
            if stream == STD_INPUT_HANDLE {
                return Err(io::Error::other("no input"));
            }
            Ok(())
        });
        assert_eq!(put.unwrap_err().to_string(), "no input");
        assert_eq!(
            asked,
            [
                (STD_INPUT_HANDLE, "CONIN$".to_owned()),
                (STD_OUTPUT_HANDLE, "CONOUT$".to_owned()),
                (STD_ERROR_HANDLE, "CONOUT$".to_owned()),
            ]
        );
    }
}
