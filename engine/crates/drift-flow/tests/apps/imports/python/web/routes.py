"""Routes of a small notes service, written to be wrong.

Five things here are called `save`. Which one a route calls is said
only by what this file imports. A fixture for drift's flow tests:
never run it.
"""
from flask import request

import audit
import store.notes
import store.users as users
from store import archive
from store.notes import find as find_note
from . import render
from .render import page as show


def add_note():
    text = request.form["text"]
    store.notes.save(text)


def add_user():
    name = request.form["name"]
    users.save(name)


def keep():
    name = request.args["name"]
    archive.save(name, "kept")


def log():
    audit.save(request.args["line"])


def search():
    term = request.args["q"]
    return show(find_note(term))


def preview():
    return render.page(request.args["body"])
