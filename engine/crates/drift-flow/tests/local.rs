//! A function written as a statement inside another (a nested `def`, a
//! `const retry = () => ...` or `function retry()` in a function's body)
//! is that other function's own: nothing outside it can call it by its
//! name, so a call elsewhere is not to it.

mod common;

use common::really_told;

#[test]
fn a_python_function_inside_another_is_not_reached_from_another_file() {
    let app = "\
def search():
    q = input()
    scroller.retry(q)
";
    let other = "\
def attempt():
    def retry(q):
        cursor.execute(q)
    retry(1)
";
    assert_eq!(
        really_told(&[("app.py", app), ("other.py", other)]),
        Vec::<Vec<String>>::new()
    );
}

#[test]
fn a_python_function_inside_another_is_reached_from_inside_that_other() {
    let app = "\
def attempt():
    def retry(q):
        cursor.execute(q)
    q = input()
    retry(q)
";
    let found = really_told(&[("app.py", app)]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0][1].starts_with("calls retry"), "{found:?}");
}

#[test]
fn a_python_function_inside_another_is_not_reached_from_beside_it_in_the_file() {
    let app = "\
def attempt():
    def retry(q):
        cursor.execute(q)
    retry(1)


def search():
    q = input()
    retry(q)
";
    assert_eq!(really_told(&[("app.py", app)]), Vec::<Vec<String>>::new());
}

#[test]
fn a_javascript_function_inside_another_is_not_reached_from_another_file() {
    let app = "\
function search(req) {
  const q = req.query.q;
  this.scroller.retry(q);
}
";
    let other = "\
async function attempt() {
  const retry = async (q) => {
    db.query(q);
  };
  function again(q) {
    db.query(q);
  }
  await retry(1);
  again(2);
}
";
    let found = really_told(&[("app.js", app), ("other.js", other)]);
    assert_eq!(found, Vec::<Vec<String>>::new());
}

#[test]
fn a_javascript_method_of_an_object_made_inside_a_function_is_still_reached() {
    let app = "\
function search(req) {
  const q = req.query.q;
  store.lookup(q);
}
";
    let store = "\
function make() {
  return {
    lookup(q) {
      db.query(q);
    },
  };
}
";
    let found = really_told(&[("app.js", app), ("store.js", store)]);
    assert_eq!(found.len(), 1, "{found:?}");
}
