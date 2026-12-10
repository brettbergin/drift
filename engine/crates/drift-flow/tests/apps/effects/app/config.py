import os
import os.path
import sys
from os import environ, getenv as read_env


def settings():
    home = os.environ["HOME"]
    debug = os.environ.get("DEBUG")
    port = environ["PORT"]
    host = environ.get("HOST", "localhost")
    name = read_env("NAME")
    token = os.getenv("TOKEN")
    if "CI" in os.environ:
        os.environ["MODE"] = "ci"
    os.putenv("READY", "1")
    return home, debug, port, host, name, token


def say(text):
    print(text)
    sys.stdout.write(text)
    print(text, file=sys.stderr)
    answer = input("> ")
    return answer


def load(path):
    if os.path.exists(path):
        with open(path) as handle:
            return handle.read()
    return None
