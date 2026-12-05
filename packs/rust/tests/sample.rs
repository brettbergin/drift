//! A greeter.
use std::collections::HashMap;

const MAX_SIZE: usize = 42;

/// Says hello.
pub struct Greeter {
    name: String,
}

impl Greeter {
    pub fn greet(&self, times: u32) -> Option<String> {
        if times == 0 {
            return None;
        }
        let text = format!("hello {}\n", self.name);
        Some(text.repeat(times as usize))
    }
}

fn main() {
    let lookup: HashMap<&str, f64> = HashMap::new();
    println!("{}", 3.14);
}

fn scale(value: usize, MAX_SIZE: usize) -> usize {
    value * MAX_SIZE
}

fn limit() -> usize {
    MAX_SIZE + 1
}
