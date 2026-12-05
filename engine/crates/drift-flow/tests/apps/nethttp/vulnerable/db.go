package main

import "database/sql"

var db *sql.DB

func notesFor(owner string) []byte {
	rows, err := db.Query("SELECT body FROM notes WHERE owner = '" + owner + "'")
	if err != nil {
		return nil
	}
	defer rows.Close()
	return collect(rows)
}

func collect(rows *sql.Rows) []byte {
	var all []byte
	for rows.Next() {
		var body string
		rows.Scan(&body)
		all = append(all, body...)
	}
	return all
}
