//! A fake HTTP client.

mod client;
pub mod blocking;
pub mod helpers;

#[cfg(test)]
mod tests;

#[cfg(windows)]
mod windows;

#[cfg_attr(unix, path = "sys/posix.rs")]
#[cfg_attr(windows, path = "sys/nt.rs")]
mod sys;

pub use client::{Client, Response};
pub use std::io::Error;

/// Gets `url` with a client of its own.
pub fn get(url: &str) -> Result<Response, Error> {
    Client::new().get(url)
}

/// The machine's name, by a module whose file `#[path]` names.
pub fn hostname() -> Option<String> {
    sys::hostname()
}

/// What sends mail.
pub trait Sender {
    fn send_mail(&self, to: &str);
}

pub struct Smtp;

impl Sender for Smtp {
    fn send_mail(&self, to: &str) {
        let _ = std::net::TcpStream::connect(to);
    }
}

/// Through a trait object: followed by the method's name.
pub fn notify(sender: &dyn Sender, to: &str) {
    sender.send_mail(to)
}

#[cfg(test)]
mod inline {
    #[test]
    fn writes() {
        std::fs::write("x", "y").unwrap();
    }
}
