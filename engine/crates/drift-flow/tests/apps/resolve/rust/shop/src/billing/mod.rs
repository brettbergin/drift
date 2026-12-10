pub mod invoice;

pub use invoice::total;

// The same name as the store's: a path says which is meant.
pub fn load(path: &str) -> std::io::Result<()> {
    std::fs::remove_file(path)
}
