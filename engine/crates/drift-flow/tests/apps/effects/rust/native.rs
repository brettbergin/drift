// Read, never run. libc, and compiled crates that are themselves the
// door for crypto and for a database.
use ring::digest;
use rusqlite::Connection;
use std::ffi::CString;

pub fn fingerprint(data: &[u8]) -> Vec<u8> {
    let sum = digest::digest(&digest::SHA256, data);
    sum.as_ref().to_vec()
}

pub fn keyed(key: &[u8]) -> ring::hmac::Key {
    ring::hmac::Key::new(ring::hmac::HMAC_SHA256, key)
}

pub fn open() -> rusqlite::Result<Connection> {
    let conn = Connection::open("app.db")?;
    conn.execute("create table if not exists notes (body text)", [])?;
    Ok(conn)
}

pub fn home() -> bool {
    let name = CString::new("HOME").unwrap();
    let found = unsafe { libc::getenv(name.as_ptr()) };
    !found.is_null()
}

pub fn nonce() -> ring::rand::SystemRandom {
    ring::rand::SystemRandom::new()
}
