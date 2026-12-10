// Read, never run. Names that are spelled as doors are and are not.
use crate::net;
use crate::net::TcpStream;

mod fs {
    pub fn read_to_string(path: &str) -> String {
        path.to_uppercase()
    }
}

struct Command;

impl Command {
    fn new(name: &str) -> Command {
        let _ = name;
        Command
    }
}

fn sleep(ms: u64) -> u64 {
    ms
}

pub fn run() {
    let a = fs::read_to_string("x");
    let b = Command::new("ls");
    let c = sleep(5);
    let d = TcpStream::connect("db");
    let e = net::UdpSocket::bind("metrics");
    let f = crate::net::TcpStream::connect("cache");
    let g = std::fs::read_to_string("real.txt");
    let _ = (a, b, c, d, e, f, g);
}
