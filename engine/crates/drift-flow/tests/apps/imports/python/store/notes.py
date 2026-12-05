"""Notes, in SQLite. Queries are built by joining strings."""
import sqlite3

connection = sqlite3.connect("notes.db")


def save(text):
    connection.execute("insert into notes (body) values ('" + text + "')")


def find(term):
    return connection.execute("select body from notes where body like '%" + term + "%'")
