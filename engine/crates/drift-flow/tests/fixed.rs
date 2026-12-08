//! A sink handed only what is written out in full is no sink: nothing
//! a stranger sends can be put in `execute("PRAGMA user_version = 1;")`,
//! however the calls lead there. And where a rule says which of what
//! its calls are handed is the dangerous one (`argument`), only that
//! is looked at: a query with `?` in it and the values beside it is
//! written out in full too.

mod common;

use common::{read_with, reader, really_told};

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

// gitlab's scripts/custom_models/create_index.py, cut short: the
// command line names the file the database is made in, and what is
// run on the database is written out in full.
const CREATE_INDEX: &str = "\
import argparse
import sqlite3


def parse_arguments():
    parser = argparse.ArgumentParser(description=\"Generate search index.\")
    parser.add_argument(\"-o\", \"--output_path\", default=\"docs.db\")
    return parser.parse_args()


def create_database(path, output_path):
    sql_tuples = [(r['processed'], r['content']) for r in rows(path)]
    conn = sqlite3.connect(output_path)
    c = conn.cursor()
    c.execute(\"CREATE VIRTUAL TABLE doc_index USING fts5(processed, content, metadata, tokenize='porter trigram');\")
    c.execute(\"PRAGMA user_version = 1;\")
    c.executemany('INSERT INTO doc_index (processed, content, metadata) VALUES (?,?,?)', sql_tuples)
    conn.commit()
    conn.close()


if __name__ == \"__main__\":
    args = parse_arguments()
    docs_path = ''
    output_path = args.output_path
    create_database(docs_path, output_path)
";

#[test]
fn what_is_run_on_gitlabs_index_is_written_out_and_is_no_path() {
    assert_eq!(ends(&[("create_index.py", CREATE_INDEX)]), [""; 0]);
}

#[test]
fn a_query_put_together_is_still_a_path_however_it_is_put_together() {
    // Each way of putting a name in a query, two functions from where
    // the name was read.
    for (query, why) in [
        ("f\"SELECT * FROM t WHERE n = '{name}'\"", "an f-string"),
        ("\"SELECT * FROM t WHERE n = '\" + name + \"'\"", "joined"),
        ("\"SELECT * FROM t WHERE n = '%s'\" % name", "with %"),
        ("\"SELECT * FROM t WHERE n = '{}'\".format(name)", "format"),
        ("query", "a name"),
        ("query, (name,)", "a name, and values beside it"),
        ("sql=query", "a name, by the name it is handed as"),
        ("*parts", "spread"),
        ("parts[0]", "one of a list"),
    ] {
        let app = format!(
            "\
def find(name):
    query = 'SELECT * FROM t WHERE n = ' + name
    parts = [query]
    cursor.execute({query})


def search():
    find(request.args.get('q'))
"
        );
        assert_eq!(ends(&[("app.py", &app)]), ["8 to 4"], "{why}: {query}");
    }
}

#[test]
fn a_query_written_out_is_no_path_whatever_is_beside_it() {
    for (handed, why) in [
        ("'SELECT 1'", "a string"),
        ("\"SELECT 1\"", "a string in the other quotes"),
        ("'''SELECT 1\n    FROM t'''", "a long string"),
        (
            "\"\"\"SELECT \"it's\" FROM t\"\"\"",
            "a long string with quotes in it",
        ),
        ("'SELECT ' 'name' \" FROM t\"", "strings side by side"),
        ("('SELECT 1')", "in brackets"),
        ("r'SELECT 1'", "a raw string"),
        ("'SELECT * FROM t WHERE n = ?', (name,)", "values beside it"),
        ("'SELECT * FROM t WHERE n = %s', [name]", "values in a list"),
        (
            "'SELECT * FROM t WHERE n = :n', {'n': name}",
            "values by name",
        ),
        ("'SELECT 1',  # the name\n        (name,)", "and a comment"),
        (
            "f'SELECT {{}} FROM t', name",
            "an f-string with nothing in it",
        ),
    ] {
        let app = format!(
            "\
def find(name):
    cursor.execute({handed})


def search():
    find(request.args.get('q'))
"
        );
        assert_eq!(ends(&[("app.py", &app)]), [""; 0], "{why}: {handed}");
    }
}

#[test]
fn values_beside_a_query_do_not_reach_it_in_one_function_either() {
    let app = "\
def search():
    q = request.args.get('q')
    cursor.execute('SELECT * FROM t WHERE n = ?', (q,))
    cursor.execute(q, ())
";
    assert_eq!(ends(&[("app.py", app)]), ["2 to 4"]);
}

#[test]
fn a_sink_of_another_kind_handed_only_what_is_written_out_is_no_path() {
    let app = "\
import subprocess


def tidy(name):
    subprocess.run(['ls', '-l'])
    subprocess.run(['ls', '-l'], check=True)
    subprocess.run(['ls', name], check=True)
    subprocess.run('ls ' + name, shell=True)
    open('settings.json')
    open(name, 'r')
    eval('1 + 1')


def main():
    tidy(input())
";
    assert_eq!(
        ends(&[("tidy.py", app)]),
        ["15 to 7", "15 to 8", "15 to 10"]
    );
}

#[test]
fn a_call_handed_nothing_is_still_a_sink() {
    // What it is called on may be what was put together: the call
    // says nothing of it.
    let app = "\
def find(statement):
    statement.execute()


def search():
    find(request.args.get('q'))
";
    assert_eq!(ends(&[("app.py", app)]), ["6 to 2"]);
}

#[test]
fn in_other_languages_too() {
    let app = "\
function find(db, name, done) {
  db.query('SELECT 1');
  db.query('SELECT * FROM t WHERE n = ?', [name], done);
  db.query(`SELECT * FROM t`);
  db.query(`SELECT * FROM t WHERE n = '${name}'`);
  db.query('SELECT * FROM t WHERE n = ' + name, done);
}

function search(req, res) {
  find(db, req.query.q, res.send);
}
";
    assert_eq!(ends(&[("app.js", app)]), ["10 to 5", "10 to 6"]);

    let script = "\
#!/bin/bash
run() {
    eval \"ls -l\"
    eval 'echo hi'
    eval \"$1\"
}
run \"$@\"
";
    assert_eq!(ends(&[("run.sh", script)]), ["5 to 5", "7 to 5"]);

    let app = "\
fn find(conn: &Connection, name: &str) {
    conn.execute(\"DELETE FROM t\", []);
    conn.execute(\"DELETE FROM t WHERE n = ?1\", params![name]);
    conn.execute(&format!(\"DELETE FROM t WHERE n = '{name}'\"), []);
}

fn main() {
    let name = std::env::args().nth(1).unwrap();
    find(&conn, &name);
}
";
    assert_eq!(ends(&[("main.rs", app)]), ["8 to 4"]);
}

#[test]
fn a_rule_says_which_of_what_it_is_handed_is_the_dangerous_one() {
    let catalog = "\
calls = \"(call function: (_) @callee) @call\"

[[sink]]
name = \"Run\"
kind = \"sql\"
symbols = [\"run\"]
argument = 1
";
    let reader = reader("python", catalog);
    let source = "\
run(db, 'SELECT 1', name)
run(db, query, 'x')
run(db)
run(db, query='SELECT 1')
";
    let facts = read_with(&reader, "python", source);
    let fixed: Vec<bool> = facts.sinks.iter().map(|sink| sink.fixed).collect();
    assert_eq!(
        fixed,
        [true, false, false, false],
        "the second it is handed; all of it, where there is no second or a name says which is which"
    );
}

#[test]
fn a_misspelt_argument_is_refused() {
    let wrong =
        "[[sink]]\nname = \"Run\"\nkind = \"sql\"\nsymbols = [\"run\"]\nargument = \"first\"\n";
    assert!(drift_flow::Catalog::parse(wrong).is_err());
    let source =
        "[[source]]\nname = \"In\"\nkind = \"input\"\nsymbols = [\"input\"]\nargument = 0\n";
    let why = drift_flow::Catalog::parse(source).expect_err("a source is handed nothing");
    assert!(why.contains("argument"), "{why}");
}
