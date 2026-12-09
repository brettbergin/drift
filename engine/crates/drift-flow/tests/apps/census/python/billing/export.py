"""A third way: a handler that encrypts where it stands."""
from cryptography.fernet import Fernet


def export_rows(key, rows):
    return Fernet(key).encrypt(rows)
