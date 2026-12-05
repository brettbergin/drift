use std::fs::File;
use std::io::Read;

pub fn export_report(name: &str) -> String {
    let mut text = String::new();
    if let Ok(mut file) = File::open(format!("reports/{name}")) {
        file.read_to_string(&mut text).ok();
    }
    text
}
