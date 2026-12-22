//! Generic passwords in the macOS login keychain. Only the signed chat
//! helper reads and writes them. There is no command to return a password.
use super::{Failure, Service, headers};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};

const STORE: &[u8] = b"io.github.brettbergin.drift.chat.api";
const OLD: &[u8] = b"io.github.brettbergin.drift.chat";
const MISSING: i32 = -25300;

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    fn SecKeychainFindGenericPassword(
        chain: *const c_void,
        service_len: u32,
        service: *const u8,
        account_len: u32,
        account: *const u8,
        len: *mut u32,
        data: *mut *mut u8,
        item: *mut *const c_void,
    ) -> i32;
    fn SecKeychainItemFreeContent(attributes: *const c_void, data: *mut u8) -> i32;
    fn SecKeychainAddGenericPassword(
        chain: *const c_void,
        service_len: u32,
        service: *const u8,
        account_len: u32,
        account: *const u8,
        len: u32,
        data: *const u8,
        item: *mut *const c_void,
    ) -> i32;
    fn SecKeychainItemModifyAttributesAndData(
        item: *const c_void,
        attributes: *const c_void,
        len: u32,
        data: *const u8,
    ) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(item: *const c_void);
}

pub(super) fn read(service: Service) -> Result<String, Failure> {
    let account = service.id();
    for name in [STORE, OLD] {
        let mut len = 0;
        let mut data = null_mut();
        // SAFETY: both names are static, length-delimited ASCII. Security owns
        // the output allocation until FreeContent. No item reference is requested.
        let status = unsafe {
            SecKeychainFindGenericPassword(
                null(),
                name.len() as u32,
                name.as_ptr(),
                account.len() as u32,
                account.as_ptr(),
                &mut len,
                &mut data,
                null_mut(),
            )
        };
        if status == MISSING {
            continue;
        }
        if status != 0 || data.is_null() {
            return Err(Failure::Auth);
        }
        // SAFETY: successful lookup returned len readable bytes; copy before freeing.
        let result = unsafe {
            let key = if len <= 4096 {
                std::str::from_utf8(std::slice::from_raw_parts(data, len as usize))
                    .map(str::to_owned)
                    .map_err(|_| Failure::Auth)
            } else {
                Err(Failure::Auth)
            };
            SecKeychainItemFreeContent(null(), data);
            key
        };
        return result;
    }
    Err(Failure::Auth)
}

/// Save a personal key in a separate item from any legacy CLI-authorized key.
///
/// # Errors
/// Invalid input or the system denied storage.
pub fn store(service: Service, key: &str) -> Result<(), Failure> {
    headers(service, key)?;
    let account = service.id();
    let mut item = null();
    // SAFETY: names are static and headers bounded the key to 4096 bytes.
    // On success Find returns a retained item, released after updating.
    let status = unsafe {
        let found = SecKeychainFindGenericPassword(
            null(),
            STORE.len() as u32,
            STORE.as_ptr(),
            account.len() as u32,
            account.as_ptr(),
            null_mut(),
            null_mut(),
            &mut item,
        );
        if found == MISSING {
            SecKeychainAddGenericPassword(
                null(),
                STORE.len() as u32,
                STORE.as_ptr(),
                account.len() as u32,
                account.as_ptr(),
                key.len() as u32,
                key.as_ptr(),
                null_mut(),
            )
        } else if found == 0 && !item.is_null() {
            let status = SecKeychainItemModifyAttributesAndData(
                item,
                null(),
                key.len() as u32,
                key.as_ptr(),
            );
            CFRelease(item);
            status
        } else {
            return Err(Failure::Auth);
        }
    };
    if status == 0 {
        Ok(())
    } else {
        Err(Failure::Auth)
    }
}

#[test]
fn invalid_key_never_reaches_storage() {
    assert_eq!(store(Service::Anthropic, "bad\nheader"), Err(Failure::Auth));
}
