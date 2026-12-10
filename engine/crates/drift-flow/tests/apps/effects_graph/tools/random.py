"""The folder's own file, named as a module of the runtime is."""
import os


def choice(items):
    return items[os.urandom(1)[0] % len(items)]
