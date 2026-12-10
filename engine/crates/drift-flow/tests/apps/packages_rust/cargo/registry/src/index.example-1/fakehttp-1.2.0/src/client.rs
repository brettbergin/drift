use std::env;
use std::io::{Read, Write};
use std::net::TcpStream;

pub struct Client {
    proxy: Option<String>,
    inner: Inner,
}

struct Inner {
    timeout: u64,
}

pub struct Response {
    pub status: u16,
}

impl Client {
    pub fn new() -> Self {
        Client {
            proxy: env::var("HTTP_PROXY").ok(),
            inner: Inner { timeout: 30 },
        }
    }

    pub fn get(&self, url: &str) -> Result<Response, std::io::Error> {
        let mut stream = self.connect(url)?;
        stream.write_all(b"GET / HTTP/1.1\r\n\r\n")?;
        let mut text = String::new();
        stream.read_to_string(&mut text)?;
        Ok(Response { status: 200 })
    }

    fn connect(&self, url: &str) -> std::io::Result<TcpStream> {
        let to = self.proxy.as_deref().unwrap_or(url);
        TcpStream::connect(to)
    }

    pub fn timeout(&self) -> u64 {
        self.inner.timeout()
    }
}

impl Inner {
    fn timeout(&self) -> u64 {
        self.timeout
    }
}

#[cfg(windows)]
impl Client {
    pub fn windows_only(&self) {
        let _ = std::process::Command::new("cmd");
    }
}
