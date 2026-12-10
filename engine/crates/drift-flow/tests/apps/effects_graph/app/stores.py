"""One name that two functions have."""
import os


class Disk:
    def save(self, path):
        os.rename(path, path + ".bak")


class Memory:
    def save(self, path):
        return path


def keep(store, path):
    return store.save(path)
