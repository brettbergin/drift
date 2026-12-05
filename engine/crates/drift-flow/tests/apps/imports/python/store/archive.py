"""What is kept for good, a file each."""


def save(name, text):
    with open("/var/archive/" + name, "w") as kept:
        kept.write(text)
