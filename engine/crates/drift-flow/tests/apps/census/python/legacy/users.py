"""A second way to hash a password."""
import hashlib


def reset_password(db, name, password, salt):
    db.update(name, hashlib.pbkdf2_hmac("sha256", password, salt, 100000))
