//! Make produces the Win32 resource object. Track its inputs too so
//! Cargo relinks the GUI after an icon or manifest change.
fn main() {
    for resource in ["drift.rc", "drift.ico", "drift.manifest"] {
        println!("cargo:rerun-if-changed={resource}");
    }
}
