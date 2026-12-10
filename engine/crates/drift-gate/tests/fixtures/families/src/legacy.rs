// Written before the assertions: each a second way, accepted as debt.
use std::process::Command;

pub fn run(command: &str) {
    Command::new(command).status().ok();
}
