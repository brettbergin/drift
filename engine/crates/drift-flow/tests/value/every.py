def unsealed(row):
    db.save(row)


def literal():
    db.save("settings")
    db.save({"version": 1})


def wrapped(row):
    db.save(encrypt(row))


def assigned(row):
    sealed = encrypt(row)
    db.save(sealed)


def serialized(row):
    db.save(json.dumps(encrypt(row)))


def typed():
    db.save(input())


def handler():
    form = request.form
    db.save(form)
