#!/usr/bin/env python3
"""__NAME__: a feature for drift, written outside drift.

It adds a command, "Add to __TITLE__", and a panel, "__TITLE__", to a
drift that is running. The command adds an item to the panel; saving a
file adds one to look it over, and marks the file's first line in the
margin; choosing an item marks it done, and choosing it again marks it
not.

It shows the same items three more ways, one for each other kind of
panel: a tree (by whether they are done), a table, and a form that
adds an item with the words typed into it. How many are left to do is
its status item, at the end of drift's status line. And it has two
settings, which feature.toml declares and config.toml can change.

Run it while drift is running:

    python3 __NAME__.py

and stop it with Ctrl+C: what it added goes when it goes. Or put its
folder in drift's features folder (~/.config/drift/features), and drift
starts it, by what feature.toml says, whenever drift starts. It needs
nothing but Python 3. docs/extending.md, in drift's repository, is the
whole of what a feature can ask of drift.
"""
import io
import json
import os
import socket
import sys


def socket_path():
    """Where drift listens: where DRIFT_SOCKET says, or its usual place:
    on a Mac in drift's Application Support folder, on Linux in your
    runtime folder ($XDG_RUNTIME_DIR/drift), or else drift's state folder."""
    if os.environ.get("DRIFT_SOCKET"):
        return os.environ["DRIFT_SOCKET"]
    if sys.platform == "darwin":
        return os.path.expanduser("~/Library/Application Support/drift/ctl.sock")
    if os.environ.get("XDG_RUNTIME_DIR"):
        return os.path.join(os.environ["XDG_RUNTIME_DIR"], "drift", "ctl.sock")
    state = os.environ.get("XDG_STATE_HOME") or os.path.expanduser("~/.local/state")
    return os.path.join(state, "drift", "ctl.sock")


class Drift:
    """A connection to a running drift.

    A request is a line of JSON with an id; its answer is the line that
    comes back with that id. Lines with an "event" and no id are things
    drift tells a feature, and are kept until `event` is asked for one.
    """

    def __init__(self, path=None):
        address = path or socket_path()
        if sys.platform == "win32":
            if not address.startswith(r"\\.\pipe\drift-"):
                raise ConnectionError("Install this feature in the Drift features folder")
            # Named pipes have no seek position. Keep separate read and
            # write buffers so an interleaved event survives the next call.
            pipe = open(address, "r+b", buffering=0)
            self.lines = io.BufferedRWPair(pipe, pipe)
        else:
            self.socket = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            self.socket.connect(address)
            self.lines = self.socket.makefile("rwb")
        self.asked = 0
        self.told = []
        # drift gives a feature it starts a token to be known by: what
        # this feature may ask is what its feature.toml allows it.
        token = os.environ.get("DRIFT_TOKEN")
        if token:
            self.call("connection.identify", token=token)

    def call(self, cmd, **args):
        """Runs a command in drift and gives its result."""
        self.asked += 1
        request = {"id": self.asked, "cmd": cmd, "args": args}
        self.lines.write(json.dumps(request).encode() + b"\n")
        self.lines.flush()
        while True:
            line = self.lines.readline()
            if not line:
                raise ConnectionError("drift closed the connection")
            message = json.loads(line)
            if "event" in message:
                self.told.append(message)
            elif message.get("id") == self.asked:
                if not message["ok"]:
                    error = message["error"]
                    raise RuntimeError(f'{cmd}: {error["code"]}: {error["message"]}')
                return message["result"]

    def event(self):
        """The next thing drift tells this feature. None when drift goes."""
        if self.told:
            return self.told.pop(0)
        line = self.lines.readline()
        return json.loads(line) if line else None


# The settings, as feature.toml declares them: what this feature goes
# by when drift does not start it, and so cannot read that file.
SETTINGS = {"item": "Item", "mark_saved": True}


class Feature:
    """What this feature adds, and what it does when it is used."""

    def __init__(self, drift):
        self.drift = drift
        # Each item: what it says, whether it is done, and the document
        # it is about, if it is about one.
        self.items = []
        self.settings = dict(SETTINGS)

    def register(self):
        registered = self.drift.call(
            "feature.register",
            id="__NAME__",
            title="__TITLE__",
            commands=[{"id": "__NAME__.add", "title": "Add to __TITLE__"}],
            panels=[
                {"id": "__NAME__.list", "title": "__TITLE__", "kind": "list"},
                {"id": "__NAME__.tree", "title": "__TITLE__ by State", "kind": "tree"},
                {"id": "__NAME__.table", "title": "__TITLE__ as a Table", "kind": "table"},
                {"id": "__NAME__.new", "title": "New in __TITLE__", "kind": "form"},
            ],
        )
        # Its settings come with the answer: feature.toml's, with what
        # config.toml gives in their place under [features.__NAME__].
        self.settings.update(registered.get("settings", {}))
        # What happens in drift's windows is told only to who asks.
        self.drift.call("events.subscribe", events=["doc.saved"])
        # A form is said once: what a person types in it is theirs.
        self.drift.call(
            "panel.set",
            panel="__NAME__.new",
            submit="Add",
            fields=[
                {"id": "title", "label": "What to do"},
                {"id": "done", "label": "Done already", "kind": "check"},
            ],
        )
        self.show()

    def add(self, title, done=False, doc=None):
        self.items.append({"title": title, "done": done, "doc": doc})

    def show(self):
        """Makes the panels and the status item show the items as they
        are now."""
        rows = [
            {"id": str(index), "title": item["title"], "detail": "done" if item["done"] else ""}
            for index, item in enumerate(self.items)
        ]
        # A table: the names of its columns, and a row of cells for each.
        self.drift.call(
            "panel.set",
            panel="__NAME__.table",
            columns=["Item", "State"],
            rows=[{"id": row["id"], "cells": [row["title"], row["detail"] or "to do"]} for row in rows],
        )
        # A tree: rows under rows. A person opens and closes them.
        branches = [
            {
                "id": state,
                "title": title,
                "open": True,
                "children": [
                    {"id": row["id"], "title": row["title"]} for row in rows if (row["detail"] == "done") == done
                ],
            }
            for state, title, done in [("todo", "To do", False), ("done", "Done", True)]
        ]
        self.drift.call("panel.set", panel="__NAME__.tree", items=branches)
        left = sum(1 for item in self.items if not item["done"])
        # The status item: a few words at the end of the status line.
        # Saying nothing takes it away.
        self.drift.call("status.set", feature="__NAME__", text=f"{left} to do" if left else "")
        self.drift.call("panel.set", panel="__NAME__.list", items=rows)

    def mark(self, doc):
        """Marks the first line of a document that has something to
        look over, in the margin, or takes the mark away. A mark stays
        on its line's text as the document is edited."""
        waiting = any(item["doc"] == doc and not item["done"] for item in self.items)
        marks = [{"line": 0, "note": "__TITLE__: look this over", "color": "yellow"}] if waiting else []
        try:
            self.drift.call("marks.set", feature="__NAME__", doc=doc, marks=marks)
        except RuntimeError:
            # The document has closed since: there is nothing to mark.
            pass

    def handle(self, event):
        """Does what an event asks for."""
        if event["event"] == "command" and event["command"] == "__NAME__.add":
            self.add(f"{self.settings['item']} {len(self.items) + 1}")
            self.show()
            self.drift.call("panel.show", panel="__NAME__.list")
            count = len(self.items)
            self.drift.call("app.say", text=f"__TITLE__ has {count} item{'' if count == 1 else 's'}")
            self.done(event)
        elif event["event"] == "doc.saved" and event.get("path"):
            self.add(f"Look over {os.path.basename(event['path'])}", doc=event.get("doc"))
            self.show()
            if self.settings["mark_saved"] and event.get("doc") is not None:
                self.mark(event["doc"])
        elif event["event"] == "panel.chosen" and event["item"].isdigit():
            # A row of the list, the table, or the tree: each is known
            # by the item's place. (The tree's two branches are not.)
            index = int(event["item"])
            if 0 <= index < len(self.items):
                item = self.items[index]
                item["done"] = not item["done"]
                self.show()
                if item["doc"] is not None:
                    self.mark(item["doc"])
        elif event["event"] == "panel.submitted" and event["panel"] == "__NAME__.new":
            # The form's button: what each field holds, by its id.
            values = event["values"]
            if values.get("title"):
                self.add(values["title"], done=bool(values.get("done")))
                self.show()
        elif event["event"] == "settings.changed":
            # config.toml was saved with something else for this feature.
            self.settings = {**SETTINGS, **event["settings"]}

    def done(self, event):
        """Says a run of a command is done: whoever ran it with app.run
        is answered then, and not before."""
        if "run" in event:
            self.drift.call("command.done", run=event["run"])

    def run(self):
        """Registers, then does what it is told until drift goes."""
        self.register()
        while True:
            event = self.drift.event()
            if event is None:
                return
            self.handle(event)


if __name__ == "__main__":
    try:
        Feature(Drift()).run()
    except (FileNotFoundError, ConnectionRefusedError):
        raise SystemExit(f"__NAME__: no drift is listening at {socket_path()}: is it running?")
    except KeyboardInterrupt:
        pass
