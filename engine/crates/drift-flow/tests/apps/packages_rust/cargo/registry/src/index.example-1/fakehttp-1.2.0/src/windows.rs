pub fn home() -> Option<String> {
    std::env::var("USERPROFILE").ok()
}
