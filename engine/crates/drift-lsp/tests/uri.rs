//! A file's name as a language server writes it: a `file://` address.

use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;

use drift_lsp::uri::{file_uri, uri_path};

#[test]
fn a_path_is_a_file_address() {
    assert_eq!(file_uri(Path::new("/p/src/app.py")), "file:///p/src/app.py");
}

#[test]
fn what_an_address_cannot_hold_is_written_as_its_bytes() {
    assert_eq!(
        file_uri(Path::new("/p/my notes/caf\u{e9} #1?.md")),
        "file:///p/my%20notes/caf%C3%A9%20%231%3F.md"
    );
    assert_eq!(file_uri(Path::new("/p/100%.txt")), "file:///p/100%25.txt");
}

// `uri.rs` holds the same for a Windows path.
#[cfg(unix)]
#[test]
fn an_address_is_read_back_as_its_path() {
    for path in [
        "/p/src/app.py",
        "/p/my notes/caf\u{e9} #1?.md",
        "/p/100%.txt",
        "/p/a+b&c=d.rs",
    ] {
        assert_eq!(
            uri_path(&file_uri(Path::new(path))),
            Some(PathBuf::from(path)),
            "{path}"
        );
    }
}

// `uri.rs` holds the same for a Windows path.
#[cfg(unix)]
#[test]
fn an_address_written_by_someone_else_is_read_too() {
    // Some servers escape more than they need to, and some name the
    // machine.
    assert_eq!(
        uri_path("file:///p/%73rc/app%2Epy"),
        Some(PathBuf::from("/p/src/app.py"))
    );
    assert_eq!(
        uri_path("file://localhost/p/app.py"),
        Some(PathBuf::from("/p/app.py"))
    );
    // Lower-case escapes.
    assert_eq!(
        uri_path("file:///p/caf%c3%a9.md"),
        Some(PathBuf::from("/p/caf\u{e9}.md"))
    );
}

#[test]
fn what_is_not_a_file_on_this_machine_has_no_path() {
    assert_eq!(uri_path("untitled:Untitled-1"), None);
    assert_eq!(uri_path("https://example.com/a.py"), None);
    // On Windows a machine is named so: a share of `elsewhere`.
    #[cfg(unix)]
    assert_eq!(uri_path("file://elsewhere/p/app.py"), None);
    assert_eq!(uri_path("file:///p/bad%zz.py"), None);
    assert_eq!(uri_path("file:///p/cut%4"), None);
    assert_eq!(uri_path("file:relative.py"), None);
}
