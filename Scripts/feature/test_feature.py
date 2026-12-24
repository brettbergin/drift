"""Tests for __NAME__, with no drift running: a stand-in answers.

    python3 -m unittest test___MODULE__.py

The stand-in is a socket that says yes to everything and writes down
what it was asked. A test of what drift itself does with a feature is
drift's own to make.
"""
import importlib.util
import json
import os
import socket
import tempfile
import threading
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SPEC = importlib.util.spec_from_file_location("feature", os.path.join(HERE, "__NAME__.py"))
feature = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(feature)


class StandIn:
    """Something for a feature to talk to in place of drift."""

    def __init__(self):
        self.folder = tempfile.mkdtemp(prefix="drift-", dir="/tmp")
        self.path = os.path.join(self.folder, "ctl.sock")
        self.listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.listener.bind(self.path)
        self.listener.listen(1)
        self.asked = []
        # What each command is answered with, where it is not nothing.
        self.results = {}
        # The commands this one refuses, as drift refuses what is wrong.
        self.refused = set()
        self.connection = None
        self.ready = threading.Event()
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        self.connection, _ = self.listener.accept()
        self.ready.set()
        for line in self.connection.makefile("rb"):
            request = json.loads(line)
            self.asked.append(request)
            answer = {"id": request["id"], "ok": True, "result": self.results.get(request["cmd"], {})}
            if request["cmd"] in self.refused:
                error = {"code": "no_such_panel", "message": "there is no panel called that"}
                answer = {"id": request["id"], "ok": False, "error": error}
            self.connection.sendall(json.dumps(answer).encode() + b"\n")

    def tell(self, **event):
        """Tells the feature something, as drift would."""
        self.ready.wait(5)
        self.connection.sendall(json.dumps(event).encode() + b"\n")

    def close(self):
        if self.connection:
            self.connection.close()
        self.listener.close()
        os.unlink(self.path)
        os.rmdir(self.folder)


class FeatureTests(unittest.TestCase):
    def setUp(self):
        self.drift = StandIn()
        self.addCleanup(self.drift.close)
        self.feature = feature.Feature(feature.Drift(self.drift.path))
        self.addCleanup(self.feature.drift.socket.close)
        self.addCleanup(self.feature.drift.lines.close)
        # A test that waits for what never comes fails, and does not
        # wait for ever.
        self.feature.drift.socket.settimeout(5)

    def asked(self, cmd):
        return [request["args"] for request in self.drift.asked if request["cmd"] == cmd]

    def panel(self, panel):
        """What the panel was last made to show."""
        return [args for args in self.asked("panel.set") if args["panel"] == panel][-1]

    def test_it_gives_the_token_it_was_started_with(self):
        os.environ["DRIFT_TOKEN"] = "a-token"
        self.addCleanup(os.environ.pop, "DRIFT_TOKEN", None)
        other = StandIn()
        self.addCleanup(other.close)
        connection = feature.Drift(other.path)
        self.addCleanup(connection.socket.close)
        self.addCleanup(connection.lines.close)
        self.assertEqual(other.asked[0]["cmd"], "connection.identify")
        self.assertEqual(other.asked[0]["args"], {"token": "a-token"})

    def test_it_adds_a_command_and_a_panel(self):
        self.feature.register()
        registered = self.asked("feature.register")
        self.assertEqual(len(registered), 1)
        self.assertEqual(registered[0]["id"], "__NAME__")
        self.assertEqual([command["id"] for command in registered[0]["commands"]], ["__NAME__.add"])
        self.assertEqual(
            [(panel["id"], panel["kind"]) for panel in registered[0]["panels"]],
            [
                ("__NAME__.list", "list"),
                ("__NAME__.tree", "tree"),
                ("__NAME__.table", "table"),
                ("__NAME__.new", "form"),
            ],
        )
        self.assertEqual(self.asked("panel.set")[-1], {"panel": "__NAME__.list", "items": []})

    def test_its_command_adds_an_item_and_shows_the_panel(self):
        self.feature.register()
        self.feature.handle({"event": "command", "command": "__NAME__.add"})
        self.assertEqual(
            self.asked("panel.set")[-1]["items"], [{"id": "0", "title": "Item 1", "detail": ""}]
        )
        self.assertEqual(self.asked("panel.show"), [{"panel": "__NAME__.list"}])
        self.assertEqual(self.asked("app.say"), [{"text": "__TITLE__ has 1 item"}])

    def test_choosing_an_item_marks_it_done_and_again_not(self):
        self.feature.register()
        self.feature.handle({"event": "command", "command": "__NAME__.add"})
        chosen = {"event": "panel.chosen", "panel": "__NAME__.list", "item": "0"}
        self.feature.handle(chosen)
        self.assertEqual(self.asked("panel.set")[-1]["items"][0]["detail"], "done")
        self.feature.handle(chosen)
        self.assertEqual(self.asked("panel.set")[-1]["items"][0]["detail"], "")

    def test_it_asks_to_be_told_when_a_file_is_saved(self):
        self.feature.register()
        self.assertEqual(self.asked("events.subscribe"), [{"events": ["doc.saved"]}])

    def test_a_file_saved_adds_an_item_to_look_it_over(self):
        self.feature.register()
        self.feature.handle({"event": "doc.saved", "doc": 12, "path": "/code/app/app.py"})
        self.assertEqual(
            self.asked("panel.set")[-1]["items"], [{"id": "0", "title": "Look over app.py", "detail": ""}]
        )

    def test_the_items_are_a_table_and_a_tree_as_well(self):
        self.feature.register()
        self.feature.handle({"event": "command", "command": "__NAME__.add"})
        self.feature.handle({"event": "command", "command": "__NAME__.add"})
        self.feature.handle({"event": "panel.chosen", "panel": "__NAME__.table", "item": "1"})
        table = self.panel("__NAME__.table")
        self.assertEqual(table["columns"], ["Item", "State"])
        self.assertEqual(
            table["rows"], [{"id": "0", "cells": ["Item 1", "to do"]}, {"id": "1", "cells": ["Item 2", "done"]}]
        )
        tree = self.panel("__NAME__.tree")["items"]
        self.assertEqual([(branch["id"], branch["title"]) for branch in tree], [("todo", "To do"), ("done", "Done")])
        self.assertEqual(tree[0]["children"], [{"id": "0", "title": "Item 1"}])
        self.assertEqual(tree[1]["children"], [{"id": "1", "title": "Item 2"}])
        # Choosing a branch, which is no item, changes nothing.
        before = len(self.asked("panel.set"))
        self.feature.handle({"event": "panel.chosen", "panel": "__NAME__.tree", "item": "todo"})
        self.assertEqual(len(self.asked("panel.set")), before)

    def test_its_form_adds_an_item_with_the_words_typed_into_it(self):
        self.feature.register()
        form = self.panel("__NAME__.new")
        self.assertEqual(form["submit"], "Add")
        self.assertEqual([(field["id"], field.get("kind", "text")) for field in form["fields"]], [("title", "text"), ("done", "check")])
        submitted = {"event": "panel.submitted", "panel": "__NAME__.new"}
        self.feature.handle({**submitted, "values": {"title": "Write it down", "done": True}})
        self.assertEqual(
            self.panel("__NAME__.list")["items"], [{"id": "0", "title": "Write it down", "detail": "done"}]
        )
        # With nothing typed, nothing is added.
        self.feature.handle({**submitted, "values": {"title": "", "done": False}})
        self.assertEqual(len(self.panel("__NAME__.list")["items"]), 1)

    def test_its_status_item_says_how_many_are_left(self):
        self.feature.register()
        self.assertEqual(self.asked("status.set")[-1], {"feature": "__NAME__", "text": ""})
        self.feature.handle({"event": "command", "command": "__NAME__.add"})
        self.assertEqual(self.asked("status.set")[-1], {"feature": "__NAME__", "text": "1 to do"})
        self.feature.handle({"event": "panel.chosen", "panel": "__NAME__.list", "item": "0"})
        self.assertEqual(self.asked("status.set")[-1], {"feature": "__NAME__", "text": ""})

    def test_a_file_saved_is_marked_until_its_item_is_done(self):
        self.feature.register()
        self.feature.handle({"event": "doc.saved", "doc": 12, "path": "/code/app/app.py"})
        mark = {"line": 0, "note": "__TITLE__: look this over", "color": "yellow"}
        self.assertEqual(self.asked("marks.set"), [{"feature": "__NAME__", "doc": 12, "marks": [mark]}])
        self.feature.handle({"event": "panel.chosen", "panel": "__NAME__.list", "item": "0"})
        self.assertEqual(self.asked("marks.set")[-1], {"feature": "__NAME__", "doc": 12, "marks": []})

    def test_it_goes_by_the_settings_drift_tells_it(self):
        self.drift.results["feature.register"] = {"settings": {"item": "Task", "mark_saved": False}}
        self.feature.register()
        self.feature.handle({"event": "command", "command": "__NAME__.add"})
        self.assertEqual(self.panel("__NAME__.list")["items"][0]["title"], "Task 1")
        self.feature.handle({"event": "doc.saved", "doc": 12, "path": "/code/app/app.py"})
        self.assertEqual(self.asked("marks.set"), [], "told not to mark what is saved")
        # And by what they are changed to, while it runs.
        self.feature.handle({"event": "settings.changed", "feature": "__NAME__", "settings": {"item": "Chore"}})
        self.feature.handle({"event": "command", "command": "__NAME__.add"})
        self.assertEqual(self.panel("__NAME__.list")["items"][-1]["title"], "Chore 3")
        self.feature.handle({"event": "doc.saved", "doc": 13, "path": "/code/app/b.py"})
        self.assertEqual(len(self.asked("marks.set")), 1, "a setting config.toml no longer gives is the default again")

    def test_it_says_when_its_command_is_done(self):
        self.feature.register()
        self.feature.handle({"event": "command", "command": "__NAME__.add", "run": 7})
        self.assertEqual(self.asked("command.done"), [{"run": 7}])
        # Said after what the command does, so that whoever ran it
        # finds it done.
        commands = [request["cmd"] for request in self.drift.asked]
        self.assertLess(commands.index("panel.show"), commands.index("command.done"))

    def test_what_drift_refuses_is_raised_with_its_code(self):
        self.drift.refused.add("panel.set")
        with self.assertRaisesRegex(RuntimeError, "panel.set: no_such_panel: there is no panel"):
            self.feature.register()

    def test_what_drift_tells_it_while_it_waits_for_an_answer_is_kept(self):
        self.drift.tell(event="command", command="__NAME__.add")
        self.feature.register()
        self.assertEqual(self.feature.drift.event(), {"event": "command", "command": "__NAME__.add"})


if __name__ == "__main__":
    unittest.main()
