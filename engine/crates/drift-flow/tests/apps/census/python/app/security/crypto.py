"""The one place this app is meant to encrypt."""
import os

from cryptography.fernet import Fernet

KEY = os.environ["APP_KEY"]


def seal(data):
    return Fernet(KEY).encrypt(data)
