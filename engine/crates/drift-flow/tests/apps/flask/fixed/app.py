"""The notes service with the dangerous calls taken out.

Every route still reads its request. None hands what it read to SQL, a
shell, a file's path, or a template: the notes are fetched before the
request is read and picked through here, and the two routes that had
no safe way to do what they did say so instead. A fixture for drift's
flow tests: never run it.
"""
from flask import Flask, render_template, request

import db

app = Flask(__name__)

KNOWN_HOSTS = {"localhost", "db.internal"}


@app.route("/notes")
def list_notes():
    notes = db.all_notes()
    owner = request.args.get("owner")
    return {"notes": [note for note in notes if note["owner"] == owner]}


@app.route("/notes/search")
def search_notes():
    notes = db.all_notes()
    term = request.args["q"]
    rows = [note for note in notes if term in note["body"]]
    return render_template("results.html", term=term, rows=rows)


@app.route("/export", methods=["POST"])
def export():
    name = request.form["name"]
    return {"error": "reports are made by the nightly job", "asked": name}, 410


@app.route("/ping")
def ping():
    host = request.args.get("host", "localhost")
    return {"known": host in KNOWN_HOSTS}


@app.route("/health")
def health():
    return {"ok": True, "notes": db.count()}
