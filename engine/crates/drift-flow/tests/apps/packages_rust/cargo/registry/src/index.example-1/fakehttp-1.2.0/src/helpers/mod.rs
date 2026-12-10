pub fn quote(text: &str) -> String {
    format!("\"{text}\"")
}

#[cfg(target_os = "linux")]
pub fn home() -> Option<String> {
    None
}

#[cfg(windows)]
pub fn home() -> Option<String> {
    std::env::var("USERPROFILE").ok()
}
