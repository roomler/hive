//! Windows: the proxy of the user's Internet settings, as the system gives it to a program that
//! asks for the settings of a browser (`WinHttpGetIEProxyConfigForCurrentUser`). The settings name
//! a proxy in three ways, and the call gives each: a server with its exceptions, the address of a
//! script that names the proxy of each request, and whether the system looks for such a script by
//! itself. No script is fetched, and nothing is looked for on the network.
//!
//! The call needs the feature `Win32_Networking_WinHttp` of `windows-sys`, on the line of this
//! crate. The unsafe code is allowed by name in the inner module `calls` alone.

use std::io;

use super::machine::SystemProxy;

/// The proxy of the user's Internet settings, or `None` where the system has no settings of the
/// user.
pub fn proxy() -> io::Result<Option<SystemProxy>> {
    calls::proxy()
}

/// The calls of the system.
#[allow(
    unsafe_code,
    reason = "the call of Windows that gives the proxy of the user's Internet settings, and the one that frees its texts, which the standard library does not give"
)]
mod calls {
    use std::io;
    use std::slice;

    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, GlobalFree};
    use windows_sys::Win32::Networking::WinHttp::{
        WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WinHttpGetIEProxyConfigForCurrentUser,
    };
    use windows_sys::core::PWSTR;

    use crate::doctor::machine::SystemProxy;

    /// Takes a text that the call gave, and frees it: `None` where it gave none, or an empty one.
    fn taken(text: PWSTR) -> Option<String> {
        if text.is_null() {
            return None;
        }
        // SAFETY: the call gave a text that ends with a zero, which nothing else reads or frees:
        // its units are read up to the zero, and the text is freed once, after the last read.
        let read = unsafe {
            let mut length = 0;
            while *text.add(length) != 0 {
                length += 1;
            }
            let read = String::from_utf16_lossy(slice::from_raw_parts(text, length));
            GlobalFree(text.cast());
            read
        };
        let read = read.trim();
        (!read.is_empty()).then(|| read.to_owned())
    }

    /// The settings of the user.
    pub(super) fn proxy() -> io::Result<Option<SystemProxy>> {
        let mut config = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
        // SAFETY: the call writes one number and three texts into `config`, each of the texts null
        // or this process's to free.
        if unsafe { WinHttpGetIEProxyConfigForCurrentUser(&raw mut config) } == 0 {
            let error = io::Error::last_os_error();
            return if error.raw_os_error() == i32::try_from(ERROR_FILE_NOT_FOUND).ok() {
                Ok(None)
            } else {
                Err(error)
            };
        }
        Ok(Some(SystemProxy {
            detects: config.fAutoDetect != 0,
            script: taken(config.lpszAutoConfigUrl),
            server: taken(config.lpszProxy),
            exceptions: taken(config.lpszProxyBypass).unwrap_or_default(),
        }))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_internet_settings_of_the_user_read() {
        let _ = super::proxy().expect("the Internet settings read, or are missing");
    }
}
