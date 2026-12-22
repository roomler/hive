//! The end of the session of the user on Windows, which the daemon learns of through a window of
//! its own.
//!
//! Windows tells a process that the session of its user ends in two ways. A console hears the
//! logoff and the shutdown, but only in a process that has a console and that Windows takes for a
//! program of the console: a daemon that runs detached has none, or let go of it at its start
//! (`listen.rs`), and a process that loads `user32.dll`, as one that makes a window does, hears
//! neither (the doc of `SetConsoleCtrlHandler`). Every top-level window receives
//! `WM_QUERYENDSESSION` and then `WM_ENDSESSION`, and once its procedure returns from the second,
//! the system may end its process at any moment.
//!
//! So the daemon makes a window that is never shown ([`watch`]), on a thread of its own that takes
//! its messages. It is a top-level window, since a window that only takes messages receives none
//! that the system sends to every window. It answers `WM_QUERYENDSESSION` with yes, since the
//! daemon has nothing to ask the person before the session ends. At a `WM_ENDSESSION` that says
//! the session ends, it tells the daemon to stop ([`Watch::ended`]) and waits in its procedure
//! until the stop is done, which is when [`Stopped`] is dropped: `api.json` is removed, the store
//! is closed and the lock of the home released before the system may end the process. The stop
//! takes its grace at most (`listen.rs`, The stop), within the time that Windows gives a window
//! before it ends a process that does not answer. A `WM_ENDSESSION` that says the end was called
//! off stops nothing.

use std::cell::RefCell;
use std::io;
use std::sync::mpsc;
use std::thread;

use tokio::sync::oneshot;
use windows_sys::Win32::Foundation::{ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, MSG,
    PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage, WM_CLOSE, WM_DESTROY,
    WM_ENDSESSION, WM_QUERYENDSESSION, WNDCLASSW, WS_OVERLAPPED,
};

/// The name of the class of the window, by which a test finds the window of a daemon.
pub const CLASS: &str = "HiveDaemonSession";

/// The window of a daemon: what it tells, and the guard that lets the session end.
pub struct Watch {
    /// Ends when the session of the user ends. A window that went without an end of the session
    /// drops its end of the channel, which stops nothing.
    pub ended: oneshot::Receiver<()>,
    /// Dropped once the stop of the daemon is done, which lets the session end.
    pub stopped: Stopped,
}

/// The guard of a window: its drop lets an end of the session that waits go on, and closes the
/// window.
pub struct Stopped {
    /// Dropped to let the procedure of the window return.
    done: Option<mpsc::Sender<()>>,
    /// The window, as a number, since a handle of a window is no value that a thread may send.
    window: usize,
}

impl Stopped {
    /// The window, for a test that sends it what the system sends.
    #[cfg(test)]
    fn window(&self) -> HWND {
        self.window as HWND
    }
}

impl Drop for Stopped {
    #[allow(
        unsafe_code,
        reason = "the call of Windows that asks a window to close, which the standard library does not give"
    )]
    fn drop(&mut self) {
        drop(self.done.take());
        // SAFETY: the call takes a handle by value and no pointer; a window that is gone already
        // makes it fail, which harms nothing.
        let _ = unsafe { PostMessageW(self.window as HWND, WM_CLOSE, 0, 0) };
    }
}

/// What the procedure of the window of this thread holds.
struct State {
    /// Told once at the end of the session.
    ended: Option<oneshot::Sender<()>>,
    /// Ends once the stop is done: its sender is dropped.
    done: Option<mpsc::Receiver<()>>,
}

thread_local! {
    /// The state of the window of this thread: each window has a thread of its own.
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Makes the window of a daemon on a thread of its own, and gives what it tells and its guard
/// (the module doc). Its error is that of a window that was not made, whose thread has ended.
pub fn watch() -> io::Result<Watch> {
    let (ended, told) = oneshot::channel();
    let (done, waits) = mpsc::channel();
    let (made, making) = mpsc::channel::<io::Result<usize>>();
    thread::Builder::new()
        .name("session".to_owned())
        .spawn(move || {
            STATE.with(|state| {
                *state.borrow_mut() = Some(State {
                    ended: Some(ended),
                    done: Some(waits),
                });
            });
            let window = window();
            let ok = window.is_ok();
            let _ = made.send(window);
            if ok {
                pump();
            }
        })?;
    let window = making
        .recv()
        .map_err(|_| io::Error::other("the thread of the window ended before it made one"))??;
    Ok(Watch {
        ended: told,
        stopped: Stopped {
            done: Some(done),
            window,
        },
    })
}

/// The text of a name for Windows: wide, with its end.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Registers the class of the window, once in a process, and makes the window on this thread,
/// never shown.
#[allow(
    unsafe_code,
    reason = "the calls of Windows that make a window, which the standard library does not give"
)]
fn window() -> io::Result<usize> {
    let class = wide(CLASS);
    let title = wide("Hive daemon");
    // SAFETY: a null name asks for the module of the program, which lives as long as the process.
    let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let kind = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(procedure),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: instance,
        hIcon: std::ptr::null_mut(),
        hCursor: std::ptr::null_mut(),
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: class.as_ptr(),
    };
    // SAFETY: the class names a procedure of the right type and a name that ends with a zero,
    // which outlive the call; the system copies what it keeps.
    if unsafe { RegisterClassW(&raw const kind) } == 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != i32::try_from(ERROR_CLASS_ALREADY_EXISTS).ok() {
            return Err(error);
        }
    }
    // SAFETY: the class and the title end with a zero and outlive the call; no parent, menu or
    // parameter is given. The window is not visible, as no style shows it.
    let window = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        )
    };
    if window.is_null() {
        return Err(io::Error::last_os_error());
    }
    Ok(window as usize)
}

/// Takes the messages of the windows of this thread until its window is destroyed.
#[allow(
    unsafe_code,
    reason = "the calls of Windows that take the messages of a window, which the standard library does not give"
)]
fn pump() {
    let mut message = MSG::default();
    // SAFETY: the message is written by the call and read by the two after it; a result of 0 is
    // the end, and -1 an error, which ends the loop too.
    while unsafe { GetMessageW(&raw mut message, std::ptr::null_mut(), 0, 0) } > 0 {
        // SAFETY: the message is the one that the call above wrote.
        unsafe {
            TranslateMessage(&raw const message);
            DispatchMessageW(&raw const message);
        }
    }
}

/// The procedure of the window (the module doc).
#[allow(
    unsafe_code,
    reason = "the procedure of a window, which Windows calls and which hands what it does not answer to the system"
)]
unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    word: WPARAM,
    long: LPARAM,
) -> LRESULT {
    match message {
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            if word != 0 {
                let (ended, done) = STATE.with(|state| {
                    state.borrow_mut().as_mut().map_or((None, None), |state| {
                        (state.ended.take(), state.done.take())
                    })
                });
                if let Some(ended) = ended {
                    let _ = ended.send(());
                }
                // The guard drops its sender once the stop is done, which ends the wait.
                if let Some(done) = done {
                    let _ = done.recv();
                }
            }
            0
        }
        WM_CLOSE => {
            // SAFETY: the window is this procedure's own, and alive while it takes a message.
            unsafe { DestroyWindow(window) };
            0
        }
        WM_DESTROY => {
            // SAFETY: the call takes a number and ends the loop of the messages of this thread.
            unsafe { PostQuitMessage(0) };
            0
        }
        // SAFETY: what the procedure does not answer goes to the system, as it came.
        _ => unsafe { DefWindowProcW(window, message, word, long) },
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use windows_sys::Win32::UI::WindowsAndMessaging::{ENDSESSION_LOGOFF, SendMessageW};

    use super::*;

    /// How long a test waits at most for what comes, a channel timeout.
    const WAIT: Duration = Duration::from_secs(30);

    /// How long a test waits for what is not to come before it holds that it did not, a channel
    /// timeout: a procedure that did not wait returns within it.
    const SHORT: Duration = Duration::from_millis(500);

    /// Sends `message` to the window of `stopped` as the system sends it, from a thread of the
    /// test, and gives the answer once the procedure returned.
    #[allow(
        unsafe_code,
        reason = "the call of Windows that sends a window a message, as the system sends it"
    )]
    fn sent(stopped: &Stopped, message: u32, word: WPARAM) -> mpsc::Receiver<LRESULT> {
        let window = stopped.window() as usize;
        let (answered, answer) = mpsc::channel();
        thread::spawn(move || {
            let long = LPARAM::try_from(ENDSESSION_LOGOFF).unwrap_or(0);
            // SAFETY: the call takes the handle and the words by value and no pointer.
            let result = unsafe { SendMessageW(window as HWND, message, word, long) };
            let _ = answered.send(result);
        });
        answer
    }

    /// The end of the session asks the daemon to stop and lets the session end only once the stop
    /// is done, where a daemon without a console would hear nothing of it.
    #[test]
    fn the_end_of_the_session_stops_the_daemon_and_waits_until_the_stop_is_done() {
        let Watch { mut ended, stopped } = watch().expect("the window is made");
        let asked = sent(&stopped, WM_QUERYENDSESSION, 0);
        assert_eq!(
            asked.recv_timeout(WAIT).ok(),
            Some(1),
            "the window lets the session end"
        );
        assert!(
            ended.try_recv().is_err(),
            "the question before the end stops nothing"
        );
        let ending = sent(&stopped, WM_ENDSESSION, 1);
        ended
            .blocking_recv()
            .expect("the end of the session asks the daemon to stop");
        assert!(
            ending.recv_timeout(SHORT).is_err(),
            "the window let the session end before the stop was done"
        );
        drop(stopped);
        assert_eq!(
            ending.recv_timeout(WAIT).ok(),
            Some(0),
            "the session ends once the stop is done"
        );
    }

    /// An end of the session that was called off stops nothing, and a window whose guard went
    /// stops nothing either.
    #[test]
    fn an_end_of_the_session_called_off_stops_nothing() {
        let Watch { mut ended, stopped } = watch().expect("the window is made");
        let called_off = sent(&stopped, WM_ENDSESSION, 0);
        assert_eq!(
            called_off.recv_timeout(WAIT).ok(),
            Some(0),
            "an end called off is answered at once"
        );
        assert!(
            matches!(ended.try_recv(), Err(oneshot::error::TryRecvError::Empty)),
            "an end called off stops nothing"
        );
        drop(stopped);
        assert!(
            ended.blocking_recv().is_err(),
            "a window that closed tells no end of the session"
        );
    }
}
