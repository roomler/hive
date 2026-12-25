//! Windows: the registry of the user, through the calls of the system, which the standard library
//! does not give. Setup writes one value, `Path` of `HKCU\Environment`, and sends the notice of a
//! change of the environment. `hive doctor` reads one more: `LongPathsEnabled` under
//! `HKLM\SYSTEM\CurrentControlSet\Control\FileSystem`, which every user may read. A launch of a session that
//! starts alone reads another, the policy that a harness takes from the keys of the user ([`user_text`]).
//!
//! No program is started for any of it: `reg.exe` and `setx` are not used, since `setx` cuts a
//! value at 1024 characters and joins the machine's path into the user's.
//!
//! The calls are `RegOpenKeyExW`, `RegCreateKeyExW`, `RegQueryValueExW`, `RegSetValueExW`,
//! `RegDeleteValueW`, `RegGetValueW`, `ExpandEnvironmentStringsW` and `SendMessageTimeoutW` with
//! `HWND_BROADCAST`, `SMTO_ABORTIFHUNG` and a bound of [`NOTICE_MOST`] that the system holds.
//! They need the features `Win32_System_Registry`, `Win32_System_Environment` and
//! `Win32_UI_WindowsAndMessaging` of `windows-sys`, on the line of this crate. The unsafe code is
//! allowed by name in the inner module `calls` alone.

use std::io;
use std::time::Duration;

use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_EXPAND_SZ, REG_SZ,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{SMTO_ABORTIFHUNG, WM_SETTINGCHANGE};

/// The key of the user's environment, under [`USER`].
pub const ENVIRONMENT: &str = "Environment";

/// The value of the user's path in [`ENVIRONMENT`].
pub const PATH: &str = "Path";

/// The key of the switch of long paths, under [`MACHINE`].
pub const FILE_SYSTEM: &str = r"SYSTEM\CurrentControlSet\Control\FileSystem";

/// The root of the user's keys.
pub const USER: HKEY = HKEY_CURRENT_USER;

/// The root of the machine's keys, which setup never writes.
pub const MACHINE: HKEY = HKEY_LOCAL_MACHINE;

/// The two types of a string value that `Path` may have.
pub const TYPES: [u32; 2] = [REG_SZ, REG_EXPAND_SZ];

/// The notice of a change of the environment, and the flag that keeps a hung window from holding it.
pub const NOTICE: (u32, u32) = (WM_SETTINGCHANGE, SMTO_ABORTIFHUNG);

/// The bound of the notice of a change of the environment, which a window that hangs does not
/// stretch.
pub const NOTICE_MOST: Duration = Duration::from_secs(5);

/// A string value of the registry, with its type.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Text {
    /// The text, without its closing zero.
    pub text: String,
    /// Whether its type is `REG_EXPAND_SZ`, whose `%NAME%` the system expands.
    pub expand: bool,
}

/// The value `Path` of the key `key` under [`USER`], or `None` where there is none. Setup passes
/// [`ENVIRONMENT`]; a test passes a key of its own.
pub fn user_path(key: &str) -> io::Result<Option<Text>> {
    calls::read_text(USER, key, PATH)
}

/// The text value `name` of the key `key` under [`USER`], or `None` where there is none. A value of another
/// type is an error, so whoever asks whether one is there is never told that none is.
pub fn user_text(key: &str, name: &str) -> io::Result<Option<Text>> {
    calls::read_text(USER, key, name)
}

/// Writes the value `Path` of the key `key` under [`USER`], or removes it where `value` is
/// `None`. Where the key is [`ENVIRONMENT`], whose `Path` the system reads, the notice of a
/// change of the environment is sent then.
pub fn set_user_path(key: &str, value: Option<&Text>) -> io::Result<()> {
    calls::write_text(USER, key, PATH, value)?;
    if key == ENVIRONMENT {
        calls::notice();
    }
    Ok(())
}

/// `LongPathsEnabled` under `HKLM\SYSTEM\CurrentControlSet\Control\FileSystem`: `None` where the
/// value is missing, which is off.
pub fn long_paths() -> io::Result<Option<u32>> {
    calls::read_number(MACHINE, FILE_SYSTEM, "LongPathsEnabled")
}

/// Expands the `%NAME%` of a value with the user's environment (`ExpandEnvironmentStringsW`). A
/// text that the system does not expand is given back as it is.
pub fn expand(text: &str) -> String {
    calls::expand(text).unwrap_or_else(|| text.to_owned())
}

/// The calls of the system.
#[allow(
    unsafe_code,
    reason = "the calls of Windows that read and write a value of the registry, expand the variables of a text and send the notice of a change of the environment, which the standard library does not give"
)]
mod calls {
    use std::io;
    use std::ptr;

    use windows_sys::Win32::Foundation::{
        ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, WIN32_ERROR,
    };
    use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;
    use windows_sys::Win32::System::Registry::{
        HKEY, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE,
        REG_SAM_FLAGS, REG_SZ, RRF_RT_REG_DWORD, RegCloseKey, RegCreateKeyExW, RegDeleteValueW,
        RegGetValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, SendMessageTimeoutW};

    use super::{NOTICE, NOTICE_MOST, Text};

    /// A text as Windows takes it, ending with a zero.
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// The error of a status of the registry.
    fn failed(status: WIN32_ERROR) -> io::Error {
        io::Error::from_raw_os_error(i32::try_from(status).unwrap_or(i32::MAX))
    }

    /// An open key, closed when it is let go.
    struct Key(HKEY);

    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: the key is open, and is closed once.
            unsafe {
                RegCloseKey(self.0);
            }
        }
    }

    /// Opens `path` under `root` with `access`: `None` where the key is missing.
    fn open(root: HKEY, path: &str, access: REG_SAM_FLAGS) -> io::Result<Option<Key>> {
        let mut key: HKEY = ptr::null_mut();
        let path = wide(path);
        // SAFETY: the path ends with a zero, and the call writes one key into `key`.
        let status = unsafe { RegOpenKeyExW(root, path.as_ptr(), 0, access, &raw mut key) };
        match status {
            ERROR_SUCCESS => Ok(Some(Key(key))),
            ERROR_FILE_NOT_FOUND => Ok(None),
            status => Err(failed(status)),
        }
    }

    /// The string value `name` of the key `path` under `root`, with its type: `None` where the
    /// key or the value is missing. A value of another type is an error.
    pub(super) fn read_text(root: HKEY, path: &str, name: &str) -> io::Result<Option<Text>> {
        let Some(key) = open(root, path, KEY_QUERY_VALUE)? else {
            return Ok(None);
        };
        let name = wide(name);
        let mut size = 0_u32;
        let mut kind = 0_u32;
        loop {
            // SAFETY: the name ends with a zero, and with no buffer the call writes the type and
            // the size of the value alone.
            let status = unsafe {
                RegQueryValueExW(
                    key.0,
                    name.as_ptr(),
                    ptr::null(),
                    &raw mut kind,
                    ptr::null_mut(),
                    &raw mut size,
                )
            };
            match status {
                ERROR_SUCCESS => {}
                ERROR_FILE_NOT_FOUND => return Ok(None),
                status => return Err(failed(status)),
            }
            if kind != REG_SZ && kind != REG_EXPAND_SZ {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("the value is of the type {kind}, which holds no text"),
                ));
            }
            // A value whose size is odd is read whole, with room for a closing zero.
            let mut buffer = vec![0_u16; (size as usize).div_ceil(2) + 1];
            let mut room = u32::try_from(buffer.len() * 2).unwrap_or(u32::MAX);
            // SAFETY: the buffer holds `room` bytes, and the call writes at most that many.
            let status = unsafe {
                RegQueryValueExW(
                    key.0,
                    name.as_ptr(),
                    ptr::null(),
                    &raw mut kind,
                    buffer.as_mut_ptr().cast(),
                    &raw mut room,
                )
            };
            match status {
                ERROR_SUCCESS => {
                    buffer.truncate((room as usize) / 2);
                    while buffer.last() == Some(&0) {
                        buffer.pop();
                    }
                    let text = String::from_utf16(&buffer).map_err(|_| {
                        io::Error::new(io::ErrorKind::InvalidData, "the value is no Unicode text")
                    })?;
                    return Ok(Some(Text {
                        text,
                        expand: kind == REG_EXPAND_SZ,
                    }));
                }
                // The value grew between the two calls: they are made again.
                ERROR_MORE_DATA => size = room,
                ERROR_FILE_NOT_FOUND => return Ok(None),
                status => return Err(failed(status)),
            }
        }
    }

    /// Writes the string value `name` of the key `path` under `root` with its type, making the key
    /// where it is missing, or removes the value where `value` is `None`.
    pub(super) fn write_text(
        root: HKEY,
        path: &str,
        name: &str,
        value: Option<&Text>,
    ) -> io::Result<()> {
        let name = wide(name);
        let Some(value) = value else {
            let Some(key) = open(root, path, KEY_SET_VALUE)? else {
                return Ok(());
            };
            // SAFETY: the key is open, and the name ends with a zero.
            return match unsafe { RegDeleteValueW(key.0, name.as_ptr()) } {
                ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
                status => Err(failed(status)),
            };
        };
        let mut key: HKEY = ptr::null_mut();
        let wide_path = wide(path);
        // SAFETY: the path ends with a zero, no class or rights are given, and the call writes one
        // key into `key`.
        let status = unsafe {
            RegCreateKeyExW(
                root,
                wide_path.as_ptr(),
                0,
                ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                ptr::null(),
                &raw mut key,
                ptr::null_mut(),
            )
        };
        if status != ERROR_SUCCESS {
            return Err(failed(status));
        }
        let key = Key(key);
        let data = wide(&value.text);
        let kind = if value.expand { REG_EXPAND_SZ } else { REG_SZ };
        let bytes = u32::try_from(data.len() * 2).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "the value is too long for the registry",
            )
        })?;
        // SAFETY: the data is the text and its closing zero, of `bytes` bytes, and the name ends
        // with a zero.
        let status =
            unsafe { RegSetValueExW(key.0, name.as_ptr(), 0, kind, data.as_ptr().cast(), bytes) };
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(failed(status))
        }
    }

    /// The number value `name` of the key `path` under `root`: `None` where the key or the value
    /// is missing.
    pub(super) fn read_number(root: HKEY, path: &str, name: &str) -> io::Result<Option<u32>> {
        Ok(read_number_of_key(root, path, name)?.flatten())
    }

    /// The number value `name` of the key `path` under `root`: `None` where the key is missing,
    /// and `Some(None)` where the value is.
    pub(super) fn read_number_of_key(
        root: HKEY,
        path: &str,
        name: &str,
    ) -> io::Result<Option<Option<u32>>> {
        let Some(key) = open(root, path, KEY_QUERY_VALUE)? else {
            return Ok(None);
        };
        let name = wide(name);
        let mut number = 0_u32;
        let mut size = u32::try_from(size_of::<u32>()).unwrap_or(4);
        // SAFETY: the key is open, the name ends with a zero, and the call writes at most `size`
        // bytes into the number.
        let status = unsafe {
            RegGetValueW(
                key.0,
                ptr::null(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                ptr::null_mut(),
                (&raw mut number).cast(),
                &raw mut size,
            )
        };
        match status {
            ERROR_SUCCESS => Ok(Some(Some(number))),
            ERROR_FILE_NOT_FOUND => Ok(Some(None)),
            status => Err(failed(status)),
        }
    }

    /// The text with its `%NAME%` expanded, or `None` where the system does not expand it.
    pub(super) fn expand(text: &str) -> Option<String> {
        let source = wide(text);
        let mut room = u32::try_from(source.len() * 2).ok()?;
        loop {
            let mut buffer = vec![0_u16; room as usize];
            // SAFETY: the source ends with a zero, and the call writes at most `room` characters.
            let needed =
                unsafe { ExpandEnvironmentStringsW(source.as_ptr(), buffer.as_mut_ptr(), room) };
            if needed == 0 {
                return None;
            }
            if needed <= room {
                buffer.truncate(needed as usize);
                while buffer.last() == Some(&0) {
                    buffer.pop();
                }
                return String::from_utf16(&buffer).ok();
            }
            room = needed;
        }
    }

    /// Sends the notice of a change of the environment to every window of the session, within the
    /// bound that the system holds for each. A notice that a window does not take is passed over.
    pub(super) fn notice() {
        let what = wide("Environment");
        let mut result = 0_usize;
        let most = u32::try_from(NOTICE_MOST.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: the text ends with a zero and lives until the call returns, and the call writes
        // one number into `result`.
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                NOTICE.0,
                0,
                what.as_ptr() as isize,
                NOTICE.1,
                most,
                &raw mut result,
            );
        }
    }

    /// Removes a key of the tests, which holds no key.
    #[cfg(test)]
    pub(super) fn remove_key(root: HKEY, path: &str) -> io::Result<()> {
        let path = wide(path);
        // SAFETY: the path ends with a zero.
        match unsafe { windows_sys::Win32::System::Registry::RegDeleteKeyW(root, path.as_ptr()) } {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            status => Err(failed(status)),
        }
    }
}

/// A key of a test under [`USER`], `Software\Hive-setup-test-<what>-<process>`, which the test
/// writes in place of the user's environment and which is removed with its values where the test
/// ends or fails. The person's `Path` is never written by a test.
#[cfg(test)]
pub(crate) struct Throwaway(String);

#[cfg(test)]
impl Throwaway {
    /// The key of the test `what`, which is missing until a value is written into it.
    pub(crate) fn new(what: &str) -> Self {
        let key = Self(format!(
            r"Software\Hive-setup-test-{what}-{}",
            std::process::id()
        ));
        let _ = calls::remove_key(USER, &key.0);
        key
    }

    /// The key under [`USER`].
    pub(crate) fn key(&self) -> &str {
        &self.0
    }

    /// Writes the text `text` into the value `name` of the key.
    pub(crate) fn write(&self, name: &str, text: &str) {
        let value = Text {
            text: text.to_owned(),
            expand: false,
        };
        calls::write_text(USER, &self.0, name, Some(&value)).expect("the value is written");
    }
}

#[cfg(test)]
impl Drop for Throwaway {
    fn drop(&mut self) {
        if let Err(error) = calls::remove_key(USER, &self.0) {
            eprintln!("the key of the test {} was not removed: {error}", self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_values_that_the_doctor_reads_read() {
        let _ = user_path(ENVIRONMENT).expect("the user's Path reads, or is missing");
        let _ = long_paths().expect("LongPathsEnabled reads, or is missing");
        assert_ne!(
            expand("%SystemRoot%"),
            "%SystemRoot%",
            "the system expands a variable that every session has"
        );
        assert_eq!(expand("C:\\plain"), "C:\\plain");
        assert_eq!(expand(""), "");
    }

    /// A value of the user is read by its key and its name, one that is missing is none, and so is one of a key
    /// that is missing. One that holds no text is an error and never none.
    #[test]
    fn a_text_of_the_user_is_read_by_its_key_and_its_name() {
        let key = Throwaway::new("text");
        let read = |name: &str| user_text(key.key(), name);
        assert_eq!(read("Settings").expect("no key"), None);
        key.write("Settings", "{}");
        let value = read("Settings").expect("it reads").expect("a value");
        assert_eq!((value.text.as_str(), value.expand), ("{}", false));
        assert_eq!(read("Path").expect("no value"), None);
        // A number of the system stands for a value that holds no text. Every Windows has this one.
        assert!(calls::read_text(MACHINE, FILE_SYSTEM, "LongPathsEnabled").is_err());
    }

    #[test]
    fn a_text_value_reads_back_as_written_with_its_type() {
        let key = Throwaway::new("value");
        for expand in [false, true] {
            let value = Text {
                text: r"%SystemRoot%\one;C:\two;;".to_owned(),
                expand,
            };
            calls::write_text(USER, key.key(), "Value", Some(&value))
                .expect("the value is written");
            assert_eq!(
                calls::read_text(USER, key.key(), "Value").expect("it reads"),
                Some(value)
            );
        }
        calls::write_text(USER, key.key(), "Value", None).expect("the value is removed");
        assert_eq!(
            calls::read_text(USER, key.key(), "Value").expect("it reads"),
            None
        );
        // A key that is there answers `Some` for a value that is missing, and a key that is gone
        // answers `None`.
        let name = key.key().to_owned();
        assert_eq!(
            calls::read_number_of_key(USER, &name, "Value").expect("it reads"),
            Some(None),
            "the key of the test is there until its guard goes"
        );
        drop(key);
        assert_eq!(
            calls::read_number_of_key(USER, &name, "Value").expect("it reads"),
            None,
            "the key of the test is removed"
        );
    }
}
