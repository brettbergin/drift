pub fn hostname() -> Option<String> {
    std::env::var("COMPUTERNAME").ok()
}
