//! A file's name as a language server writes it: a `file://` address,
//! with whatever an address cannot hold written as its bytes in hex.

#[cfg(unix)]
use std::ffi::OsString;
#[cfg(unix)]
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

/// Whether `byte` may stand as itself in the path of an address.
fn stands(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/')
}

/// `path`, which is absolute, as a `file://` address.
#[must_use]
pub fn file_uri(path: &Path) -> String {
    #[cfg(unix)]
    {
        format!("file://{}", encode(path.as_os_str().as_bytes()))
    }
    #[cfg(windows)]
    {
        windows_uri(&path.to_string_lossy())
    }
}

fn encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut uri = String::new();
    for &byte in bytes {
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
    #[cfg(windows)]
    {
        windows_path(uri).map(PathBuf::from)
    }
    #[cfg(unix)]
    {
        local_path(uri).map(|bytes| PathBuf::from(OsString::from_vec(bytes)))
    }
}

#[cfg(unix)]
fn local_path(uri: &str) -> Option<Vec<u8>> {
    let rest = uri.strip_prefix("file://")?;
    // What is before the path names the machine: nothing, or this one.
    let path = if rest.starts_with('/') {
        rest
    } else {
        let rest = rest.strip_prefix("localhost")?;
        rest.starts_with('/').then_some(rest)?
    };
    decode(path)
}

fn decode(path: &str) -> Option<Vec<u8>> {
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
    (!bytes.contains(&0)).then_some(bytes)
}

#[cfg(any(windows, test))]
fn windows_uri(path: &str) -> String {
    let path = path
        .strip_prefix(r"\\?\")
        .unwrap_or(path)
        .replace('\\', "/");
    if let Some(unc) = path
        .strip_prefix("UNC/")
        .or_else(|| path.strip_prefix("//"))
    {
        return format!("file://{}", encode(unc.as_bytes()));
    }
    if path.as_bytes().get(1) == Some(&b':') {
        return format!("file:///{}:{}", &path[..1], encode(&path.as_bytes()[2..]));
    }
    format!("file://{}", encode(path.as_bytes()))
}

#[cfg(any(windows, test))]
fn windows_path(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    let raw = String::from_utf8(decode(rest)?).ok()?;
    let local = raw
        .strip_prefix("localhost/")
        .or_else(|| raw.strip_prefix('/'));
    if let Some(drive) = local {
        let bytes = drive.as_bytes();
        if !bytes.first()?.is_ascii_alphabetic() || bytes.get(1..3)? != b":/" {
            return None;
        }
        return Some(drive.replace('/', "\\"));
    }
    let (host, share) = raw.split_once('/')?;
    if host.is_empty()
        || matches!(host, "." | "..")
        || host.contains(['?', '\\', ':', '@'])
        || share.is_empty()
    {
        return None;
    }
    Some(format!(r"\\{host}\{}", share.replace('/', "\\")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drive_and_unc_urls_preserve_unicode_and_escape_delimiters() {
        for (native, uri) in [
            (r"C:\a b\é#%.rs", "file:///C:/a%20b/%C3%A9%23%25.rs"),
            (r"\\host\share\a b", "file://host/share/a%20b"),
        ] {
            assert_eq!(windows_uri(native), uri);
            assert_eq!(windows_path(uri).as_deref(), Some(native));
            assert_eq!(
                windows_uri(&format!(r"\\?\{}", native.replacen(r"\\", r"UNC\", 1))),
                uri
            );
        }
        assert_eq!(windows_path("file:///d%3A/test").unwrap(), r"d:\test");
        assert!(windows_path("file:///relative").is_none());
        assert!(windows_path("file:///C:/%00").is_none());
    }
}
