//! The first save in this process encounters existing sibling names.
use drift_buffer::file::{load, save};
use std::fs;

#[test]
fn save_leaves_preexisting_temporary_names_alone() {
    let pid = std::process::id();
    let root = std::env::temp_dir().join(format!("drift-save-collision-{pid}"));
    fs::create_dir(&root).unwrap();
    let file = root.join("notes");
    fs::write(&file, "original").unwrap();
    let old = root.join(format!(".notes.drift-{pid}-0.tmp"));
    let other = root.join(format!(".drift-{pid}-0.tmp"));
    for path in [&old, &other] {
        fs::write(path, "unrelated").unwrap();
    }
    let result = save(
        &file,
        &drift_rope::Rope::from("new"),
        load(&file).unwrap().format,
    );
    for path in [&old, &other] {
        assert_eq!(fs::read_to_string(path).ok().as_deref(), Some("unrelated"));
    }
    result.unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), "new");
    assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
    fs::remove_dir_all(root).unwrap();
}
