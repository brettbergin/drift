pub fn read() -> String {
    std::fs::read_to_string("local.txt").unwrap_or_default()
}
