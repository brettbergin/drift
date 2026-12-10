pub fn total() -> std::io::Result<()> {
    super::load("total")
}

pub fn kept() -> std::io::Result<String> {
    crate::store::load("kept")
}
