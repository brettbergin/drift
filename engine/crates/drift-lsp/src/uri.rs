//! A file's name as a language server writes it: a `file://` address,
//! with whatever an address cannot hold written as its bytes in hex.

use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

/// Whether `byte` may stand as itself in the path of an address.
fn stands(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/')
}

/// `path`, which is absolute, as a `file://` address.
#[must_use]
pub fn file_uri(path: &Path) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if stands(byte) {
            uri.push(char::from(byte));
        } else {
            uri.push('%');
            uri.push(char::from(HEX[usize::from(byte >> 4)]));
            uri.push(char::from(HEX[usize::from(byte & 15)]));
        }
    }
    uri
}

/// The path a `file://` address names on this machine. None for any
/// other kind of address, for a file on another machine, and for one
/// that is not written properly.
#[must_use]
pub fn uri_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    // What is before the path names the machine: nothing, or this one.
    let path = if rest.starts_with('/') {
        rest
    } else {
        let rest = rest.strip_prefix("localhost")?;
        rest.starts_with('/').then_some(rest)?
    };
    let mut bytes = Vec::with_capacity(path.len());
    let mut escaped = path.bytes();
    while let Some(byte) = escaped.next() {
        if byte == b'%' {
            let high = char::from(escaped.next()?).to_digit(16)?;
            let low = char::from(escaped.next()?).to_digit(16)?;
            bytes.push(u8::try_from(high * 16 + low).ok()?);
        } else {
            bytes.push(byte);
        }
    }
    Some(PathBuf::from(OsString::from_vec(bytes)))
}
