// Read, never run. Each door of std reached by its full path.
// expected.txt lists every sure effect site in this folder.
mod imports;
mod macros;
mod native;
mod net;
mod shadow;
mod third_party;

fn main() {
    let home = std::env::var("HOME").unwrap_or_default();
    let text = std::fs::read_to_string("config.toml").unwrap_or_default();
    let started = std::time::Instant::now();
    let stream = std::net::TcpStream::connect("127.0.0.1:8080");
    let status = std::process::Command::new("ls").arg("-l").status();
    let key = ::std::env::var_os("API_KEY");
    std::env::set_var("MODE", "test");
    std::thread::sleep(std::time::Duration::from_millis(5));
    let args: Vec<String> = std::env::args().collect();
    let _ = (home, text, started, stream, status, key);
    imports::run("out.txt");
    macros::report("main", args.len());
    shadow::run();
    if args.is_empty() {
        std::process::exit(2);
    }
}
