def seal(record):
    return encrypt(record)


def store(record):
    db.save(record)


def create():
    row = request.form
    store(seal(row))


def update():
    row = request.form
    db.save(seal(row))
