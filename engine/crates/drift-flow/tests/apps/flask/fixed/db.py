"""The notes, in SQLite. No query here is handed anything."""
import sqlite3


def connect():
    return sqlite3.connect("notes.db")


def all_notes():
    cursor = connect().cursor()
    cursor.execute("select owner, body from notes")
    return [{"owner": owner, "body": body} for owner, body in cursor.fetchall()]


def count():
    cursor = connect().cursor()
    cursor.execute("select count(*) from notes")
    return cursor.fetchone()[0]
