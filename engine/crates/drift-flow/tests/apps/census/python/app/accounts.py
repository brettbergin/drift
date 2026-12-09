from app.security import passwords
from app.security.crypto import seal


def register(db, name, password, note):
    hashed = passwords.hash_password(password)
    db.save(name, hashed, seal(note))


def change_password(db, name, password):
    db.update(name, passwords.hash_password(password))


def store_note(db, name, note):
    db.save_note(name, seal(note))
