//! Loading a built grammar: a shared library with one function that
//! returns its language.

#[cfg(unix)]
use std::ffi::{CStr, c_int};
use std::ffi::{CString, c_char, c_void};
use std::path::Path;

use tree_sitter_language::LanguageFn;

#[cfg(unix)]
unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}

/// Resolve every symbol now, so a broken library fails here and not in
/// the middle of a parse.
#[cfg(unix)]
const RTLD_NOW: c_int = 2;

/// What the loader last complained about.
#[cfg(unix)]
fn loader_error() -> String {
    // SAFETY: dlerror returns null or a NUL-terminated string that is
    // valid until the next call into the loader on this thread.
    let message = unsafe { dlerror() };
    if message.is_null() {
        "no reason given".to_string()
    } else {
        // SAFETY: not null, and NUL-terminated as above.
        unsafe { CStr::from_ptr(message) }
            .to_string_lossy()
            .into_owned()
    }
}

#[cfg(unix)]
fn resolve(file: &Path, name: &CString) -> Result<*mut c_void, String> {
    let path = CString::new(file.to_string_lossy().as_bytes())
        .map_err(|_| "its path has a NUL in it".to_string())?;
    // SAFETY: `path` is a valid NUL-terminated string. Loading runs the
    // library's initializers, which is the trust described above.
    let handle = unsafe { dlopen(path.as_ptr(), RTLD_NOW) };
    if handle.is_null() {
        return Err(format!("it does not load ({})", loader_error()));
    }
    // SAFETY: `handle` came from dlopen and `name` is NUL-terminated.
    Ok(unsafe { dlsym(handle, name.as_ptr()) })
}

#[cfg(windows)]
fn resolve(file: &Path, name: &CString) -> Result<*mut c_void, String> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(file: *const u16, reserved: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    let file = file.canonicalize().map_err(|e| e.to_string())?;
    let wide: Vec<_> = file.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: absolute, NUL-terminated filename. Only search System32
    // for dependencies, never the open project or the working directory.
    let module = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), 0x800) };
    if module.is_null() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    // SAFETY: the library stays loaded and the export name is terminated.
    Ok(unsafe { GetProcAddress(module, name.as_ptr()) })
}

/// The language in the library at `file`, which `symbol` returns.
///
/// The library is never unloaded: a language is used for as long as the
/// engine runs. Whoever built the library is trusted with the process;
/// `drift-grammars` builds each one from a pinned commit, and the app
/// ships them inside its signed bundle.
pub fn load(file: &Path, symbol: &str) -> Result<tree_sitter::Language, String> {
    let name = CString::new(symbol).map_err(|_| "its symbol has a NUL in it".to_string())?;
    let function = resolve(file, &name)?;
    if function.is_null() {
        return Err(format!("it has no {symbol}"));
    }
    // SAFETY: a tree-sitter grammar exports `symbol` as a function of no
    // arguments returning its `TSLanguage`, which is what `LanguageFn`
    // wraps. A library that exports something else under that name is
    // outside what can be checked here.
    let language = unsafe {
        let function: unsafe extern "C" fn() -> *const () = std::mem::transmute(function);
        tree_sitter::Language::new(LanguageFn::from_raw(function))
    };
    let version = language.abi_version();
    if !(tree_sitter::MIN_COMPATIBLE_LANGUAGE_VERSION..=tree_sitter::LANGUAGE_VERSION)
        .contains(&version)
    {
        return Err(format!(
            "it was generated for tree-sitter ABI {version}, and this runtime reads {} to {}",
            tree_sitter::MIN_COMPATIBLE_LANGUAGE_VERSION,
            tree_sitter::LANGUAGE_VERSION
        ));
    }
    Ok(language)
}
