//! How messages travel to and from a language server: each is JSON
//! with a header before it that says how many bytes it is.

use std::io::{BufReader, Cursor};

use drift_lsp::framing::{Frame, read_frame, write_message};
use serde_json::json;

fn frames(bytes: &[u8]) -> Vec<Frame> {
    let mut input = BufReader::new(Cursor::new(bytes.to_vec()));
    let mut found = Vec::new();
    while let Some(frame) = read_frame(&mut input).expect("readable") {
        found.push(frame);
    }
    found
}

#[test]
fn a_message_is_written_with_its_length_before_it() {
    let mut out = Vec::new();
    write_message(&mut out, &json!({"id": 1})).unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "Content-Length: 8\r\n\r\n{\"id\":1}"
    );
}

#[test]
fn the_length_is_in_bytes_not_characters() {
    let mut out = Vec::new();
    write_message(&mut out, &json!({"t": "\u{e9}\u{1f600}"})).unwrap();
    let text = String::from_utf8(out).unwrap();
    // {"t":"..."} is 8 bytes of JSON around 2 + 4 bytes of text.
    assert!(text.starts_with("Content-Length: 14\r\n\r\n"), "{text}");
}

#[test]
fn what_is_written_is_read_back() {
    let mut out = Vec::new();
    let first = json!({"jsonrpc": "2.0", "method": "a", "params": {"text": "one\r\n\r\ntwo"}});
    let second = json!({"jsonrpc": "2.0", "id": 7, "result": null});
    write_message(&mut out, &first).unwrap();
    write_message(&mut out, &second).unwrap();
    assert_eq!(
        frames(&out),
        vec![Frame::Message(first), Frame::Message(second)]
    );
}

#[test]
fn other_headers_and_their_capitals_do_not_matter() {
    let bytes =
        b"content-type: application/vscode-jsonrpc; charset=utf-8\r\nCONTENT-LENGTH:  2 \r\n\r\n{}";
    assert_eq!(frames(bytes), vec![Frame::Message(json!({}))]);
}

#[test]
fn the_end_of_the_stream_between_messages_is_the_end() {
    assert_eq!(frames(b""), vec![]);
}

#[test]
fn a_body_that_is_not_json_is_passed_over_and_the_next_is_still_read() {
    let mut bytes = b"Content-Length: 5\r\n\r\n{nope".to_vec();
    write_message(&mut bytes, &json!({"ok": true})).unwrap();
    let found = frames(&bytes);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(matches!(found[0], Frame::Garbled(_)), "{found:?}");
    assert_eq!(found[1], Frame::Message(json!({"ok": true})));
}

#[test]
fn a_header_with_no_length_is_an_error() {
    let mut input = BufReader::new(Cursor::new(b"Content-Type: x\r\n\r\n{}".to_vec()));
    assert!(read_frame(&mut input).is_err());
}

#[test]
fn a_stream_that_ends_inside_a_message_is_an_error() {
    let mut input = BufReader::new(Cursor::new(b"Content-Length: 10\r\n\r\n{}".to_vec()));
    assert!(read_frame(&mut input).is_err());
    let mut input = BufReader::new(Cursor::new(b"Content-Length: 10\r\n".to_vec()));
    assert!(read_frame(&mut input).is_err());
}

#[test]
fn a_length_too_large_to_be_a_message_is_an_error() {
    let mut input = BufReader::new(Cursor::new(
        b"Content-Length: 99999999999\r\n\r\n{}".to_vec(),
    ));
    assert!(read_frame(&mut input).is_err());
}
