#!/usr/bin/env python3
"""__NAME__: a feature for drift, written outside drift.

It adds a command, "Add to __TITLE__", and a panel, "__TITLE__", to a
drift that is running. The command adds an item to the panel; saving a
file adds one to look it over; choosing an item marks it done, and
choosing it again marks it not.

Run it while drift is running:

    python3 __NAME__.py

and stop it with Ctrl+C: what it added goes when it goes. Or put its
folder in drift's features folder (~/.config/drift/features), and drift
starts it, by what feature.toml says, whenever drift starts. It needs
nothing but Python 3. docs/extending.md, in drift's repository, is the
whole of what a feature can ask of drift.
"""
import json
import os
import socket


def socket_path():
    """Where drift listens: where DRIFT_SOCKET says, or its usual place."""
    return os.environ.get("DRIFT_SOCKET") or os.path.expanduser(
        "~/Library/Application Support/drift/ctl.sock"
    )


class Drift:
    """A connection to a running drift.

    A request is a line of JSON with an id; its answer is the line that
    comes back with that id. Lines with an "event" and no id are things
    drift tells a feature, and are kept until `event` is asked for one.
    """

    def __init__(self, path=None):
        self.socket = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.socket.connect(path or socket_path())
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


class Feature:
    """What this feature adds, and what it does when it is used."""

    def __init__(self, drift):
        self.drift = drift
        # Each item: what it says, and whether it is done.
        self.items = []

    def register(self):
        self.drift.call(
            "feature.register",
            id="__NAME__",
            title="__TITLE__",
            commands=[{"id": "__NAME__.add", "title": "Add to __TITLE__"}],
            panels=[{"id": "__NAME__.list", "title": "__TITLE__", "kind": "list"}],
        )
        # What happens in drift's windows is told only to who asks.
        self.drift.call("events.subscribe", events=["doc.saved"])
        self.show()

    def show(self):
        """Makes the panel show the items as they are now."""
        rows = [
            {"id": str(index), "title": title, "detail": "done" if done else ""}
            for index, (title, done) in enumerate(self.items)
        ]
        self.drift.call("panel.set", panel="__NAME__.list", items=rows)

    def handle(self, event):
        """Does what an event asks for."""
        if event["event"] == "command" and event["command"] == "__NAME__.add":
            self.items.append((f"Item {len(self.items) + 1}", False))
            self.show()
            self.drift.call("panel.show", panel="__NAME__.list")
            count = len(self.items)
            self.drift.call("app.say", text=f"__TITLE__ has {count} item{'' if count == 1 else 's'}")
            self.done(event)
        elif event["event"] == "doc.saved" and event.get("path"):
            self.items.append((f"Look over {os.path.basename(event['path'])}", False))
            self.show()
        elif event["event"] == "panel.chosen" and event["panel"] == "__NAME__.list":
            index = int(event["item"])
            if 0 <= index < len(self.items):
                title, done = self.items[index]
                self.items[index] = (title, not done)
                self.show()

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
