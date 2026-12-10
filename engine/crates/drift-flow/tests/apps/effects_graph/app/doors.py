"""The places this app touches the world."""
import os
import subprocess
import time
import urllib.request


def fetch(url):
    return urllib.request.urlopen(url)


def setting(name):
    return os.environ[name]


def read_file(path):
    with open(path) as handle:
        return handle.read()


def log(line):
    print(line)


def stamp():
    now = lambda: time.time()
    return now()


def outer(command):
    def inner():
        return subprocess.run(command)

    return inner()


def apply(fetch, url):
    return fetch(url)
