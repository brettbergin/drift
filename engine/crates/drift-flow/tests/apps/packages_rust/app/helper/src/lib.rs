pub fn help() -> String {
    std::fs::read_to_string("help.txt").unwrap_or_default()
}
