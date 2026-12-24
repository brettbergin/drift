//! Windows Credential Manager. Only the assistant helper sees key material.
use super::{Failure, Service, headers};
use std::{ffi::c_void, ptr::null_mut};

#[repr(C)]
struct Credential {
    flags: u32,
    kind: u32,
    target: *mut u16,
    comment: *mut u16,
    written: [u32; 2],
    size: u32,
    blob: *mut u8,
    persist: u32,
    count: u32,
    attributes: *mut c_void,
    alias: *mut u16,
    user: *mut u16,
}
#[link(name = "advapi32")]
unsafe extern "system" {
    fn CredReadW(name: *const u16, kind: u32, flags: u32, result: *mut *mut Credential) -> i32;
    fn CredWriteW(entry: *const Credential, flags: u32) -> i32;
    fn CredFree(data: *mut Credential);
}
fn target(service: Service) -> Vec<u16> {
    format!("io.github.brettbergin.drift.chat/{}", service.id())
        .encode_utf16()
        .chain([0])
        .collect()
}
pub(super) fn read(service: Service) -> Result<String, Failure> {
    let name = target(service);
    let mut entry = null_mut();
    // SAFETY: the read returns one OS allocation, copied before CredFree.
    unsafe {
        if CredReadW(name.as_ptr(), 1, 0, &mut entry) == 0 || entry.is_null() {
            return Err(Failure::Auth);
        }
        let size = (*entry).size as usize;
        let key = if !(*entry).blob.is_null() && (1..=2560).contains(&size) {
            std::str::from_utf8(std::slice::from_raw_parts((*entry).blob, size))
                .ok()
                .map(str::to_owned)
        } else {
            None
        };
        CredFree(entry);
        key.ok_or(Failure::Auth)
    }
}
/// Store a provider's personal key under this Windows account.
/// # Errors
/// Refuse malformed input and unavailable credential storage.
pub fn store(service: Service, key: &str) -> Result<(), Failure> {
    headers(service, key)?;
    if key.len() > 2560 {
        return Err(Failure::Auth);
    }
    let mut name = target(service);
    let mut user: Vec<u16> = service.id().encode_utf16().chain([0]).collect();
    let entry = Credential {
        flags: 0,
        kind: 1,
        target: name.as_mut_ptr(),
        comment: null_mut(),
        written: [0; 2],
        size: key.len() as u32,
        blob: key.as_ptr().cast_mut(),
        persist: 2,
        count: 0,
        attributes: null_mut(),
        alias: null_mut(),
        user: user.as_mut_ptr(),
    };
    // SAFETY: name, user and the counted key bytes outlive this synchronous call.
    if unsafe { CredWriteW(&entry, 0) } == 0 {
        return Err(Failure::Auth);
    }
    Ok(())
}
