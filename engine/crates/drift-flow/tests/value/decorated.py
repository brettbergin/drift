@sealed
def create():
    row = request.form
    db.save(row)
