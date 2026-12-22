//! `hive tui` on Windows where it is started without a console, as a shortcut, the Run box and
//! `start hive tui` start it: it opens a console of its own and draws there, and a start that fails
//! waits there until it is read. Where its output is handed elsewhere, where its window station
//! shows nothing and where its window is hidden, it opens none.
//!
//! A test runs itself again as a process without a console ([`again_without_a_console`]), and that
//! process starts the cockpit, joins its console, reads its screen and types into it. Every wait is
//! a count of pauses (`sources::pause`).
//!
//! **No window shows on the desktop of the person who runs the tests**, and two things together keep
//! it so. The cockpit starts on a desktop of its own, where the window of a console of Windows
//! itself opens. But where another program is the default terminal, as Windows Terminal is, Windows
//! hands it a new console whatever the desktop, and its window opens on the person's. It hands
//! none over where the start asks for a window that is minimised and not active, so every start
//! here asks for that, or for a hidden one. The tests hold that the window stands on the desktop of
//! their own.
//!
//! A Windows before Windows 11 24H2 and Windows Server 2025 passes over the policy of the manifest
//! and gives the program a console itself, so nothing here is judged there, and the test says so.

use std::fs::{self, File};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use hive::daemon::sources::pause;
use hive_testkit::mock_api::logs;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::server::Server as _;

use windows::{Cockpit, Joined, Start};

/// The variable under which a test runs again as a process without a console. Unset, the test
/// starts itself so.
const WITHOUT: &str = "HIVE_TUI_WITHOUT_A_CONSOLE";

/// The build of Windows 11 24H2 and Windows Server 2025, the first that reads the policy of the
/// manifest.
const READS_THE_POLICY: u32 = 26_100;

/// How many pauses of a tenth of a second a test waits at most for the cockpit: a minute and a
/// half, which only a failure reaches.
const LOOKS: u32 = 900;

/// Whether this is the process without a console.
fn without_a_console() -> bool {
    std::env::var_os(WITHOUT).is_some()
}

/// The build of this Windows, as `ver` of the command shell names it: `10.0.<build>.<revision>`.
fn build() -> u32 {
    use std::os::windows::process::CommandExt as _;

    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    let said = Command::new("cmd.exe")
        .args(["/d", "/c", "ver"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .expect("the command shell says its version");
    let said = String::from_utf8_lossy(&said.stdout).into_owned();
    said.split_once("10.0.")
        .and_then(|(_, rest)| rest.split(|sign: char| !sign.is_ascii_digit()).next())
        .and_then(|build| build.parse().ok())
        .unwrap_or_else(|| panic!("the version of Windows names no build: {said:?}"))
}

/// Runs the test `name` of this file again as a process without a console, in the home `home`,
/// holds it to its end, and prints what it said of what it judged. On a Windows that gives the
/// cockpit a console itself it runs nothing, and says that.
fn again_without_a_console(name: &str, home: &Path) {
    use std::os::windows::process::CommandExt as _;

    use windows_sys::Win32::System::Threading::DETACHED_PROCESS;

    let build = build();
    if build < READS_THE_POLICY {
        println!("{name}: not judged, since build {build} of Windows gives the cockpit a console");
        return;
    }
    let again = Command::new(std::env::current_exe().expect("the program of the test"))
        .args(["--exact", &format!("console::{name}"), "--nocapture"])
        .env(WITHOUT, "1")
        .env("HIVE_HOME", home)
        .env("TERM", "xterm-256color")
        .env_remove("NO_COLOR")
        .creation_flags(DETACHED_PROCESS)
        .stdin(Stdio::null())
        .output()
        .expect("the test starts itself without a console");
    assert!(
        again.status.success(),
        "without a console: {}{}",
        String::from_utf8_lossy(&again.stdout),
        String::from_utf8_lossy(&again.stderr)
    );
    print!("{}", String::from_utf8_lossy(&again.stdout));
}

/// Looks with `look` until it gives something, a pause apart, at most [`LOOKS`] times.
fn until<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    for _ in 0..LOOKS {
        if let Some(found) = look() {
            return found;
        }
        pause(Duration::from_millis(100));
    }
    panic!("{what} did not come");
}

/// Starts `hive tui` with no console and joins the one that it opens, whose window stands on the
/// desktop of the test. Gives `None` where this process is on a window station that shows nothing,
/// as that of a service: there the cockpit is refused with the code 2.
fn opened(start: Start<'_>) -> Option<(Cockpit, Joined)> {
    let hive = Path::new(env!("CARGO_BIN_EXE_hive"));
    let mut cockpit = Cockpit::start(hive, start);
    if !windows::on_the_visible_station() {
        let code = until("the end of the cockpit", || cockpit.ended());
        assert_eq!(code, 2, "nobody sees a console of this window station");
        println!("no console was opened or judged: this window station shows nothing");
        return None;
    }
    let console = until("a console of the cockpit", || {
        assert_eq!(cockpit.ended(), None, "the cockpit ended without a console");
        cockpit.join()
    });
    assert!(
        cockpit.has_the_window_of(&console),
        "the console has no window on the desktop of the test: another program shows it"
    );
    println!("a console opened, with its window on the desktop of the test");
    Some((cockpit, console))
}

/// Holds that a start opens no console and ends with the code 2 and its sentence, which the test
/// finds in the file `errors` of the home that the start was handed.
fn refused(start: Start<'_>, errors: &Path) {
    let hive = Path::new(env!("CARGO_BIN_EXE_hive"));
    let mut cockpit = Cockpit::start(hive, start);
    let code = until("the end of the cockpit", || {
        // A console that it opened would wait there for a key.
        assert!(cockpit.join().is_none(), "the cockpit opened a console");
        cockpit.ended()
    });
    let said = fs::read_to_string(errors).expect("the errors of the cockpit");
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("no terminal"), "{said}");
    println!("no console was opened");
}

/// A new file in the home of the test, for a stream of the cockpit.
fn file(home: &Path, name: &str) -> File {
    File::create_new(home.join(name)).expect("a file of the test")
}

/// The home of the test in the process without a console.
fn home() -> std::path::PathBuf {
    std::env::var_os("HIVE_HOME")
        .expect("the home of the test")
        .into()
}

/// Reads the screen of the console until it holds every one of `texts`.
fn shows(console: &Joined, texts: &[&str]) {
    let mut last = String::new();
    for _ in 0..LOOKS {
        last = console.screen();
        if texts.iter().all(|text| last.contains(text)) {
            return;
        }
        pause(Duration::from_millis(100));
    }
    panic!("the console does not show {texts:?}:\n{last}");
}

/// Without a console the cockpit opens one, draws there and takes its keys there: `q` ends it.
/// It does so too where the program that starts it leaves a handle that names nothing as its output.
#[test]
fn a_start_without_a_console_opens_one_and_draws_there() {
    if !without_a_console() {
        let server = crate::served::daemon(&logs().join("seed"), Duration::from_secs(90));
        again_without_a_console(
            "a_start_without_a_console_opens_one_and_draws_there",
            server.home(),
        );
        return;
    }
    let start = Start {
        stale: true,
        ..Start::default()
    };
    let Some((mut cockpit, console)) = opened(start) else {
        return;
    };
    shows(&console, &["HIVE", "RUNS", "quit"]);
    console.types('q');
    let code = until("the end of the cockpit", || cockpit.ended());
    assert_eq!(code, 0, "q ends the cockpit with 0");
}

/// A start that fails in a console of its own says why there, and the window stays until Enter. It
/// does so whatever its input and its errors were handed: both are the console's.
#[test]
fn a_failure_in_a_console_of_its_own_waits_until_it_is_read() {
    if !without_a_console() {
        let home = Home::new("tui-console").expect("a home of the test");
        again_without_a_console(
            "a_failure_in_a_console_of_its_own_waits_until_it_is_read",
            home.folder(),
        );
        return;
    }
    let (input, errors) = (file(&home(), "input"), file(&home(), "errors"));
    let start = Start {
        input: Some(&input),
        errors: Some(&errors),
        ..Start::default()
    };
    let Some((mut cockpit, console)) = opened(start) else {
        return;
    };
    shows(
        &console,
        &["hive tui: ", "Press Enter to close this window."],
    );
    assert_eq!(cockpit.ended(), None, "the window waits");
    console.types('\r');
    let code = until("the end of the cockpit", || cockpit.ended());
    assert_eq!(code, 1, "the start failed");
}

/// Where the output of the cockpit goes to a program, no person asked for a window: it is refused
/// with the code 2, as in a shell.
#[test]
fn an_output_handed_elsewhere_opens_no_console() {
    if !without_a_console() {
        let home = Home::new("tui-handed").expect("a home of the test");
        again_without_a_console("an_output_handed_elsewhere_opens_no_console", home.folder());
        return;
    }
    let (output, errors) = (file(&home(), "output"), file(&home(), "errors"));
    let start = Start {
        output: Some(&output),
        errors: Some(&errors),
        ..Start::default()
    };
    refused(start, &home().join("errors"));
}

/// A start that asks for a hidden window has nobody to press a key in it: it is refused with the
/// code 2, and waits for nothing.
#[test]
fn a_start_with_a_hidden_window_opens_no_console() {
    if !without_a_console() {
        let home = Home::new("tui-hidden").expect("a home of the test");
        again_without_a_console(
            "a_start_with_a_hidden_window_opens_no_console",
            home.folder(),
        );
        return;
    }
    let errors = file(&home(), "errors");
    let start = Start {
        errors: Some(&errors),
        hidden: true,
        ..Start::default()
    };
    refused(start, &home().join("errors"));
}

/// On a window station that shows nothing, as that of a service, nobody sees a console: the start is
/// refused with the code 2.
#[test]
fn a_window_station_that_shows_nothing_gets_no_console() {
    if !without_a_console() {
        let home = Home::new("tui-station").expect("a home of the test");
        again_without_a_console(
            "a_window_station_that_shows_nothing_gets_no_console",
            home.folder(),
        );
        return;
    }
    windows::leave_the_visible_station();
    assert!(!windows::on_the_visible_station());
    let errors = file(&home(), "errors");
    let start = Start {
        errors: Some(&errors),
        ..Start::default()
    };
    refused(start, &home().join("errors"));
}

/// The calls of Windows.
#[allow(
    unsafe_code,
    reason = "the calls of Windows that start a program on a desktop of its own and read and write the console of another process, which the standard library does not give"
)]
mod windows {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{
        CloseHandle, GENERIC_ALL, HANDLE, HANDLE_FLAG_INHERIT, HWND, LPARAM, SetHandleInformation,
        TRUE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Console::{
        AttachConsole, CONSOLE_SCREEN_BUFFER_INFO, COORD, FreeConsole, GetConsoleScreenBufferInfo,
        GetConsoleWindow, INPUT_RECORD, INPUT_RECORD_0, KEY_EVENT, KEY_EVENT_RECORD,
        KEY_EVENT_RECORD_0, ReadConsoleOutputCharacterW, WriteConsoleInputW,
    };
    use windows_sys::Win32::System::StationsAndDesktops::{
        CloseDesktop, CreateDesktopW, CreateWindowStationW, EnumDesktopWindows,
        GetProcessWindowStation, GetUserObjectInformationW, HDESK, SetProcessWindowStation,
        UOI_FLAGS, UOI_NAME, USEROBJECTFLAGS,
    };
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, GetExitCodeProcess, PROCESS_INFORMATION, STARTF_USESHOWWINDOW,
        STARTF_USESTDHANDLES, STARTUPINFOW, TerminateProcess, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWMINNOACTIVE};

    /// Whether the window station of this process is the visible one: `WSF_VISIBLE`.
    pub(super) fn on_the_visible_station() -> bool {
        let mut flags = USEROBJECTFLAGS::default();
        let size = u32::try_from(size_of::<USEROBJECTFLAGS>()).expect("a dozen bytes");
        // SAFETY: the station is the process's own, and `flags` holds `size` bytes.
        let read = unsafe {
            GetUserObjectInformationW(
                GetProcessWindowStation(),
                UOI_FLAGS,
                (&raw mut flags).cast(),
                size,
                ptr::null_mut(),
            )
        };
        assert_ne!(read, 0, "{}", io::Error::last_os_error());
        flags.dwFlags & 1 != 0
    }

    /// Puts this process on a new window station, which no screen shows, for as long as it runs.
    pub(super) fn leave_the_visible_station() {
        // SAFETY: the arguments that are null may be, and the station stays open.
        let moved = unsafe {
            let station = CreateWindowStationW(ptr::null(), 0, GENERIC_ALL, ptr::null());
            assert!(!station.is_null(), "{}", io::Error::last_os_error());
            SetProcessWindowStation(station)
        };
        assert_ne!(moved, 0, "{}", io::Error::last_os_error());
    }

    /// The name of the window station of this process.
    fn station() -> String {
        let mut name = [0_u16; 256];
        let size = u32::try_from(size_of_val(&name)).expect("half a kilobyte");
        // SAFETY: the station is the process's own, and `name` holds `size` bytes.
        let read = unsafe {
            GetUserObjectInformationW(
                GetProcessWindowStation(),
                UOI_NAME,
                name.as_mut_ptr().cast(),
                size,
                ptr::null_mut(),
            )
        };
        assert_ne!(read, 0, "{}", io::Error::last_os_error());
        let end = name.iter().position(|unit| *unit == 0);
        String::from_utf16_lossy(&name[..end.expect("a zero ends the name")])
    }

    /// A text as Windows takes it: in UTF-16, ended by a zero.
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    /// Looks at one window of a desktop, and writes null over the window that `sought` points to where
    /// it is that one.
    unsafe extern "system" fn found(window: HWND, sought: LPARAM) -> i32 {
        let sought = ptr::with_exposed_provenance_mut::<HWND>(sought.cast_unsigned());
        // SAFETY: `has_the_window_of` gives the place of a window that outlives its look.
        unsafe {
            if *sought == window {
                *sought = ptr::null_mut();
            }
        }
        TRUE
    }

    /// A handle far above those that a new process has.
    const NAMES_NOTHING: HANDLE = ptr::without_provenance_mut(0x00ff_fffc);

    /// How a cockpit is started: by default with no stream, and with a window that is minimised.
    #[derive(Default)]
    pub(super) struct Start<'a> {
        /// What it is handed as its standard input.
        pub(super) input: Option<&'a File>,
        /// What it is handed as its standard output.
        pub(super) output: Option<&'a File>,
        /// What it is handed as its standard error.
        pub(super) errors: Option<&'a File>,
        /// Whether its standard output is a handle that names nothing, where `output` is none.
        pub(super) stale: bool,
        /// Whether its window is to be hidden.
        pub(super) hidden: bool,
    }

    /// The handle of a stream for the cockpit, which it inherits, or none.
    fn handed(stream: Option<&File>) -> HANDLE {
        let Some(file) = stream else {
            return ptr::null_mut();
        };
        let handle = file.as_raw_handle();
        // SAFETY: the handle is open.
        let set = unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
        assert_ne!(set, 0, "{}", io::Error::last_os_error());
        handle
    }

    /// `hive tui` on a desktop of its own, ended by the drop where it still runs.
    pub(super) struct Cockpit {
        id: u32,
        process: OwnedHandle,
        desktop: HDESK,
    }

    impl Cockpit {
        /// Starts the cockpit with no flag of the console, as the desktop of Windows starts a
        /// program, on a new desktop that no screen shows. The state of its window keeps Windows
        /// from handing its console to the default terminal: the module doc says why.
        pub(super) fn start(hive: &Path, start: Start<'_>) -> Self {
            let name = format!("hive-tui-{}", std::process::id());
            let desktop_name = wide(&name);
            // SAFETY: the name is ended by a zero, and the arguments that are null may be.
            let desktop = unsafe {
                CreateDesktopW(
                    desktop_name.as_ptr(),
                    ptr::null(),
                    ptr::null(),
                    0,
                    GENERIC_ALL,
                    ptr::null(),
                )
            };
            assert!(!desktop.is_null(), "{}", io::Error::last_os_error());
            let mut place = wide(&format!("{}\\{name}", station()));
            let program = wide(hive.to_str().expect("the path of the program is text"));
            let mut line = wide("hive tui");
            let show = if start.hidden {
                SW_HIDE
            } else {
                SW_SHOWMINNOACTIVE
            };
            let startup = STARTUPINFOW {
                cb: u32::try_from(size_of::<STARTUPINFOW>()).expect("a hundred bytes"),
                lpDesktop: place.as_mut_ptr(),
                // Without the flag of the streams Windows would hand the cockpit those of this
                // process where the start names none.
                dwFlags: STARTF_USESTDHANDLES | STARTF_USESHOWWINDOW,
                wShowWindow: u16::try_from(show).expect("a small number"),
                hStdInput: handed(start.input),
                hStdOutput: if start.stale {
                    NAMES_NOTHING
                } else {
                    handed(start.output)
                },
                hStdError: handed(start.errors),
                ..STARTUPINFOW::default()
            };
            let mut started = PROCESS_INFORMATION::default();
            // SAFETY: each text is ended by a zero and lives through the call, as the files of the
            // streams do, the line may be written, and `started` takes the handles of the new process.
            let made = unsafe {
                CreateProcessW(
                    program.as_ptr(),
                    line.as_mut_ptr(),
                    ptr::null(),
                    ptr::null(),
                    TRUE,
                    0,
                    ptr::null(),
                    ptr::null(),
                    &raw const startup,
                    &raw mut started,
                )
            };
            assert_ne!(made, 0, "{}", io::Error::last_os_error());
            // SAFETY: the call gave both handles: nothing uses that of the thread, and the other is
            // owned from here on.
            let process = unsafe {
                CloseHandle(started.hThread);
                OwnedHandle::from_raw_handle(started.hProcess)
            };
            Self {
                id: started.dwProcessId,
                process,
                desktop,
            }
        }

        /// The code of the cockpit once it ended.
        pub(super) fn ended(&mut self) -> Option<u32> {
            let mut code = 0;
            // SAFETY: the handle is open, and the call writes the code.
            unsafe {
                if WaitForSingleObject(self.process.as_raw_handle(), 0) != WAIT_OBJECT_0 {
                    return None;
                }
                assert_ne!(
                    GetExitCodeProcess(self.process.as_raw_handle(), &raw mut code),
                    0
                );
            }
            Some(code)
        }

        /// Joins the console of the cockpit, where it has one.
        pub(super) fn join(&self) -> Option<Joined> {
            // SAFETY: the call takes an id, and changes the console of this process alone.
            if unsafe { AttachConsole(self.id) } == 0 {
                return None;
            }
            let open = |name: &str| OpenOptions::new().read(true).write(true).open(name);
            Some(Joined {
                input: open("CONIN$").expect("the input of the console opens"),
            })
        }

        /// Whether the console that this process has joined has its window on the desktop of the
        /// cockpit. The window of a console that Windows handed to another program is not there.
        pub(super) fn has_the_window_of(&self, _joined: &Joined) -> bool {
            // SAFETY: the call takes nothing.
            let mut sought = unsafe { GetConsoleWindow() };
            if sought.is_null() {
                return false;
            }
            let place = (&raw mut sought).expose_provenance().cast_signed();
            // SAFETY: the desktop is open, and `sought` outlives the call, which alone uses it.
            let looked = unsafe { EnumDesktopWindows(self.desktop, Some(found), place) };
            looked != 0 && sought.is_null()
        }
    }

    impl Drop for Cockpit {
        fn drop(&mut self) {
            // The code 0 lets a terminal that has the console after all close its window.
            // SAFETY: both handles are this value's own, and the desktop is not used after.
            unsafe {
                TerminateProcess(self.process.as_raw_handle(), 0);
                CloseDesktop(self.desktop);
            }
        }
    }

    /// The console of the cockpit, which this process has joined and leaves at the drop.
    pub(super) struct Joined {
        input: File,
    }

    impl Joined {
        /// The text of the screen that the console shows now.
        pub(super) fn screen(&self) -> String {
            let Ok(output) = OpenOptions::new().read(true).write(true).open("CONOUT$") else {
                return String::new();
            };
            let mut info = CONSOLE_SCREEN_BUFFER_INFO::default();
            // SAFETY: the handle is open, and the call writes the size of the screen.
            if unsafe { GetConsoleScreenBufferInfo(output.as_raw_handle(), &raw mut info) } == 0 {
                return String::new();
            }
            let mut text = String::new();
            for row in info.srWindow.Top..=info.srWindow.Bottom {
                let mut line = vec![0_u16; usize::try_from(info.dwSize.X).unwrap_or(0)];
                let mut read = 0;
                // SAFETY: the line holds as many characters as the call is told.
                unsafe {
                    ReadConsoleOutputCharacterW(
                        output.as_raw_handle(),
                        line.as_mut_ptr(),
                        u32::try_from(line.len()).unwrap_or(0),
                        COORD { X: 0, Y: row },
                        &raw mut read,
                    )
                };
                line.truncate(usize::try_from(read).unwrap_or(0));
                text.push_str(String::from_utf16_lossy(&line).trim_end());
                text.push('\n');
            }
            text
        }

        /// Types one key: a letter, or Enter as `'\r'`.
        pub(super) fn types(&self, key: char) {
            let unit = u16::try_from(u32::from(key)).expect("a key of one unit");
            let virtual_key = u16::try_from(u32::from(key.to_ascii_uppercase())).expect("a key");
            let records = [1, 0].map(|down| INPUT_RECORD {
                EventType: u16::try_from(KEY_EVENT).expect("a small number"),
                Event: INPUT_RECORD_0 {
                    KeyEvent: KEY_EVENT_RECORD {
                        bKeyDown: down,
                        wRepeatCount: 1,
                        wVirtualKeyCode: virtual_key,
                        wVirtualScanCode: 0,
                        uChar: KEY_EVENT_RECORD_0 { UnicodeChar: unit },
                        dwControlKeyState: 0,
                    },
                },
            });
            let mut written = 0;
            // SAFETY: the handle is open, and the list holds as many records as the call is told.
            let typed = unsafe {
                WriteConsoleInputW(
                    self.input.as_raw_handle(),
                    records.as_ptr(),
                    2,
                    &raw mut written,
                )
            };
            assert_ne!(typed, 0, "{}", io::Error::last_os_error());
        }
    }

    impl Drop for Joined {
        fn drop(&mut self) {
            // SAFETY: the call takes nothing, and leaves the console that this process joined.
            unsafe { FreeConsole() };
        }
    }
}
