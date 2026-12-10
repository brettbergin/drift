//! Effects in Rust: a path that is called, written out by what the
//! file's `use`s bring in, is an effect site where it comes to one of
//! std's doors (the Rust pack's `effects.toml`); so is a macro that
//! writes to standard output. The fixture is `tests/apps/effects/rust`,
//! whose `expected.txt` lists every sure site.

mod common;
mod fixture_sites;

use common::{real, really_told, root, under};
use drift_flow::File;

/// The fixture's files, read by the packs' own catalogs.
fn app() -> Vec<File> {
    let folder = root().join("engine/crates/drift-flow/tests/apps/effects/rust");
    let files = under(&folder);
    let sources: Vec<(&str, &str)> = files
        .iter()
        .filter(|(path, _)| path.ends_with(".rs"))
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    real(&sources)
}

/// The effect sites of `source`, a file of Rust, each as its line
/// (from 1), its effect, its door, how it was worked out, and whether
/// it is not sure.
fn found(source: &str) -> Vec<String> {
    let files = real(&[("src/lib.rs", source)]);
    files[0]
        .facts
        .effects
        .iter()
        .map(|site| {
            assert!(site.call, "{site:?}");
            format!(
                "{} {} {}:{} {}{}",
                site.at.line + 1,
                site.effect,
                site.module,
                site.name,
                site.how.word(),
                if site.sure { "" } else { " unsure" },
            )
        })
        .collect()
}

#[test]
fn the_fixture_has_the_sure_sites_it_lists_and_no_others() {
    let folder = root().join("engine/crates/drift-flow/tests/apps/effects/rust");
    let listed = fixture_sites::held(&folder, &app());
    assert!(listed > 30, "{listed}");
}

#[test]
fn a_path_is_a_door_written_in_full() {
    assert_eq!(
        found(
            "fn main() {\n    let home = std::env::var(\"HOME\");\n    let key = \
             ::std::env::var_os(\"KEY\");\n    let args = std::env::args();\n}\n"
        ),
        ["2 env std::env:var import", "3 env std::env:var_os import"]
    );
}

#[test]
fn a_path_is_written_out_by_each_way_use_brings_a_name_in() {
    let source = "\
use std::env;
use std::fs::{self, File, OpenOptions as Options};
use std::net::TcpStream as Tcp;
use std::{
    thread,
    time::{Duration, Instant},
};
use std::io::{self as inout};

fn run() {
    env::var(\"A\");
    fs::read(\"a\");
    File::open(\"a\");
    Options::new();
    Tcp::connect(\"a\");
    thread::sleep(Duration::from_secs(1));
    Instant::now();
    inout::stdout();
}
";
    assert_eq!(
        found(source),
        [
            "11 env std::env:var import",
            "12 fs.read std::fs:read import",
            "13 fs.read std::fs:File::open import",
            "14 fs.write std::fs:OpenOptions::new import unsure",
            "15 net.raw std::net:TcpStream::connect import",
            "16 clock.sleep std::thread:sleep import",
            "17 clock std::time:Instant::now import",
            "18 stream std::io:stdout import",
        ]
    );
}

/// What `OpenOptions::new`, `File::options` and `libc::open` open a
/// file for is said by what is done after (`.read(true)`, the flags):
/// a door that may read or write is said as the write, and is never
/// sure (`unsure = true` in the table): `same_file::Handle::from_path`
/// opens to read.
#[test]
fn a_door_that_may_read_or_write_is_never_sure() {
    let source = "\
use std::fs::{File, OpenOptions};

fn open(path: &str) {
    OpenOptions::new().read(true).open(path);
    File::options().write(true).open(path);
    unsafe { libc::open(path.as_ptr(), 0) };
    File::create(path);
}
";
    assert_eq!(
        found(source),
        [
            "4 fs.write std::fs:OpenOptions::new import unsure",
            "5 fs.write std::fs:File::options import unsure",
            "6 fs.write libc:open import unsure",
            "7 fs.write std::fs:File::create import",
        ]
    );
}

#[test]
fn a_use_of_a_name_another_use_brought_in_is_followed() {
    assert_eq!(
        found("use std::fs;\nuse fs::File;\nfn f() {\n    File::create(\"a\");\n}\n"),
        ["4 fs.write std::fs:File::create import"]
    );
}

#[test]
fn a_use_in_a_function_is_that_functions() {
    let source = "\
fn nap() {
    use std::thread::sleep as pause;
    pause(d);
}
fn other() {
    pause(d);
}
";
    assert_eq!(found(source), ["3 clock.sleep std::thread:sleep import"]);
}

#[test]
fn a_use_in_a_module_written_in_the_file_is_not_another_modules() {
    let source = "\
mod a {
    use std::fs;
    fn f() {
        fs::read(\"a\");
    }
}
mod b {
    fn f() {
        fs::read(\"a\");
    }
}
";
    assert_eq!(found(source), ["4 fs.read std::fs:read import"]);
}

#[test]
fn a_glob_brings_in_a_door_only_where_nothing_else_has_the_name() {
    assert_eq!(
        found("use std::process::*;\nfn f() {\n    Command::new(\"ls\");\n    exit(1);\n}\n"),
        ["3 proc std::process:Command::new import"]
    );
    // An item of the file's own, and a name brought in by itself,
    // come before a glob.
    assert_eq!(
        found("use std::process::*;\nstruct Command;\nfn f() {\n    Command::new(\"ls\");\n}\n"),
        Vec::<String>::new()
    );
    assert_eq!(
        found(
            "use std::process::*;\nuse crate::shell::Command;\nfn f() {\n    \
             Command::new(\"ls\");\n}\n"
        ),
        Vec::<String>::new()
    );
    // A glob nearer the call may have the name too: said, not sure.
    assert_eq!(
        found(
            "use std::process::*;\nfn f() {\n    use crate::shell::*;\n    \
             Command::new(\"ls\");\n}\n"
        ),
        ["4 proc std::process:Command::new import unsure"]
    );
}

#[test]
fn a_name_brought_in_from_two_places_is_not_sure() {
    let source = "\
#[cfg(unix)]
use std::fs::remove_file as remove;
#[cfg(not(unix))]
use crate::compat::remove;

fn f() {
    remove(\"a\");
}
";
    assert_eq!(
        found(source),
        ["7 fs.write std::fs:remove_file import unsure"]
    );
}

#[test]
fn what_is_the_programs_own_is_no_door() {
    let source = "\
use crate::fs;
use self::net::TcpStream;
use super::time::Instant;
use tokio::process::Command;

mod env {
    pub fn var(name: &str) {}
}

fn sleep(ms: u64) {}

fn f() {
    fs::read(\"a\");
    TcpStream::connect(\"a\");
    Instant::now();
    Command::new(\"ls\");
    env::var(\"A\");
    sleep(1);
    crate::std::fs::read(\"a\");
    Self::open(\"a\");
}
";
    assert_eq!(found(source), Vec::<String>::new());
}

#[test]
fn a_name_a_function_is_handed_or_makes_is_its_own() {
    let source = "\
use std::thread::sleep;

fn a(sleep: fn(u64)) {
    sleep(1);
}
fn b() {
    let sleep = |ms: u64| ms;
    sleep(1);
}
fn c() {
    sleep(std::time::Duration::from_secs(1));
}
";
    assert_eq!(found(source), ["11 clock.sleep std::thread:sleep import"]);
}

/// A path is never what a function is handed: `env::var` is the
/// module's whatever a parameter is called, and a type in the header
/// (`e: env::VarError`, `-> fs::File`) hides nothing.
#[test]
fn a_type_in_a_functions_header_is_not_a_name_it_is_handed() {
    let source = "\
use std::{env, fs};

fn g<P: AsRef<fs::File>>(p: P, e: env::VarError) -> fs::File {
    env::var(\"A\");
    fs::File::create(\"a\")
}

fn h(env: &Settings, mut fs: Fake) {
    env::var(\"B\");
    fs::write(\"b\", \"\");
}

pub(crate) fn k(&self, x: u8) -> env::Args {
    let f = |fs: Fake| fs::write(\"c\", \"\");
    env::var(\"C\")
}
";
    let lines = found(source);
    let at: Vec<&str> = lines
        .iter()
        .map(|line| line.split(' ').next().unwrap_or(""))
        .collect();
    assert_eq!(at, ["4", "5", "9", "10", "14", "15"], "{lines:?}");
}

#[test]
fn a_method_of_a_value_is_no_site() {
    let source = "\
use std::net::ToSocketAddrs;
fn f(command: &mut std::process::Command, started: std::time::Instant) {
    command.spawn();
    started.elapsed();
    \"example.com:80\".to_socket_addrs();
    ToSocketAddrs::to_socket_addrs(\"example.com:80\");
}
";
    assert_eq!(
        found(source),
        ["6 net.dns std::net:ToSocketAddrs::to_socket_addrs import"]
    );
}

#[test]
fn what_says_the_type_of_a_path_is_left_out_of_it() {
    assert_eq!(
        found("fn f() {\n    std::fs::read_dir::<&str>(\".\");\n    Vec::<u8>::new();\n}\n"),
        ["2 fs.read std::fs:read_dir import"]
    );
}

#[test]
fn a_macro_is_a_door_by_its_name_with_its_mark() {
    let source = "\
fn f(name: &str) {
    println!(\"{name}\");
    std::eprintln!(\"{name}\");
    let line = format!(\"{name}\");
    log::info!(\"{name}\");
}
";
    assert_eq!(
        found(source),
        ["2 stream :println! global", "3 stream std:eprintln! import"]
    );
}

#[test]
fn a_macro_the_file_makes_or_brings_in_is_its_own() {
    assert_eq!(
        found(
            "macro_rules! println {\n    ($($arg:tt)*) => {};\n}\nfn f() {\n    \
             println!(\"a\");\n    eprintln!(\"a\");\n}\n"
        ),
        ["6 stream :eprintln! global"]
    );
    assert_eq!(
        found("use defmt::println;\nfn f() {\n    println!(\"a\");\n}\n"),
        Vec::<String>::new()
    );
}

#[test]
fn what_is_written_in_a_comment_or_a_string_brings_nothing_in() {
    let source = "\
// use std::fs;
/* use std::env; /* and */ use std::thread; */
const NOTE: &str = \"use std::process::Command;\";
const RAW: &str = r#\"use std::time::Instant; \"quoted\" \"#;
fn f<'a>(mark: char, text: &'a str) {
    let brace = '{';
    fs::read(\"a\");
    env::var(\"A\");
    Command::new(\"ls\");
    Instant::now();
}
";
    assert_eq!(found(source), Vec::<String>::new());
}

#[test]
fn a_compiled_crate_that_is_the_door_is_native() {
    let files = real(&[(
        "src/lib.rs",
        "use ring::digest;\nfn f(data: &[u8]) {\n    digest::digest(&digest::SHA256, data);\n    \
         std::fs::read(\"a\");\n}\n",
    )]);
    let sites = &files[0].facts.effects;
    assert_eq!(sites.len(), 2);
    assert_eq!(
        (
            sites[0].effect.as_str(),
            sites[0].module.as_str(),
            sites[0].name.as_str()
        ),
        ("crypto.digest", "ring::digest", "digest")
    );
    assert!(sites[0].native && !sites[1].native);
}

#[test]
fn a_macro_is_kept_apart_from_the_calls_and_no_path_goes_through_one() {
    // `matches!` is not the program's own `matches`, and `sqlx::query!`
    // is not the sink `sqlx::query`.
    let source = "\
fn matches(q: &str, pool: &Pool) {
    sqlx::query(q).execute(pool);
}

async fn find(Query(params): Query<Params>, pool: &Pool) {
    let wide = matches!(params.name.as_str(), \"*\");
    let rows = sqlx::query!(\"select 1\").fetch_all(pool).await;
    println!(\"{}\", params.name);
}
";
    assert_eq!(
        really_told(&[("src/main.rs", source)]),
        Vec::<Vec<String>>::new()
    );
    let files = real(&[("src/main.rs", source)]);
    let callees: Vec<&str> = files[0]
        .facts
        .calls
        .iter()
        .map(|call| call.callee.as_str())
        .collect();
    assert!(
        !callees.iter().any(|callee| callee.ends_with('!')),
        "{callees:?}"
    );
    assert_eq!(found(source), ["8 stream :println! global"]);
}

#[test]
fn the_crates_that_are_the_boundary_under_std_are_doors() {
    let source = "\
use rustix::net;
fn f() {
    net::socket(a, b, None);
    rustix::fs::openat(dir, path, flags, mode);
    libc::getenv(name);
    rustix::fs::fstat(fd);
}
";
    assert_eq!(
        found(source),
        [
            "3 net.raw rustix::net:socket import",
            "4 fs.write rustix::fs:openat import",
            "5 env libc:getenv import",
        ]
    );
}
