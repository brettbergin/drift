mod disk;

pub use disk::sweep;

pub fn wipe(path: &str) -> std::io::Result<()> {
    std::fs::remove_dir_all(path)
}
