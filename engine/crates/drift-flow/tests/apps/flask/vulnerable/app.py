"""A small notes service, written to be wrong.

What a request brings reaches SQL, a shell, a file's path, and a
template unchecked. A fixture for drift's flow tests: never run it.
"""
import subprocess

from flask import Flask, render_template_string, request

import db
from reports import export_report

app = Flask(__name__)


@app.route("/notes")
def list_notes():
    owner = request.args.get("owner")
    return {"notes": db.notes_for(owner)}


@app.route("/notes/search")
def search_notes():
    term = request.args["q"]
    rows = db.search(term)
    return render_template_string("<h1>Results for " + term + "</h1>", rows=rows)


@app.route("/export", methods=["POST"])
def export():
    name = request.form["name"]
    return export_report(name)


@app.route("/ping")
def ping():
    host = request.args.get("host", "localhost")
    return subprocess.check_output("ping -c 1 " + host, shell=True)


@app.route("/health")
def health():
    return {"ok": True, "notes": db.count()}
