//! Loading a built grammar: a shared library with one function that
//! returns its language.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;

use tree_sitter_language::LanguageFn;

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}

/// Resolve every symbol now, so a broken library fails here and not in
/// the middle of a parse.
const RTLD_NOW: c_int = 2;

/// What the loader last complained about.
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

/// The language in the library at `file`, which `symbol` returns.
///
/// The library is never unloaded: a language is used for as long as the
/// engine runs. Whoever built the library is trusted with the process;
/// `drift-grammars` builds each one from a pinned commit, and the app
/// ships them inside its signed bundle.
pub fn load(file: &Path, symbol: &str) -> Result<tree_sitter::Language, String> {
    let path = CString::new(file.to_string_lossy().as_bytes())
        .map_err(|_| "its path has a NUL in it".to_string())?;
    let name = CString::new(symbol).map_err(|_| "its symbol has a NUL in it".to_string())?;
    // SAFETY: `path` is a valid NUL-terminated string. Loading runs the
    // library's initializers, which is the trust described above.
    let handle = unsafe { dlopen(path.as_ptr(), RTLD_NOW) };
    if handle.is_null() {
        return Err(format!("it does not load ({})", loader_error()));
    }
    // SAFETY: `handle` came from dlopen and `name` is NUL-terminated.
    let function = unsafe { dlsym(handle, name.as_ptr()) };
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
