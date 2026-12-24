//! The make process starts suspended so no recipe can run before it
//! belongs to the kill-on-close job. This controls lifetime, not access.
use std::{
    ffi::c_void,
    io,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::ChildExt,
    },
    path::{Path, PathBuf},
    process::Child,
};

type Handle = *mut c_void;
#[repr(C)]
#[derive(Default)]
struct Limits {
    process_time: i64,
    job_time: i64,
    flags: u32,
    min_working_set: usize,
    max_working_set: usize,
    active: u32,
    affinity: usize,
    priority: u32,
    scheduling: u32,
}
#[repr(C)]
#[derive(Default)]
struct Extended {
    basic: Limits,
    io: [u64; 6],
    process_memory: usize,
    job_memory: usize,
    peak_process: usize,
    peak_job: usize,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(attrs: Handle, name: *const u16) -> Handle;
    fn SetInformationJobObject(job: Handle, class: u32, info: *const Extended, len: u32) -> i32;
    fn AssignProcessToJobObject(job: Handle, child: Handle) -> i32;
    fn ResumeThread(thread: Handle) -> u32;
}
pub(super) fn assign(child: &Child) -> io::Result<OwnedHandle> {
    // SAFETY: the handle returned on success is ours. All arguments to
    // SetInformationJobObject remain live until it returns. Both borrowed
    // handles are backed by Child for the duration of these calls.
    unsafe {
        let raw = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = OwnedHandle::from_raw_handle(raw);
        let mut limits = Extended::default();
        limits.basic.flags = 0x2000; // JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        if SetInformationJobObject(raw, 9, &limits, size_of::<Extended>() as u32) == 0
            || AssignProcessToJobObject(raw, child.as_raw_handle()) == 0
            || ResumeThread(child.main_thread_handle().as_raw_handle()) == u32::MAX
        {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }
}

// Ignore implicit current-directory lookup, relative PATH entries, and
// any PATH entry in the checkout or verification copy.
pub(super) fn programs(folder: &Path) -> io::Result<(PathBuf, std::ffi::OsString)> {
    let checkout = std::env::current_dir()?.canonicalize()?;
    let copy = folder.canonicalize()?;
    let dirs = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|dir| {
            dir.is_absolute()
                && dir
                    .canonicalize()
                    .is_ok_and(|p| !p.starts_with(&checkout) && !p.starts_with(&copy))
        })
        .collect::<Vec<_>>();
    let exe = dirs
        .iter()
        .flat_map(|dir| ["make.exe", "mingw32-make.exe"].map(|name| dir.join(name)))
        .find(|file| {
            file.is_file()
                && file
                    .canonicalize()
                    .is_ok_and(|p| !p.starts_with(&checkout) && !p.starts_with(&copy))
        })
        .ok_or(io::ErrorKind::NotFound)?;
    Ok((exe, std::env::join_paths(dirs).map_err(io::Error::other)?))
}
