//! In one function, a source reaches a sink only if what the sink is
//! handed holds the source, or names what its data was put in: a file
//! read and, further on, another file opened by a name of its own is
//! no path.

mod common;

use common::really_told;

/// The ends of each path through `sources`, as `line rule` pairs.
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

// gitlab's scripts/frontend/graphql_possible_types_extraction.js, cut
// short: the schema read is compared with a file of a fixed name, and
// written to it.
const GRAPHQL: &str = "\
const fs = require('fs/promises');
const path = require('path');

const POSSIBLE_TYPES = path.join(__dirname, 'possible_types.json');

async function main() {
  let schema;
  try {
    schema = JSON.parse(await fs.readFile(GRAPHQL_SCHEMA, 'utf-8'));
  } catch (e) {
    throw e;
  }

  const possibleTypes = extractTypes(schema);

  if (process.argv.includes('--check')) {
    const previousTypes = JSON.parse(await fs.readFile(POSSIBLE_TYPES, 'utf-8'));
    assert.deepStrictEqual(previousTypes, possibleTypes);
    return;
  }

  if (process.argv.includes('--write')) {
    const stringifiedPossibleTypes = JSON.stringify(possibleTypes, null, 2);
    await fs.writeFile(POSSIBLE_TYPES, `${stringifiedPossibleTypes}\\n`);
  }
}
";

#[test]
fn a_file_read_does_not_reach_a_file_opened_by_a_name_of_its_own() {
    // What was read reaches the write, through two names; the check of
    // the command line reaches nothing, and the file read for the
    // check is handed nothing that was read.
    assert_eq!(ends(&[("g.js", GRAPHQL)]), ["9 to 24"]);
}

#[test]
fn a_source_written_inside_its_sink_reaches_it() {
    let script = "#!/bin/bash\nrun() {\n    eval su - \"$app_user\" -c \"$@\"\n}\n";
    assert_eq!(ends(&[("run.sh", script)]), ["3 to 3"]);
}

#[test]
fn data_is_followed_through_names_lists_and_loops() {
    let app = "\
def search():
    q = request.args.get('q')
    where = \"name = '\" + q + \"'\"
    parts = []
    parts.append(where)
    for part in parts:
        sql = 'SELECT * FROM t WHERE ' + part
    cursor.execute(sql)
    cursor.execute('SELECT 1')
";
    assert_eq!(ends(&[("app.py", app)]), ["2 to 8"]);
}

#[test]
fn what_is_read_into_a_name_by_a_shell_reaches_what_names_it() {
    let script = "#!/bin/bash\nread -r answer\nother=fixed\neval \"$other\"\neval \"$answer\"\n";
    assert_eq!(ends(&[("ask.sh", script)]), ["2 to 5"]);
}

#[test]
fn a_go_value_put_in_a_name_with_colon_equals_reaches_what_names_it() {
    let app = "\
package main

func handle(r *http.Request) {
\tname := r.URL.Query().Get(\"name\")
\tdb.Query(\"SELECT 1\")
\tdb.Query(\"SELECT * FROM t WHERE n = '\" + name + \"'\")
}
";
    assert_eq!(ends(&[("main.go", app)]), ["4 to 6"]);
}

#[test]
fn a_quote_in_a_pattern_between_slashes_opens_no_string() {
    // juice-shop's search, cut short: the quotes in the pattern are
    // not the start of a string that swallows the rest of the file.
    let app = "\
const injectionChars = /\"|'|;|and|or|;|#/i;

function search(req, res) {
  let criteria = req.query.q;
  if (criteria.match(injectionChars)) {
    return;
  }
  const half = criteria.length / 2;
  models.sequelize.query(`SELECT * FROM Products WHERE name LIKE '%${criteria}%'`);
  models.sequelize.query('SELECT 1');
}
";
    assert_eq!(ends(&[("search.js", app)]), ["4 to 9"]);
}

#[test]
fn a_raw_string_and_a_long_string_end_where_they_end() {
    // gitlab's scripts/custom_models/create_index.py, cut short: the
    // quote after `r` opens a string, and the apostrophe in the long
    // one closes nothing.
    let app = "\
def tidy():
    name = request.args.get('n')
    help = '''It's the name
    to look for'''
    name = re.sub(r'[^\\w\\s]', '', name)
    other = 'fixed'
    cursor.execute('SELECT ' + other)
    cursor.execute('SELECT ' + name)
";
    assert_eq!(ends(&[("app.py", app)]), ["2 to 8"]);
}
