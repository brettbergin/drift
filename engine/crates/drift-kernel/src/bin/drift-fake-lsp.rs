//! The scripted language server, as a program: what drift's own tests
//! start in place of a real one. See `drift_lsp::fake` for what a
//! script says.

fn main() -> std::process::ExitCode {
    drift_lsp::fake::main()
}
