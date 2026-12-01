//! Keeping a server that has gone from taking drift with it.
//!
//! Writing to a pipe nobody reads any more raises a signal, and what
//! that signal does unless told otherwise is end the program that
//! wrote. A program in Rust is told otherwise when it starts; drift is
//! a Swift program with this engine inside it, and is not.

use std::process::ChildStdin;

/// Sees that writing to `pipe` after its reader has gone fails with an
/// error, and does nothing else.
///
/// On macOS this is said of the one pipe, so that nothing is changed
/// for the rest of the program. Elsewhere there is no way to say it of
/// one pipe, and the engine runs only inside Rust programs, which have
/// said it of all of them.
pub fn quiet(pipe: &ChildStdin) {
    #[cfg(target_os = "macos")]
    {
        use std::ffi::c_int;
        use std::os::fd::AsRawFd;

        /// `fcntl`'s command for "no signal when a write finds no
        /// reader", from `<sys/fcntl.h>`.
        const F_SETNOSIGPIPE: c_int = 73;

        unsafe extern "C" {
            fn fcntl(fd: c_int, command: c_int, ...) -> c_int;
        }

        // SAFETY: `pipe` is an open descriptor for as long as it is
        // borrowed, and this command takes one integer and changes
        // only how writes to that descriptor fail.
        unsafe {
            fcntl(pipe.as_raw_fd(), F_SETNOSIGPIPE, 1 as c_int);
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = pipe;
    }
}
