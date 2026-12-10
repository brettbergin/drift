"""A class whose methods call functions, and each other."""
import os

from app.client import get


class Service:
    def __init__(self, url):
        self.url = url

    def run(self):
        return get(self.url)

    def start(self):
        return self.run()


class Box:
    def open(self, path):
        os.remove(path)

    def sweep(self, path):
        os.rmdir(path)


def load(path):
    return open(path)


def tidy(path):
    return sweep(path)
