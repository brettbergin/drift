use fakehttp::blocking;
use fakehttp::Client;

mod text;

fn main() {
    let client = Client::new();
    let _ = client.get("/x");
    let _ = fakehttp::get("/y");
    let _ = blocking::get("/z");
    fakehttp::notify(&fakehttp::Smtp, "a@b");
    let _ = fakehttp::helpers::quote("a");
    let _ = fakehttp::helpers::home();
    let _ = fakehttp::hostname();
    let _ = wrap::fetch("/w");
    let _ = wrap::label("a");
    let _ = native_thing::fast(1);
    let _ = ffi::abs(1);
    let _ = ffi::slow(1);
    let _ = ffi::open_it(std::ptr::null());
    let _ = dual::stamp();
    let _ = renamed::upper("a");
    let _ = absent::call();
    let _ = gitdep::call();
    let _ = local::read();
    let _ = helper::help();
    let _ = String::new();
    println!("{}", text::clean(&std::env::var("X").unwrap_or_default()));
}
