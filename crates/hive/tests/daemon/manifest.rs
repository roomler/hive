//! The application manifest of the program on Windows, read out of the built `hive.exe` as Windows
//! reads it: the resource that the linker embeds from the text of `crates/hive/build.rs`.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt as _;
use std::path::Path;

use super::commands::hive;

/// The manifest of the program `program`, or the error of the call that did not find it.
#[allow(
    unsafe_code,
    reason = "the calls of Windows that read a resource of a program, which the standard library does not give"
)]
fn manifest_of(program: &Path) -> io::Result<String> {
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{
        FindResourceW, LOAD_LIBRARY_AS_DATAFILE, LoadLibraryExW, LoadResource, LockResource,
        SizeofResource,
    };

    /// The type of a manifest among the resources of a program, `RT_MANIFEST`.
    const RT_MANIFEST: usize = 24;
    /// The name of the manifest that Windows reads as it makes a process,
    /// `CREATEPROCESS_MANIFEST_RESOURCE_ID`.
    const OF_THE_PROCESS: usize = 1;

    let file: Vec<u16> = OsStr::new(program).encode_wide().chain(Some(0)).collect();
    // SAFETY: the path is ended by a zero and lives through the call, which maps the file as data
    // and runs nothing of it.
    let module = unsafe {
        LoadLibraryExW(
            file.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_AS_DATAFILE,
        )
    };
    if module.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the module is loaded until the call below that frees it; a name and a type that are
    // small numbers are given in the place of the address of a text, as the call takes them.
    let found = unsafe {
        FindResourceW(
            module,
            std::ptr::without_provenance(OF_THE_PROCESS),
            std::ptr::without_provenance(RT_MANIFEST),
        )
    };
    let read = if found.is_null() {
        Err(io::Error::last_os_error())
    } else {
        // SAFETY: the resource was found in the module, whose bytes stay mapped until it is freed,
        // which is after they are copied into the text.
        let bytes = unsafe {
            let size = SizeofResource(module, found);
            let start = LockResource(LoadResource(module, found)).cast::<u8>();
            assert!(!start.is_null(), "the manifest is found and does not load");
            std::slice::from_raw_parts(start, usize::try_from(size).expect("a size of 32 bits"))
        };
        Ok(String::from_utf8_lossy(bytes).into_owned())
    };
    // SAFETY: the module was loaded above, and nothing of it is used after.
    unsafe { FreeLibrary(module) };
    read
}

/// The names of the elements of a manifest, without the prefix of a namespace, which the linker
/// may give them.
fn elements(manifest: &str) -> BTreeSet<&str> {
    manifest
        .split('<')
        .skip(1)
        .filter(|tag| !tag.starts_with(['/', '?', '!']))
        .filter_map(|tag| tag.split([' ', '>', '/', '\r', '\n', '\t']).next())
        .map(|name| name.rsplit(':').next().unwrap_or(name))
        .collect()
}

/// The value of the element `name` of a manifest.
fn value<'a>(manifest: &'a str, name: &str) -> Option<&'a str> {
    manifest
        .split_once(name)
        .and_then(|(_, rest)| rest.split_once('>'))
        .and_then(|(_, rest)| rest.split_once('<'))
        .map(|(value, _)| value.trim())
}

/// The program asks Windows for no console where it is started without one, so the start at logon
/// opens no window, and for the heap that gives back what the program let go, so that a daemon does
/// not keep for weeks what its start took. Its manifest says nothing else: it asks for no elevation,
/// and names no code page, no long paths, no awareness of the resolution and no version of Windows.
#[test]
fn the_program_asks_for_no_console_and_the_segment_heap_and_for_nothing_else() {
    let manifest = manifest_of(hive()).unwrap_or_else(|why| {
        panic!("hive.exe holds no manifest: {why}: look at crates/hive/build.rs")
    });
    let policy = value(&manifest, "consoleAllocationPolicy");
    assert_eq!(policy, Some("detached"), "{manifest}");
    let heap = value(&manifest, "heapType");
    assert_eq!(heap, Some("SegmentHeap"), "{manifest}");
    for year in ["2024", "2020"] {
        let read_in = format!("http://schemas.microsoft.com/SMI/{year}/WindowsSettings");
        assert!(
            manifest.contains(&read_in),
            "each setting is read in its own namespace alone, {read_in}: {manifest}"
        );
    }
    assert!(
        manifest.contains(r#"level="asInvoker""#) && manifest.contains(r#"uiAccess="false""#),
        "the program asks for no elevation: {manifest}"
    );
    assert_eq!(
        elements(&manifest),
        BTreeSet::from([
            "application",
            "assembly",
            "consoleAllocationPolicy",
            "heapType",
            "requestedExecutionLevel",
            "requestedPrivileges",
            "security",
            "trustInfo",
            "windowsSettings",
        ]),
        "{manifest}"
    );
}
