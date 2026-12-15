//! The job object of `hive-pty` on Windows, which holds the program and every process that it
//! starts (the module doc of `pty`).
//!
//! `hive-pty` puts itself into the job before it starts the program, so that each process that the
//! program starts is in the job from its first instruction, and none starts before the job knows
//! it, as one would where the program were put into the job after its start. The job ends every
//! process in it when its last handle closes, which is the handle of `hive-pty`: where `hive-pty`
//! is ended, the system ends the rest. That close would end `hive-pty` too, with the code 0, as it
//! ends by itself, so it takes the limit back once the job holds it alone ([`Job::release`]).

#![allow(
    unsafe_code,
    reason = "the calls of Windows that make a job object, put this process into it, list its processes and end them, which the standard library does not give"
)]

use std::io::{self, Write as _};
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::ptr;

use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicProcessIdList,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    TerminateProcess,
};

use crate::runner::process::{Deadline, TICK, until};

/// The most processes of the job that one look lists.
const LISTED: usize = 1024;

/// The list of the processes of a job, as `JobObjectBasicProcessIdList` writes it.
#[repr(C)]
struct List {
    _assigned: u32,
    listed: u32,
    ids: [usize; LISTED],
}

/// A job that holds `hive-pty` and every process that it starts after.
pub(super) struct Job(OwnedHandle);

impl Job {
    /// Makes a job that ends every process in it when its last handle closes, and puts this
    /// process into it.
    pub(super) fn hold() -> io::Result<Self> {
        // SAFETY: the job has no attributes and no name; the call gives a new handle or null.
        let made = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if made.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the handle is new, and this value owns it alone and closes it once.
        let job = Self(unsafe { OwnedHandle::from_raw_handle(made) });
        job.limit(JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE)?;
        // SAFETY: the job is open, and the handle of this process is the pseudo handle that
        // needs no closing.
        if unsafe { AssignProcessToJobObject(job.raw(), GetCurrentProcess()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }

    /// The handle of the job, for a call.
    fn raw(&self) -> HANDLE {
        self.0.as_raw_handle()
    }

    /// Sets the limits of the job to the flags given, and to no other.
    fn limit(&self, flags: u32) -> io::Result<()> {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = flags;
        // SAFETY: the information is of the class that the call names, of its size, and lives
        // through the call.
        let set = unsafe {
            SetInformationJobObject(
                self.raw(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_u32::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>(),
            )
        };
        if set == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Lets go of the job as `hive-pty` ends with `code`, and gives the code. The close of the
    /// job, as this process ends, would end every process in it with the code 0, this one too,
    /// so where the job holds this process alone, the job takes back that limit, and the code
    /// stays. Where another process of the job still runs, the job is ended at once with the
    /// code, this process with it.
    pub(super) fn release(self, code: i32) -> i32 {
        let own = std::process::id();
        let alone = self
            .members()
            .is_ok_and(|ids| ids.iter().all(|id| *id == own));
        if alone && self.limit(0).is_ok() {
            return code;
        }
        let _ = io::stdout().flush();
        let _ = io::stderr().flush();
        // SAFETY: the job is open. The call ends every process of the job, this one among them,
        // and returns only where it fails, when the close of the job ends them as this process
        // ends.
        unsafe { TerminateJobObject(self.raw(), code.cast_unsigned()) };
        code
    }

    /// The ids of the processes of the job that run, the first [`LISTED`] of them.
    fn members(&self) -> io::Result<Vec<u32>> {
        let mut list = Box::new(List {
            _assigned: 0,
            listed: 0,
            ids: [0; LISTED],
        });
        // SAFETY: the list is of the form of the class that the call names, of its size, and
        // lives through the call.
        let read = unsafe {
            QueryInformationJobObject(
                self.raw(),
                JobObjectBasicProcessIdList,
                (&raw mut *list).cast(),
                size_of_u32::<List>(),
                ptr::null_mut(),
            )
        };
        let error = io::Error::last_os_error();
        // A job of more processes than the list holds fills it, and says so.
        if read == 0 && error.raw_os_error() != i32::try_from(ERROR_MORE_DATA).ok() {
            return Err(error);
        }
        let listed = usize::try_from(list.listed).map_or(LISTED, |count| count.min(LISTED));
        Ok(list.ids[..listed]
            .iter()
            .filter_map(|id| u32::try_from(*id).ok())
            .collect())
    }

    /// Ends every process of the job but this one, again at each look, so that one that started
    /// in the meantime is ended too, and waits until `by` for the job to hold this one alone.
    pub(super) fn end_the_rest(&self, by: Deadline) -> io::Result<()> {
        let own = std::process::id();
        let looked = until(by.left(), TICK, || match self.members() {
            Err(error) => Some(Err(error)),
            Ok(ids) => {
                let rest: Vec<u32> = ids.into_iter().filter(|id| *id != own).collect();
                if rest.is_empty() {
                    return Some(Ok(()));
                }
                for id in rest {
                    self.end(id);
                }
                None
            }
        });
        looked.unwrap_or_else(|| {
            Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "a process of the job still ran at the end of the bound of its end",
            ))
        })
    }

    /// Ends the process of an id that the job listed, where it is still one of the job: an id
    /// that the system gave to another process once the listed one was gone is left alone. A
    /// process that is gone already, or ends, is nothing to end.
    fn end(&self, id: u32) {
        // SAFETY: the call opens the process of the id for its end and for the question of its
        // job alone, and gives null where it cannot.
        let opened =
            unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, 0, id) };
        if opened.is_null() {
            return;
        }
        // SAFETY: the handle is new, and this value owns it alone and closes it once.
        let process = unsafe { OwnedHandle::from_raw_handle(opened) };
        let mut inside = 0;
        // SAFETY: both handles are open, and the answer lives through the call.
        let asked = unsafe { IsProcessInJob(process.as_raw_handle(), self.raw(), &raw mut inside) };
        if asked != 0 && inside != 0 {
            // SAFETY: the handle is open, with the right to end the process. The exit code is
            // that of a program that `hive-pty` ended.
            unsafe { TerminateProcess(process.as_raw_handle(), super::ENDED.cast_unsigned()) };
        }
    }
}

/// The size of a type as the calls of Windows take it.
fn size_of_u32<T>() -> u32 {
    u32::try_from(size_of::<T>()).unwrap_or(u32::MAX)
}
