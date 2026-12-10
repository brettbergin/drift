pub fn stamp() -> u64 {
    unsafe { libc::rand() as u64 }
}
