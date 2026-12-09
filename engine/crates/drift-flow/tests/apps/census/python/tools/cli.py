from tools.archive import seal


def main(path):
    # tools.archive.seal, as the import says: not the cipher's.
    print(seal(path))
