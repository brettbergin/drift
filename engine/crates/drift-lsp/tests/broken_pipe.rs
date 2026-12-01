//! A server that has gone must not take drift with it.
//!
//! Writing to a pipe nobody reads raises SIGPIPE, which ends the
//! writer unless it has said otherwise. A Rust test says otherwise
//! before it starts, as every Rust program does; the app is a Swift
//! program and does not. So this puts the signal back to what the app
//! has, and is alone in its file because that is for the whole
//! process.

#![cfg(target_os = "macos")]

use std::ffi::c_int;
use std::path::Path;
use std::thread;
use std::time::Duration;

use drift_lsp::client::{Client, Event, initialize_params};
use serde_json::json;

const SIGPIPE: c_int = 13;
const SIG_DFL: usize = 0;

unsafe extern "C" {
    fn signal(signum: c_int, handler: usize) -> usize;
}

#[test]
fn writing_to_a_server_that_has_gone_is_survived() {
    // SAFETY: `signal` with the default action for a signal is always
    // allowed, and nothing else in this process has asked for another.
    unsafe {
        signal(SIGPIPE, SIG_DFL);
    }
    // A program that reads nothing and goes.
    let mut client = Client::spawn(
        Path::new("/bin/sh"),
        &["-c".to_owned(), "exec 0<&-; exit 0".to_owned()],
        Path::new("/"),
        None,
        initialize_params(Path::new("/p"), "drift", "0.0.1"),
    )
    .expect("it starts");
    // Long enough for it to have gone; and nothing is taken in, so the
    // client has not noticed.
    thread::sleep(Duration::from_millis(300));
    for _ in 0..20 {
        client.respond(&json!(1), Ok(json!(null)));
    }
    thread::sleep(Duration::from_millis(200));
    // Still here. And the client, asked, knows the server is not.
    let mut gone = false;
    for _ in 0..40 {
        if client
            .poll()
            .iter()
            .any(|event| matches!(event, Event::Exited { .. }))
        {
            gone = true;
            break;
        }
        client.wait(Duration::from_millis(50));
    }
    assert!(gone);
}
