def save(path, text):
    with open(path, "w") as out:
        out.write(text)


def load(path):
    with open(path) as kept:
        return kept.read()


def put(path, text, mode):
    with open(path, mode) as out:
        out.write(text)


def keep(path, text):
    put(path, text, "a")


def keep_all(paths, text):
    for path in paths:
        put(path, text, "w")
