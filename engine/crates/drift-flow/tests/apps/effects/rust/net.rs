// Read, never run. A module of the program's own, named as std's is,
// with types named as std's are.
pub struct TcpStream;

pub struct UdpSocket;

impl TcpStream {
    pub fn connect(name: &str) -> TcpStream {
        let _ = name;
        TcpStream
    }
}

impl UdpSocket {
    pub fn bind(name: &str) -> UdpSocket {
        let _ = name;
        UdpSocket
    }
}

pub fn dial(addr: &str) -> std::io::Result<std::net::TcpStream> {
    std::net::TcpStream::connect(addr)
}
