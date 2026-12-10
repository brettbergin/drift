// Read, never run. Each door of std reached by a name `use` brings in.
use std::env;
use std::fs::File;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::net::TcpStream as Tcp;
use std::net::{TcpListener, ToSocketAddrs, UdpSocket};
use std::os::unix::net::UnixStream;
use std::process::*;
use std::{
    thread,
    time::{Duration, Instant, SystemTime},
};

pub fn run(path: &str) {
    let port = env::var("PORT");
    env::remove_var("TMP_TOKEN");
    let file = File::open(path);
    let entries = fs::read_dir(".");
    let wrote = fs::write(path, b"x");
    let log = OpenOptions::new().append(true).open(path);
    let made = File::create(path);
    let flushed = io::stdout().flush();
    let mut typed = String::new();
    let read = io::stdin().read_to_string(&mut typed);
    let _ = (port, file, entries, wrote, log, made, flushed, read);
}

pub fn dial(addr: &str) {
    let tcp = Tcp::connect(addr);
    let listener = TcpListener::bind("0.0.0.0:0");
    let udp = UdpSocket::bind("0.0.0.0:0");
    let found = "example.com:80".to_socket_addrs();
    let unix = UnixStream::connect("/tmp/app.sock");
    let _ = (tcp, listener, udp, found, unix);
}

pub fn work() {
    let started = Instant::now();
    let today = SystemTime::now();
    let child = Command::new("git").arg("status").spawn();
    thread::sleep(Duration::from_secs(1));
    let took = started.elapsed();
    let _ = (today, child, took);
    exit(1);
}

pub fn nap() {
    use std::thread::sleep as pause;
    pause(Duration::from_millis(1));
}
