//! What the Task Scheduler says of a task, read through its own interface (`ITaskService`).
//!
//! `schtasks.exe` does not say who may change a task: it gives back the descriptor that the task
//! was written with, which is not the one that holds where the task was written over another. The
//! file of a task has the same rights, and a user without elevation is refused to read them there.
//! The interface gives the rights that hold, the XML in Unicode, where `schtasks.exe` writes in the
//! code page of the console, and tells a task that is not there from one that this user may not
//! read.
//!
//! Everything here reads. The calls run on a thread of their own, since each thread joins the
//! runtime of COM in one way, and that of the caller is the caller's.

#![allow(
    unsafe_code,
    reason = "the interface of the Task Scheduler is one of COM, which is called through its table of functions"
)]

use std::ffi::c_void;
use std::io;
use std::ptr;

use windows_sys::Win32::Foundation::{LocalFree, SysAllocStringLen, SysFreeString, SysStringLen};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW,
    ConvertStringSecurityDescriptorToSecurityDescriptorW, ConvertStringSidToSidW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, LookupAccountSidW};
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows_sys::core::{BSTR, GUID, HRESULT};

use super::{Found, Task};

/// The class of the Task Scheduler, `CLSID_TaskScheduler` of `taskschd.h`.
const SCHEDULER: GUID = GUID::from_u128(0x0f87369f_a4e5_4cfc_bd3e_73e6154572dd);

/// `IID_ITaskService` of `taskschd.h`.
const SERVICE: GUID = GUID::from_u128(0x2faba4c7_4da9_4013_9697_20cc3fd40f85);

/// The place of `IUnknown::Release` in the table of every interface.
const RELEASE: usize = 2;

/// The places in the tables of `taskschd.h`, after the seven functions of `IDispatch`.
const SERVICE_GET_FOLDER: usize = 7;
const SERVICE_CONNECT: usize = 10;
const FOLDER_GET_TASK: usize = 13;
const TASK_GET_XML: usize = 20;
const TASK_GET_SECURITY_DESCRIPTOR: usize = 21;

/// An argument of the type `VARIANT` that holds nothing, `VT_EMPTY`, in the layout of `oaidl.h`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Nothing {
    kind: u16,
    reserved: [u16; 3],
    value: [*const c_void; 2],
}

const NOTHING: Nothing = Nothing {
    kind: 0,
    reserved: [0; 3],
    value: [ptr::null(); 2],
};

type Connect =
    unsafe extern "system" fn(*mut c_void, Nothing, Nothing, Nothing, Nothing) -> HRESULT;
type GetByPath = unsafe extern "system" fn(*mut c_void, BSTR, *mut *mut c_void) -> HRESULT;
type GetText = unsafe extern "system" fn(*mut c_void, *mut BSTR) -> HRESULT;
type GetRights = unsafe extern "system" fn(*mut c_void, i32, *mut BSTR) -> HRESULT;
type Release = unsafe extern "system" fn(*mut c_void) -> u32;

/// What the task `name` of the root folder is.
pub fn read(name: &str) -> io::Result<Found> {
    let name = name.to_owned();
    std::thread::Builder::new()
        .name("tasks".to_owned())
        .spawn(move || {
            let _joined = Joined::now()?;
            read_here(&name)
        })?
        .join()
        .unwrap_or_else(|_| Err(io::Error::other("the read of the task panicked")))
        .map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("the Task Scheduler did not answer: {error}"),
            )
        })
}

/// [`read`], on a thread that joined the runtime of COM.
fn read_here(name: &str) -> io::Result<Found> {
    let mut service = ptr::null_mut();
    // SAFETY: the two names are whole, and the call writes a reference that `Object` releases.
    done(unsafe {
        CoCreateInstance(
            &SCHEDULER,
            ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &SERVICE,
            &raw mut service,
        )
    })?;
    let service = Object::given(service)?;
    // SAFETY: the object is an `ITaskService`, whose table has `Connect` at this place, with this
    // type. The four arguments that hold nothing name this computer and the user of this process.
    done(unsafe {
        let connect: Connect = std::mem::transmute(service.function(SERVICE_CONNECT));
        connect(service.0, NOTHING, NOTHING, NOTHING, NOTHING)
    })?;
    let root = service.by_path(SERVICE_GET_FOLDER, "\\")?;
    let task = match root.by_path(FOLDER_GET_TASK, name) {
        Ok(task) => task,
        Err(refused) => return none(refused),
    };
    let mut xml = Text(ptr::null());
    // SAFETY: the object is an `IRegisteredTask`, whose table has `get_Xml` at this place, with this
    // type. The call writes a text that `Text` frees.
    done(unsafe {
        let get: GetText = std::mem::transmute(task.function(TASK_GET_XML));
        get(task.0, &raw mut xml.0)
    })?;
    let mut rights = Text(ptr::null());
    // SAFETY: as above, for `GetSecurityDescriptor`, which takes which parts are asked.
    let read = done(unsafe {
        let get: GetRights = std::mem::transmute(task.function(TASK_GET_SECURITY_DESCRIPTOR));
        get(
            task.0,
            DACL_SECURITY_INFORMATION.cast_signed(),
            &raw mut rights.0,
        )
    });
    Ok(Found::Task(Task {
        xml: xml.read()?,
        rights: read.and_then(|()| rights.read()).ok(),
    }))
}

/// What stands where the Task Scheduler gives no task and says `refused`: no task, or one that this
/// user may not read. Any other error is one of the Task Scheduler.
fn none(refused: io::Error) -> io::Result<Found> {
    match refused.kind() {
        io::ErrorKind::NotFound => Ok(Found::No),
        io::ErrorKind::PermissionDenied => Ok(Found::Closed),
        _ => Err(refused),
    }
}

/// The rights in the text `descriptor`, a security descriptor in the words of Windows, as Windows
/// writes them itself: with its own short names of the users that every computer knows.
pub fn as_windows_writes(descriptor: &str) -> io::Result<String> {
    let text = wide(descriptor);
    let mut read = ptr::null_mut();
    // SAFETY: the text ends with a zero, and the call allocates the descriptor, which `Local` frees.
    let made = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text.as_ptr(),
            SDDL_REVISION_1,
            &raw mut read,
            ptr::null_mut(),
        )
    };
    if made == 0 {
        return Err(io::Error::last_os_error());
    }
    let read = Local(read);
    let mut written = ptr::null_mut();
    // SAFETY: the descriptor is whole, and the call allocates the text, which `Local` frees.
    let made = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            read.0,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &raw mut written,
            ptr::null_mut(),
        )
    };
    if made == 0 {
        return Err(io::Error::last_os_error());
    }
    let written = Local(written.cast());
    // SAFETY: the call wrote a text that ends with a zero, which lives until `written` drops.
    let units = unsafe {
        let start = written.0.cast::<u16>();
        let length = (0..).take_while(|at| *start.add(*at) != 0).count();
        std::slice::from_raw_parts(start, length)
    };
    String::from_utf16(units).map_err(io::Error::other)
}

/// The name of the user of the SID `sid`, as `DOMAIN\name`, where Windows knows one.
pub fn name_of(sid: &str) -> Option<String> {
    let text = wide(sid);
    let mut read = ptr::null_mut();
    // SAFETY: the text ends with a zero, and the call allocates the SID, which `Local` frees.
    if unsafe { ConvertStringSidToSidW(text.as_ptr(), &raw mut read) } == 0 {
        return None;
    }
    let read = Local(read);
    let (mut name, mut domain) = ([0_u16; 257], [0_u16; 257]);
    let (mut names, mut domains) = (257_u32, 257_u32);
    let mut kind = 0;
    // SAFETY: the SID is whole, and the two buffers hold as many letters as the calls are told.
    let found = unsafe {
        LookupAccountSidW(
            ptr::null(),
            read.0,
            name.as_mut_ptr(),
            &raw mut names,
            domain.as_mut_ptr(),
            &raw mut domains,
            &raw mut kind,
        )
    };
    if found == 0 {
        return None;
    }
    let name = String::from_utf16(name.get(..names as usize)?).ok()?;
    let domain = String::from_utf16(domain.get(..domains as usize)?).ok()?;
    Some(format!("{domain}\\{name}"))
}

/// A text as Windows takes it, ending with a zero.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The error of a call of COM, where it failed: one of Windows by its own number, so that it has the
/// kind and the words of it.
fn done(result: HRESULT) -> io::Result<()> {
    /// The upper half of a result that holds an error of Windows.
    const OF_WINDOWS: i32 = 0x8007_0000_u32.cast_signed();
    if result >= 0 {
        return Ok(());
    }
    let own = result & 0xffff;
    Err(io::Error::from_raw_os_error(
        if result & !0xffff == OF_WINDOWS {
            own
        } else {
            result
        },
    ))
}

/// That this thread joined the runtime of COM, which its drop leaves.
struct Joined;

impl Joined {
    fn now() -> io::Result<Self> {
        // SAFETY: the thread is one of its own, and the drop leaves the runtime once.
        done(unsafe { CoInitializeEx(ptr::null(), COINIT_MULTITHREADED.cast_unsigned()) })?;
        Ok(Self)
    }
}

impl Drop for Joined {
    fn drop(&mut self) {
        // SAFETY: `now` joined it on this thread, and every object of the thread is gone by then.
        unsafe { CoUninitialize() };
    }
}

/// A reference to an object of COM, never null, which its drop releases.
struct Object(*mut c_void);

impl Object {
    /// The object at `given`, which a call that was done wrote.
    fn given(given: *mut c_void) -> io::Result<Self> {
        if given.is_null() {
            return Err(io::Error::other("a call that was done gave nothing"));
        }
        Ok(Self(given))
    }

    /// The function at the place `at` of its table.
    ///
    /// # Safety
    ///
    /// The table of the object holds more than `at` functions.
    unsafe fn function(&self, at: usize) -> *const c_void {
        // SAFETY: an object begins with the address of its table.
        unsafe { *(*self.0.cast::<*const *const c_void>()).add(at) }
    }

    /// The object at `path` that the function at the place `at` gives, `GetFolder` or `GetTask`.
    fn by_path(&self, at: usize, path: &str) -> io::Result<Self> {
        let units: Vec<u16> = path.encode_utf16().collect();
        let length = u32::try_from(units.len()).map_err(io::Error::other)?;
        // SAFETY: the call copies as many letters as it is told, and `Text` frees the copy.
        let path = Text(unsafe { SysAllocStringLen(units.as_ptr(), length) });
        if path.0.is_null() {
            return Err(io::Error::from(io::ErrorKind::OutOfMemory));
        }
        let mut given = ptr::null_mut();
        // SAFETY: the two functions have this type at the places that this module names, and write a
        // reference that `Object` releases.
        done(unsafe {
            let get: GetByPath = std::mem::transmute(self.function(at));
            get(self.0, path.0, &raw mut given)
        })?;
        Self::given(given)
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: every object has `Release` at this place, and this reference is released once.
        unsafe {
            let release: Release = std::mem::transmute(self.function(RELEASE));
            release(self.0);
        }
    }
}

/// A text of COM, which its drop frees.
struct Text(BSTR);

impl Text {
    fn read(&self) -> io::Result<String> {
        if self.0.is_null() {
            return Ok(String::new());
        }
        // SAFETY: the text is whole, and holds as many letters as the call says.
        let units = unsafe { std::slice::from_raw_parts(self.0, SysStringLen(self.0) as usize) };
        String::from_utf16(units).map_err(io::Error::other)
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        // SAFETY: the text is one of COM or null, and is freed once.
        unsafe { SysFreeString(self.0) };
    }
}

/// What a call of Windows allocated with `LocalAlloc`, freed when it is dropped.
struct Local(*mut c_void);

impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: the pointer is one that such a call wrote, or null, and nothing else frees it.
        unsafe { LocalFree(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tasks that Windows itself has, of which a user may read one or more.
    const OF_WINDOWS: [&str; 4] = [
        r"Microsoft\Windows\Defrag\ScheduledDefrag",
        r"Microsoft\Windows\Time Synchronization\SynchronizeTime",
        r"Microsoft\Windows\WindowsUpdate\Scheduled Start",
        r"Microsoft\Windows\DiskCleanup\SilentCleanup",
    ];

    /// A task is read with its XML and the rights that hold for it. The test reads tasks of Windows,
    /// and registers none.
    #[test]
    fn a_task_that_stands_is_read_with_its_rights() {
        let mut found = 0;
        for name in OF_WINDOWS {
            let Found::Task(task) = read(name).expect("the Task Scheduler answers") else {
                continue;
            };
            found += 1;
            assert!(
                task.xml.contains("<Task ") && task.xml.trim_end().ends_with("</Task>"),
                "{name}: {}",
                task.xml
            );
            let rights = task.rights.expect("its rights read");
            assert!(
                rights.starts_with("D:") && rights.contains("(A;"),
                "{name}: {rights}"
            );
        }
        assert!(found > 0, "this Windows has none of {OF_WINDOWS:?}");
    }

    #[test]
    fn a_task_that_is_not_there_is_none() {
        assert_eq!(
            read("hive-test-a-task-of-nobody").expect("the Task Scheduler answers"),
            Found::No
        );
    }

    /// The Task Scheduler tells a task that is not there from one that this user may not read, by the
    /// results of its interface, as it gave them on Windows 11.
    #[test]
    fn a_task_that_this_user_may_not_read_is_closed_and_not_none() {
        let of = |result: u32| done(result.cast_signed()).map_or_else(none, |()| Ok(Found::No));
        assert_eq!(of(0x8007_0002).expect("it answered"), Found::No);
        assert_eq!(of(0x8007_0003).expect("it answered"), Found::No);
        assert_eq!(of(0x8007_0005).expect("it answered"), Found::Closed);
        // The service does not run, and a failure that is none of Windows.
        for result in [0x8007_0422, 0x8000_4005] {
            assert!(of(result).is_err(), "{result:x}");
        }
        assert!(Object::given(ptr::null_mut()).is_err());
    }

    /// Windows writes the users that every computer knows by short names, so the rights of a task
    /// are held against those that Hive gives as Windows writes them.
    #[test]
    fn the_rights_that_hive_gives_are_written_as_windows_writes_them() {
        let user = crate::daemon::home::user_sid().expect("the user of this process");
        let written = as_windows_writes(&super::super::descriptor(&user)).expect("they read");
        assert!(
            written.contains("(A;;FA;;;SY)") && !written.contains(";;;S-1-5-32-"),
            "{written}"
        );
        assert_eq!(written.matches("(A;;FA;;;").count(), 3, "{written}");
        assert!(as_windows_writes("no rights").is_err());
    }

    #[test]
    fn the_user_of_this_process_has_a_name() {
        let user = crate::daemon::home::user_sid().expect("the user of this process");
        let name = name_of(&user).expect("Windows knows its name");
        assert!(
            name.split_once('\\')
                .is_some_and(|(_, name)| !name.is_empty())
        );
        assert_eq!(name_of("S-1-5-21-1-2-3-1001"), None);
    }
}
