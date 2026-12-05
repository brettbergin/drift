"""Users, in the same database."""
from .notes import connection


def save(name):
    connection.execute("insert into users (name) values ('" + name + "')")
