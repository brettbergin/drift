use std::fs;

pub struct Disk;

impl Disk {
    pub fn open(path: &str) -> std::io::Result<Disk> {
        fs::File::open(path).map(|_| Disk)
    }

    pub fn save(&self, path: &str) -> std::io::Result<()> {
        fs::write(path, "")
    }
}

pub struct Tape;

impl Tape {
    // Another type's function of the same name.
    pub fn open(path: &str) -> std::io::Result<()> {
        fs::remove_file(path)
    }
}

pub fn load(path: &str) -> std::io::Result<String> {
    fs::read_to_string(path)
}

pub fn settings() -> std::io::Result<String> {
    load("settings.json")
}

pub mod deep {
    pub fn keys() -> std::io::Result<String> {
        super::load("keys")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check() {
        let _ = load("x");
        let _ = Tape::open("x");
    }
}
