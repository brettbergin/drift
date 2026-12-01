//! How a message travels: JSON, with a header before it that says how
//! many bytes it is.
//!
//! ```text
//! Content-Length: 24\r\n
//! \r\n
//! {"id":1,"jsonrpc":"2.0"}
//! ```

use std::io::{self, BufRead, Read, Write};

use serde_json::Value;

/// No message is longer than this. A header that says otherwise is not
/// a header, and the stream is not one to go on reading.
const MOST_BYTES: usize = 256 * 1024 * 1024;

/// One message's worth of a stream.
#[derive(Clone, Debug, PartialEq)]
pub enum Frame {
    /// A message.
    Message(Value),
    /// Bytes of the length the header gave that are not JSON, with why.
    /// The stream is still good: the next message follows.
    Garbled(String),
}

/// Writes `message` to `out` with its header, and sends it on its way.
///
/// # Errors
/// Whatever writing to `out` fails with.
pub fn write_message(out: &mut impl Write, message: &Value) -> io::Result<()> {
    out.write_all(&encoded(message))?;
    out.flush()
}

/// `message` as the bytes that travel: its header, then its JSON.
#[must_use]
pub fn encoded(message: &Value) -> Vec<u8> {
    // A value made of maps, lists, strings, and numbers always has a
    // JSON form.
    let body = serde_json::to_vec(message).unwrap_or_default();
    let mut bytes = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    bytes.extend_from_slice(&body);
    bytes
}

fn bad(why: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.into())
}

/// Reads the next message from `input`. None at the end of the stream,
/// if that is between two messages.
///
/// # Errors
/// A header with no length, a length no message could have, or a
/// stream that ends inside a message: after any of them the stream
/// cannot be read further.
pub fn read_frame(input: &mut impl BufRead) -> io::Result<Option<Frame>> {
    let mut length: Option<usize> = None;
    let mut read_any = false;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 {
            if read_any {
                return Err(bad("the stream ended inside a header"));
            }
            return Ok(None);
        }
        read_any = true;
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(bad(format!("not a header: {line:?}")));
        };
        if name.trim().eq_ignore_ascii_case("content-length") {
            let given: usize = value
                .trim()
                .parse()
                .map_err(|_| bad(format!("not a length: {:?}", value.trim())))?;
            if given > MOST_BYTES {
                return Err(bad(format!("a message of {given} bytes")));
            }
            length = Some(given);
        }
    }
    let Some(length) = length else {
        return Err(bad("a header with no Content-Length"));
    };
    let mut body = vec![0; length];
    input.read_exact(&mut body)?;
    Ok(Some(match serde_json::from_slice(&body) {
        Ok(message) => Frame::Message(message),
        Err(error) => Frame::Garbled(error.to_string()),
    }))
}

/// Reads the next message that is one, passing over any that are not
/// JSON. None at the end of the stream.
///
/// # Errors
/// As [`read_frame`].
pub fn read_message(input: &mut impl BufRead) -> io::Result<Option<Value>> {
    loop {
        match read_frame(input)? {
            Some(Frame::Message(message)) => return Ok(Some(message)),
            Some(Frame::Garbled(_)) => {}
            None => return Ok(None),
        }
    }
}

/// Reads to the end of `input` and throws it away: for a stream whose
/// other end must not be left with nowhere to write.
pub fn drain(mut input: impl Read) {
    let mut sink = [0u8; 4096];
    while matches!(input.read(&mut sink), Ok(read) if read > 0) {}
}
