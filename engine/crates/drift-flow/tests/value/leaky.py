def store(record):
    db.save(record)


def create():
    row = request.form
    sealed = encrypt(row)
    store(row)
