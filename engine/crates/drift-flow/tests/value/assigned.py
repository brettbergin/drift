def create():
    row = request.form
    sealed = encrypt(row)
    db.save(sealed)
