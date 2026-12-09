def save_user(user):
    db.save(user)


def signup(form):
    save_user(encrypt(form))


def import_users(rows):
    for row in rows:
        save_user(row)
