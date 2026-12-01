"""The notes, in SQLite. Queries are built by joining strings."""
import sqlite3


def connect():
    return sqlite3.connect("notes.db")


def notes_for(owner):
    cursor = connect().cursor()
    cursor.execute("select body from notes where owner = '" + owner + "'")
    return cursor.fetchall()


def search(term):
    return run("select body from notes where body like '%" + term + "%'")


def run(sql):
    cursor = connect().cursor()
    cursor.execute(sql)
    return cursor.fetchall()


def count():
    cursor = connect().cursor()
    cursor.execute("select count(*) from notes")
    return cursor.fetchone()[0]
