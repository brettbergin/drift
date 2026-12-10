import os


def setting(name, default=None):
    value = os.environ.get(name)
    if value is None or value == "":
        return default
    return value.strip()
