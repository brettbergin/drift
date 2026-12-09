"""The one place this app is meant to hash a password."""
import bcrypt


def hash_password(password):
    return bcrypt.hashpw(password, bcrypt.gensalt())
