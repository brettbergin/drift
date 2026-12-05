use rusqlite::Connection;

pub fn notes_for(owner: &str) -> Vec<String> {
    let sql = format!("SELECT body FROM notes WHERE owner = '{owner}'");
    run(&sql)
}

fn run(sql: &str) -> Vec<String> {
    let conn = Connection::open("notes.db").unwrap();
    let mut statement = conn.prepare(sql).unwrap();
    let mut rows = statement.query([]).unwrap();
    let mut all = Vec::new();
    while let Ok(Some(row)) = rows.next() {
        all.push(row.get(0).unwrap_or_default());
    }
    all
}
