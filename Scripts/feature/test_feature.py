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
            answer = {"id": request["id"], "ok": True, "result": {}}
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
        # A test that waits for what never comes fails, and does not
        # wait for ever.
        self.feature.drift.socket.settimeout(5)

    def asked(self, cmd):
        return [request["args"] for request in self.drift.asked if request["cmd"] == cmd]

    def test_it_gives_the_token_it_was_started_with(self):
        os.environ["DRIFT_TOKEN"] = "a-token"
        self.addCleanup(os.environ.pop, "DRIFT_TOKEN", None)
        other = StandIn()
        self.addCleanup(other.close)
        connection = feature.Drift(other.path)
        self.addCleanup(connection.socket.close)
        self.assertEqual(other.asked[0]["cmd"], "connection.identify")
        self.assertEqual(other.asked[0]["args"], {"token": "a-token"})

    def test_it_adds_a_command_and_a_panel(self):
        self.feature.register()
        registered = self.asked("feature.register")
        self.assertEqual(len(registered), 1)
        self.assertEqual(registered[0]["id"], "__NAME__")
        self.assertEqual([command["id"] for command in registered[0]["commands"]], ["__NAME__.add"])
        self.assertEqual([panel["id"] for panel in registered[0]["panels"]], ["__NAME__.list"])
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
