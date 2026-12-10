// Read, never run. The macros that write to standard output and
// standard error, and ones that do not.
use std::fmt::Write;

fn println(line: &str) -> usize {
    line.len()
}

pub fn report(name: &str, count: usize) {
    println!("{name}: {count}");
    print!("{name}");
    eprintln!("warning: {name}");
    eprint!("{count}");
    let doubled = dbg!(count * 2);
    std::eprintln!("done {doubled}");
    let line = format!("{name}={count}");
    let mut out = String::new();
    let _ = writeln!(out, "{line}");
    let items = vec![out];
    let _ = println(&items[0]);
}
