//! A call of a method a language's own values have (a string's `join`,
//! a dict's `items`), or of a method of a value written in place
//! (`", ".join(x)`), or through a module from outside the folder
//! (`os.path.join`), is the language's, not a function of the folder
//! that happens to have that name.

mod common;

use common::really_told;

/// A function `join`, and one `items`, that reach a sink.
const STORE: &str = "\
def join(q):
    cursor.execute(q)


def items(q):
    cursor.execute(q)
";

#[test]
fn a_python_string_or_dict_method_is_not_the_folders_function_of_that_name() {
    let app = "\
def search():
    q = input()
    words = \", \".join(q)
    parts = q.split()
    for key, value in parts.items():
        pass
    return '-'.join(parts)
";
    assert_eq!(
        really_told(&[("app.py", app), ("store.py", STORE)]),
        Vec::<Vec<String>>::new()
    );
}

#[test]
fn a_call_through_a_library_module_is_not_the_folders_function_of_that_name() {
    let app = "\
import os


def search():
    q = input()
    return os.path.join('/tmp', q)
";
    assert_eq!(
        really_told(&[("app.py", app), ("store.py", STORE)]),
        Vec::<Vec<String>>::new()
    );
}

#[test]
fn a_function_of_that_name_in_the_calling_file_is_still_the_one_meant() {
    let app = "\
class Store:
    def items(self, q):
        cursor.execute(q)

    def search(self):
        q = input()
        self.items(q)
";
    let found = really_told(&[("app.py", app)]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0][1].starts_with("calls items"), "{found:?}");
}

#[test]
fn a_function_of_the_folder_with_any_other_name_is_still_followed() {
    let app = "\
def search():
    q = input()
    store.lookup(q)
";
    let store = "\
def lookup(q):
    cursor.execute(q)
";
    let found = really_told(&[("app.py", app), ("store.py", store)]);
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn a_javascript_array_or_string_method_is_not_the_folders_function_of_that_name() {
    let app = "\
function search(req) {
  const q = req.query.q;
  const all = [q].concat(['x']);
  return all.map((word) => word.trim()).join(',');
}
";
    let store = "\
function join(q) {
  db.query(q);
}
function map(q) {
  db.query(q);
}
function concat(q) {
  db.query(q);
}
";
    assert_eq!(
        really_told(&[("app.js", app), ("store.js", store)]),
        Vec::<Vec<String>>::new()
    );
}
