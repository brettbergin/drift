pub fn hostname() -> Option<String> {
    std::fs::read_to_string("/etc/hostname").ok()
}
