def create():
    row = request.form
    db.save(encrypt(row))
