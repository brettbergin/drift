#[test]
fn writes() {
    std::fs::write("x", "y").unwrap();
}
