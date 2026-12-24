//! Windows file identity and replacement. Rust's by-handle metadata
//! methods are unstable on the pinned toolchain.
pub mod private;
use std::ffi::c_void;
use std::fs::File;
use std::io;
use std::os::windows::{ffi::OsStrExt, io::AsRawHandle};
use std::path::Path;

#[repr(C)]
#[derive(Default)]
struct ByHandleFileInformation {
    attributes: u32,
    times: [u32; 6],
    volume: u32,
    size: [u32; 2],
    links: u32,
    high: u32,
    low: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetFileInformationByHandle(file: *mut c_void, info: *mut ByHandleFileInformation) -> i32;
    fn ReplaceFileW(
        target: *const u16,
        source: *const u16,
        backup: *const u16,
        flags: u32,
        exclude: *const c_void,
        reserved: *const c_void,
    ) -> i32;
}

/// Volume serial number, file index and link count for the opened file.
/// # Errors
/// Returns the operating system error for an unreadable file.
pub fn identity(path: &Path) -> io::Result<(u64, u64, u32)> {
    let file = File::open(path)?;
    let mut info = ByHandleFileInformation::default();
    // SAFETY: the open handle and writable BY_HANDLE_FILE_INFORMATION
    // both outlive this synchronous call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((
        u64::from(info.volume),
        u64::from(info.high) << 32 | u64::from(info.low),
        info.links,
    ))
}

/// Preserve the original ACL, encryption, and alternate data streams.
/// # Errors
/// Returns the operating system error if replacement fails.
pub fn replace(target: &Path, temporary: &Path) -> io::Result<()> {
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    let (dest, source) = (wide(target), wide(temporary));
    let null = std::ptr::null();
    // SAFETY: paths have already been opened through std::fs (no embedded NUL)
    // and both terminated buffers live until the function returns.
    if unsafe {
        ReplaceFileW(
            dest.as_ptr(),
            source.as_ptr(),
            std::ptr::null(),
            0,
            null,
            null,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Reject Win32 alternate streams, DOS names, short-name aliases and
/// normalizing suffixes in paths used for agent or checkout materialization.
#[must_use]
pub fn safe_relative(path: &str) -> bool {
    path.split('/').all(|part| {
        let stem = part
            .split('.')
            .next()
            .unwrap_or("")
            .trim_end()
            .to_ascii_uppercase();
        !part.is_empty()
            && !part.ends_with([' ', '.'])
            && !part.contains(['\\', ':', '~', '<', '>', '"', '|', '?', '*'])
            && !part.chars().any(char::is_control)
            && !matches!(
                stem.as_str(),
                "CON" | "CONIN$" | "CONOUT$" | "AUX" | "PRN" | "NUL" | "CLOCK$"
            )
            && !["COM", "LPT"].iter().any(|prefix| {
                stem.strip_prefix(prefix)
                    .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
            })
    })
}

/// The only conversion accepted for a clean autocrlf checkout is a
/// uniform one. Reject mixed endings and isolated carriage returns.
#[must_use]
pub fn checkout_text(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains("\r\n") {
        let lf = text.replace("\r\n", "\n");
        if !lf.contains('\r') && lf.replace('\n', "\r\n") == text {
            return std::borrow::Cow::Owned(lf);
        }
    }
    std::borrow::Cow::Borrowed(text)
}
