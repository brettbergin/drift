//! `drift-check`: drift without a window (docs/gate.md).

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(drift_gate::main(&args));
}
