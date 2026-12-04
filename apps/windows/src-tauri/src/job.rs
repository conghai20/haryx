//! A Windows job object that holds one run's process tree (`haryx.exe` or `cmd.exe`, and the
//! `claude.exe` it starts). It is set to kill everything in it when its last handle closes, so the
//! whole tree ends when the run is cancelled or dropped, and when HaryX itself exits or crashes.
//!
//! Killing the run's direct child alone leaves its own children running: Windows has no process
//! groups to signal. Elsewhere this is a no-op; the pty's own hang-up ends the tree there.

#[cfg(windows)]
mod imp {
    use std::io;
    use std::mem::{size_of, zeroed};

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
    };

    /// Owns the job handle. Dropping it kills every process still in the job.
    pub struct Job(HANDLE);

    // SAFETY: a job handle is a kernel handle, usable from any thread; `Job` only closes it once.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        /// A new kill-on-close job holding process `pid`. Processes it starts from now on join it.
        pub fn holding(pid: u32) -> io::Result<Job> {
            // SAFETY: null attributes and name create an unnamed job with default security.
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = Job(handle); // closes the handle on every early return below

            // SAFETY: an all-zero JOBOBJECT_EXTENDED_LIMIT_INFORMATION is valid (no limits).
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: `limits` lives across the call and its size is passed with it.
            let set = unsafe {
                SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if set == 0 {
                return Err(io::Error::last_os_error());
            }

            // SAFETY: plain call; a null result is checked.
            let process = unsafe { OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid) };
            if process.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: both handles are open; `process` is closed right after.
            let assigned = unsafe { AssignProcessToJobObject(job.0, process) };
            let error = io::Error::last_os_error();
            // SAFETY: `process` came from OpenProcess above and is closed once.
            unsafe { CloseHandle(process) };
            if assigned == 0 {
                return Err(error);
            }
            Ok(job)
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle came from CreateJobObjectW and is closed only here.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(not(windows))]
mod imp {
    /// Nothing to hold outside Windows.
    pub struct Job;

    impl Job {
        pub fn holding(_pid: u32) -> std::io::Result<Job> {
            Ok(Job)
        }
    }
}

pub use imp::Job;
