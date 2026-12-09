def keyed(key, row):
    db.save(key, encrypt(row))


def plain(key, row):
    db.save(key, row)


def named(row):
    db.save("rows", encrypt(row))
