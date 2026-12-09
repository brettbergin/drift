//! Between functions a path needs what the source brought in to be
//! handed on at each step: a call names something that holds it, a
//! function hands back something that does, and the sink is handed
//! it. Followed by name, roughly, as in one function.

mod common;

use common::really_told;

/// The ends of each path through `sources`, as `line to line`.
fn ends(sources: &[(&str, &str)]) -> Vec<String> {
    really_told(sources)
        .iter()
        .map(|lines| {
            let at = |line: &str| {
                line.split(' ')
                    .nth(1)
                    .unwrap_or("")
                    .rsplit(':')
                    .next()
                    .unwrap_or("")
                    .to_string()
            };
            format!("{} to {}", at(&lines[0]), at(&lines[lines.len() - 1]))
        })
        .collect()
}

#[test]
fn a_call_handed_nothing_of_it_is_no_step() {
    let app = "\
def tidy():
    cursor.execute(statement)


def find(name):
    cursor.execute('SELECT * FROM t WHERE n = ' + name)


def search():
    q = request.args.get('q')
    tidy()
    find('fixed')
    find(q)
";
    assert_eq!(ends(&[("app.py", app)]), ["10 to 6"]);
}

#[test]
fn a_sink_in_the_function_called_must_be_handed_what_it_was_called_with() {
    let app = "\
def find(name, limit):
    cursor.execute(TABLES)
    where = 'n = ' + name
    cursor.execute('SELECT * FROM t WHERE ' + where)
    open(SETTINGS)


def search():
    find(request.args.get('q'), 10)
";
    assert_eq!(ends(&[("app.py", app)]), ["9 to 4"]);
}

// gitlab's scripts/custom_models/create_index.py, cut short: the
// command line names the file the database is made in, and that file
// is taken away first; the log's file is named by nothing read.
const CREATE_INDEX: &str = "\
import argparse
import os


def parse_arguments():
    parser = argparse.ArgumentParser(description=\"Generate search index.\")
    parser.add_argument(\"-o\", \"--output_path\", default=\"docs.db\")
    return parser.parse_args()


def start_log():
    return open(LOG_PATH, 'a')


def create_database(path, output_path):
    if os.path.exists(output_path):
        os.remove(output_path)
    conn = sqlite3.connect(output_path)
    c = conn.cursor()
    c.execute(SCHEMA)
    c.executemany('INSERT INTO doc_index (processed) VALUES (?)', rows(path))


if __name__ == \"__main__\":
    args = parse_arguments()
    log = start_log()
    docs_path = ''
    output_path = args.output_path
    create_database(docs_path, output_path)
";

#[test]
fn what_is_handed_back_is_followed_into_what_it_is_put_in() {
    // The command line reaches the file removed, by `args` and
    // `output_path`; it does not reach the log opened after it was
    // read, nor the schema run in the function it is handed to.
    assert_eq!(ends(&[("create_index.py", CREATE_INDEX)]), ["8 to 17"]);
}

#[test]
fn a_function_that_hands_back_something_else_hands_back_nothing_of_it() {
    let app = "\
def wanted():
    q = request.args.get('q')
    log(q)
    return 'name'


def asked():
    return request.args.get('q')


def search():
    cursor.execute('SELECT ' + wanted() + ' FROM t')
    cursor.execute('SELECT ' + asked() + ' FROM t')
    column = asked()
    cursor.execute('SELECT ' + column + ' FROM t')
";
    assert_eq!(ends(&[("app.py", app)]), ["8 to 13", "8 to 15"]);
}

#[test]
fn what_the_top_of_a_file_holds_its_functions_see() {
    let script = "\
import sys

target = sys.argv[1]
other = 'fixed'


def build():
    os.system('make ' + target)


def clean():
    os.system('make clean ' + other)


build()
clean()
";
    assert_eq!(ends(&[("build.py", script)]), ["3 to 8"]);

    let script = "\
#!/bin/bash
target=\"$1\"

build() {
    eval \"make $target\"
}

clean() {
    eval \"make clean $2\"
}

build
clean
";
    // `$2` in `clean` is its own, a source there, and not the script's.
    assert_eq!(ends(&[("build.sh", script)]), ["9 to 9", "2 to 5"]);
}

#[test]
fn what_an_object_is_given_goes_where_the_object_goes() {
    let app = "\
class Search:
    def run(self):
        cursor.execute('SELECT * FROM t WHERE n = ' + self.term)


def search():
    job = Search()
    job.term = request.args.get('q')
    job.run()
    other = Search()
    other.run()
";
    assert_eq!(
        really_told(&[("app.py", app)]),
        [[
            "source app.py:8 Flask request data in search",
            "calls run at app.py:9 (in this file)",
            "sink app.py:3 SQL execution in run",
        ]]
    );
}

#[test]
fn a_function_written_inside_sees_what_the_outer_one_holds_and_what_it_is_handed_of_it() {
    let app = "\
function search(req, res) {
  const names = req.query.names;
  const fixed = ['a', 'b'];
  names.forEach((name) => {
    db.query('SELECT * FROM t WHERE n = ' + name);
  });
  fixed.forEach((name) => {
    db.query('SELECT * FROM t WHERE n = ' + name);
  });
  setTimeout(() => {
    db.query('SELECT * FROM t WHERE n = ' + names[0]);
    db.query('SELECT * FROM t WHERE n = ' + fixed[0]);
  }, 10);
}
";
    assert_eq!(ends(&[("app.js", app)]), ["2 to 5", "2 to 11"]);
}

#[test]
fn a_shell_function_is_handed_what_it_is_called_with_as_numbers() {
    let script = "\
#!/bin/bash
run() {
    local command=\"$1\"
    eval \"$command\"
}
quiet() {
    eval \"$FIXED\"
}
read -r line
quiet
quiet \"$line\"
run \"$line\"
";
    assert_eq!(
        ends(&[("run.sh", script)]),
        ["3 to 4", "9 to 4"],
        "`quiet` is handed the line and does nothing with it"
    );
}
