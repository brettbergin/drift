pub fn upper(text: &str) -> String {
    let _ = std::env::var("LANG");
    text.to_uppercase()
}
