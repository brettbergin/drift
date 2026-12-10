mod billing;
mod store;

use crate::store::load;
use crate::store::Disk;

#[cfg(unix)]
use crate::store::load as pick;
#[cfg(windows)]
use crate::billing::load as pick;

// A name `use` brings in from a module of the crate.
fn start() -> std::io::Result<String> {
    load("start.txt")
}

// A module of this file's, by its path.
fn other() -> std::io::Result<String> {
    store::settings()
}

// A function written in an `impl` of a type `use` brings in.
fn opened() -> std::io::Result<Disk> {
    Disk::open("disk")
}

// A module written inside a file, from the crate's top.
fn deep() -> std::io::Result<String> {
    crate::store::deep::keys()
}

// What a module hands on with `pub use` from one inside it.
fn handed_on() -> std::io::Result<()> {
    billing::total()
}

// Another crate of the folder, by its package's name.
fn wiped() -> std::io::Result<()> {
    kit_tools::wipe("x")
}

// And what that crate hands on from a module of its own.
fn swept() -> std::io::Result<()> {
    kit_tools::sweep("x")
}

// A method of a value: by its name only.
fn method(disk: &Disk) -> std::io::Result<()> {
    disk.save("a")
}

// A crate that is not in the folder: its `load` is not the folder's.
fn outside() {
    serde_json::load("x");
}

// A name brought in from two places: which is built is not said here.
fn picked() {
    let _ = pick("x");
}

// What the function is made over is not known.
fn made_over<T: Loads>() {
    T::load("x");
}

// What the function is handed under the name is a value.
fn shadowed(load: fn(&str)) {
    load("x");
}

trait Loads {
    fn load(path: &str);
}
